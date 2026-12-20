//! Real system telemetry via the `sysinfo` crate (zero shell commands).
//!
//! CPU usage is computed from successive refreshes (sysinfo semantics), so
//! callers are expected to poll periodically. On Linux, CPU temperature is
//! read directly from `/sys/class/hwmon` (no `sensors` subprocess); on other
//! platforms it is reported as [`TempReading::Unavailable`].

use std::fs;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
    UpdateKind,
};

use crate::process::{reduce_by_name, ProcessGroup, ProcessInstance};
use crate::telemetry::{CpuSnapshot, MemorySnapshot, SystemSnapshot, TempReading};

/// T22: process-list refresh cadence — v1 `process.timing.updateInterval`
/// (`src/ts/backend/config/default.ts`: 3000 ms).
const PROCESS_REFRESH_INTERVAL: Duration = Duration::from_millis(3_000);

/// Telemetry provider backed by `sysinfo` + direct procfs/sysfs reads.
pub struct SysinfoProvider {
    system: Result<System, sysinfo::Error>,
    last_cpu_sample: Instant,
    /// T22: cadence state for [`sample_processes`](Self::sample_processes)
    /// (`None` until the first call, which always refreshes).
    last_process_sample: Option<Instant>,
    /// T22: grouped process list from the last refresh (cached between fires).
    process_groups: Vec<ProcessGroup>,
}

impl SysinfoProvider {
    /// Create a provider, priming CPU counters with an initial refresh so the
    /// first [`sample`](Self::sample) call has a baseline to diff against.
    ///
    /// If sysinfo fails to initialize, [`sample`](Self::sample) will return
    /// a zeroed snapshot (never panics).
    pub fn new() -> Self {
        let mut system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        if let Ok(ref mut sys) = system {
            sys.refresh_cpu_usage();
        }
        Self {
            system,
            last_cpu_sample: Instant::now(),
            last_process_sample: None,
            process_groups: Vec::new(),
        }
    }

    /// Take a fresh system snapshot.
    ///
    /// CPU usage percentages are relative to the previous call to this method
    /// (or construction); the very first sample may read as 0%.
    ///
    /// Returns a zeroed snapshot if sysinfo initialization failed.
    pub fn sample(&mut self) -> SystemSnapshot {
        let system = match self.system.as_mut() {
            Ok(sys) => sys,
            Err(_) => {
                // Return a zeroed snapshot if sysinfo is unavailable.
                return SystemSnapshot::zeroed();
            }
        };

        system.refresh_cpu_usage();
        system.refresh_cpu_frequency();
        system.refresh_memory();
        self.last_cpu_sample = Instant::now();

        let per_core: Vec<f32> = system
            .cpus()
            .iter()
            .map(|c| (c.usage() / 100.0).clamp(0.0, 1.0))
            .collect();
        let overall = system.global_cpu_usage() / 100.0;

        let freqs: Vec<u64> = system.cpus().iter().map(|c| c.frequency()).collect();
        let positive: Vec<u64> = freqs.iter().copied().filter(|&f| f > 0).collect();
        let avg_freq_ghz = if positive.is_empty() {
            None
        } else {
            let avg_mhz = positive.iter().sum::<u64>() as f64 / positive.len() as f64;
            Some((avg_mhz / 1000.0) as f32)
        };
        let max_freq_ghz = positive
            .iter()
            .max()
            .map(|&mhz| (mhz as f64 / 1000.0) as f32);

        SystemSnapshot {
            cpu: CpuSnapshot {
                overall: overall.clamp(0.0, 1.0),
                per_core,
                avg_freq_ghz,
                max_freq_ghz,
                temp: read_cpu_temp(),
            },
            memory: {
                let mut mem = MemorySnapshot {
                    total: system.total_memory(),
                    used: system.used_memory(),
                    available: system.available_memory(),
                    active: 0,
                    buffcache: 0,
                    swap_total: system.total_swap(),
                    swap_used: system.used_swap(),
                };
                #[cfg(target_os = "linux")]
                fill_meminfo_detail(&mut mem);
                mem
            },
        }
    }

    /// T22: grouped, read-only process list, refreshed at most once per 3s
    /// (v1's process `updateInterval`); the cached list is returned between
    /// refreshes. CPU percentages need two refreshes to be accurate (sysinfo
    /// diff semantics), so the very first call may report 0% usage.
    pub fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        let now = Instant::now();
        if !process_refresh_due(self.last_process_sample, now) {
            return self.process_groups.clone();
        }
        self.last_process_sample = Some(now);

        let Ok(system) = self.system.as_mut() else {
            return Vec::new();
        };
        // Only cpu + memory + cmd: tasks/exe/disk-IO would be wasted work for
        // the read-only list (and `nothing()` still pulls tasks on Linux).
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );

        let instances: Vec<ProcessInstance> = system
            .processes()
            .iter()
            .map(|(pid, p)| ProcessInstance {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                command: p
                    .cmd()
                    .iter()
                    .map(|arg| arg.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" "),
                cpu: p.cpu_usage(),
                mem: p.memory(),
            })
            .collect();
        self.process_groups = reduce_by_name(&instances);
        self.process_groups.clone()
    }
}

/// T22 cadence gate: fires when never sampled or ≥
/// [`PROCESS_REFRESH_INTERVAL`] has elapsed. Pure over injected `Instant`s so
/// tests need no sleeping.
fn process_refresh_due(last: Option<Instant>, now: Instant) -> bool {
    match last {
        None => true,
        Some(t) => now.saturating_duration_since(t) >= PROCESS_REFRESH_INTERVAL,
    }
}

impl Default for SysinfoProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Read the CPU package temperature from Linux sysfs `hwmon`.
///
/// Looks for a hwmon device whose `name` file indicates a CPU package sensor
/// (`k10temp`, `coretemp`, `zenpower`, …). Within a matching device, sensors
/// whose `temp*_label` identifies the package (`Tctl`, `Package`, `Tdie`) are
/// preferred; otherwise the first plausible `temp*_input` is used. Returns
/// [`TempReading::Unavailable`] when no such sensor exists or the platform
/// is not Linux.
#[cfg(target_os = "linux")]
fn read_cpu_temp() -> TempReading {
    const CPU_HWMON_NAMES: &[&str] = &["k10temp", "coretemp", "zenpower", "k8temp", "cpu_thermal"];

    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return TempReading::Unavailable;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = fs::read_to_string(path.join("name"))
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if !CPU_HWMON_NAMES.iter().any(|n| name.contains(n)) {
            continue;
        }
        if let Some(celsius) = pick_cpu_temp(&path) {
            return TempReading::Celsius(celsius);
        }
    }
    TempReading::Unavailable
}

/// Preferred `temp*_label` substrings identifying the CPU package sensor.
#[cfg(target_os = "linux")]
const PREFERRED_TEMP_LABELS: &[&str] = &["tctl", "package", "tdie"];

/// Pick the best temperature (°C) from a hwmon device directory.
///
/// Two passes: first any `temp*_input` whose sibling `temp*_label` contains
/// `Tctl`/`Package`/`Tdie` (case-insensitive); then, as a fallback, the first
/// `temp*_input` with a plausible positive value. Returns `None` when the
/// directory holds no readable sensor.
#[cfg(target_os = "linux")]
fn pick_cpu_temp(dir: &std::path::Path) -> Option<f32> {
    let Ok(sub) = fs::read_dir(dir) else {
        return None;
    };

    // Collect every `temp*_input` together with its optional `temp*_label`.
    // `readdir` order is not guaranteed, so sort by the `temp{N}` index for
    // deterministic "first sensor" fallback semantics.
    let mut sensors: Vec<(usize, std::path::PathBuf, Option<String>)> = Vec::new();
    for sub_entry in sub.flatten() {
        let file_name = sub_entry.file_name().to_string_lossy().into_owned();
        if file_name.starts_with("temp") && file_name.ends_with("_input") {
            let idx = file_name[4..file_name.len() - "_input".len()]
                .parse::<usize>()
                .unwrap_or(usize::MAX);
            let label_name = file_name.replacen("_input", "_label", 1);
            let label = fs::read_to_string(dir.join(label_name))
                .map(|s| s.trim().to_ascii_lowercase())
                .ok();
            sensors.push((idx, sub_entry.path(), label));
        }
    }
    sensors.sort_by_key(|(idx, _, _)| *idx);

    // Pass 1: package-labeled sensors (Tctl / Package / Tdie).
    for (_, input, label) in sensors.iter() {
        let Some(label) = label else { continue };
        if PREFERRED_TEMP_LABELS.iter().any(|p| label.contains(p)) {
            if let Some(c) = read_temp_celsius(input) {
                return Some(c);
            }
        }
    }

    // Pass 2: first plausible sensor, labeled or not.
    sensors
        .iter()
        .find_map(|(_, input, _)| read_temp_celsius(input))
}

/// Parse a sysfs temperature file (millidegrees Celsius) into °C, if plausible.
#[cfg(target_os = "linux")]
fn read_temp_celsius(path: &std::path::Path) -> Option<f32> {
    let raw = fs::read_to_string(path).ok()?;
    let millideg: i64 = raw.trim().parse().ok()?;
    if millideg > 0 {
        Some(millideg as f32 / 1000.0)
    } else {
        None
    }
}

/// Non-Linux platforms: no direct hwmon-style CPU temp source in scope for Phase 1.
#[cfg(not(target_os = "linux"))]
fn read_cpu_temp() -> TempReading {
    TempReading::Unavailable
}

/// Fill `active` and `buffcache` from `/proc/meminfo` on Linux.
///
/// Parses `Active(anon)` + `Active(file)` for active, and
/// `Buffers` + `Cached` for buff/cache. No shell commands — direct file I/O.
#[cfg(target_os = "linux")]
fn fill_meminfo_detail(mem: &mut MemorySnapshot) {
    let Ok(text) = fs::read_to_string("/proc/meminfo") else {
        return;
    };

    for line in text.lines() {
        if let Some((key, rest)) = line.split_once(':') {
            let key = key.trim();
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            match key {
                "Active(anon)" | "Active(file)" => mem.active += kb * 1024,
                "Buffers" | "Cached" => mem.buffcache += kb * 1024,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real smoke test: sysinfo sampling works without panicking and produces
    /// plausible values. CPU usage may be 0 on the first diff window, but the
    /// snapshot shape must be valid.
    #[test]
    fn sysinfo_provider_smoke() {
        let mut provider = SysinfoProvider::new();
        let snap = provider.sample();

        assert!(
            !snap.cpu.per_core.is_empty(),
            "per_core should have at least one entry"
        );
        assert!(snap.memory.total > 0, "total memory should be > 0");
        assert!(
            snap.cpu.overall >= 0.0 && snap.cpu.overall <= 1.0,
            "overall usage should be in 0.0..=1.0, got {}",
            snap.cpu.overall
        );
        for (i, core) in snap.cpu.per_core.iter().enumerate() {
            assert!(
                (0.0..=1.0).contains(core),
                "per_core[{i}] = {core} out of 0.0..=1.0"
            );
        }
        // Temperature is either a plausible Celsius reading or explicitly unavailable.
        if let TempReading::Celsius(t) = snap.cpu.temp {
            assert!(t > 0.0 && t < 150.0, "implausible CPU temp: {t}");
        }
    }

    /// T22: the 3s cadence gate fires on the first call, stays cached inside
    /// the interval, and refreshes again once the interval elapses.
    #[test]
    fn process_refresh_gate_fires_first_then_on_interval() {
        let now = Instant::now();
        assert!(process_refresh_due(None, now), "first call must fire");

        let recent = now
            .checked_sub(Duration::from_millis(500))
            .expect("instant arithmetic");
        assert!(!process_refresh_due(Some(recent), now), "inside 3s: cached");

        let elapsed = now
            .checked_sub(PROCESS_REFRESH_INTERVAL)
            .expect("instant arithmetic");
        assert!(
            process_refresh_due(Some(elapsed), now),
            "exactly at the interval: refresh"
        );
    }

    /// T22 real smoke: the process engine enumerates, groups, and caches
    /// without panicking; group sums match their members; an immediate second
    /// call returns the cached list (no refresh inside the 3s window).
    #[test]
    fn sysinfo_process_smoke() {
        let mut provider = SysinfoProvider::new();
        let groups = provider.sample_processes();
        assert!(!groups.is_empty(), "the test host runs processes");

        for g in &groups {
            assert!(!g.name.is_empty());
            assert_ne!(g.name, "System Idle Process", "idle rows are filtered");
            assert!(!g.processes.is_empty());
            assert_eq!(
                g.processes.iter().map(|p| p.mem).sum::<u64>(),
                g.mem,
                "group {} mem sum",
                g.name
            );
            let cpu: f32 = g.processes.iter().map(|p| p.cpu).sum();
            assert!(
                (cpu - g.cpu).abs() < 1e-3,
                "group {} cpu sum: {} vs {}",
                g.name,
                cpu,
                g.cpu
            );
        }

        // Immediate second call: inside the 3s window → cached, not refreshed.
        assert_eq!(provider.sample_processes(), groups);
    }
}

/// Fake-sysfs tests for the hwmon sensor picker (Linux-only code path).
#[cfg(all(test, target_os = "linux"))]
mod hwmon_tests {
    use super::*;

    /// Unique scratch directory for one test (process-id + name keeps
    /// parallel test threads from colliding).
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ott-hwmon-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    fn write(dir: &std::path::Path, file: &str, content: &str) {
        fs::write(dir.join(file), content).expect("write fake sysfs file");
    }

    #[test]
    fn prefers_tctl_label_over_first_input() {
        let dir = scratch("tctl");
        // temp1 is a plausible but unlabeled/other sensor listed first.
        write(&dir, "temp1_input", "55000");
        write(&dir, "temp1_label", "APEX");
        // temp2 carries the package label and must win.
        write(&dir, "temp2_input", "66500");
        write(&dir, "temp2_label", "Tctl");

        let c = pick_cpu_temp(&dir).expect("should find a sensor");
        assert!((c - 66.5).abs() < 1e-3, "expected Tctl 66.5 °C, got {c}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prefers_package_and_tdie_labels() {
        let dir = scratch("pkg");
        write(&dir, "temp1_input", "41000");
        write(&dir, "temp1_label", "Package id 0");
        let c = pick_cpu_temp(&dir).expect("package label wins");
        assert!((c - 41.0).abs() < 1e-3);

        write(&dir, "temp1_input", "47000");
        write(&dir, "temp1_label", "Tdie");
        let c = pick_cpu_temp(&dir).expect("tdie label wins");
        assert!((c - 47.0).abs() < 1e-3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn falls_back_to_first_input_without_labels() {
        let dir = scratch("fallback");
        write(&dir, "temp1_input", "52000");
        write(&dir, "temp2_input", "61000");
        let c = pick_cpu_temp(&dir).expect("fallback to first input");
        assert!(
            (c - 52.0).abs() < 1e-3,
            "expected first input 52.0, got {c}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_unreadable_or_zero_sensors() {
        let dir = scratch("skip");
        // Zero value and garbage are skipped; the next readable sensor wins.
        write(&dir, "temp1_input", "0");
        write(&dir, "temp2_input", "not-a-number");
        write(&dir, "temp3_input", "58750");
        let c = pick_cpu_temp(&dir).expect("skips bad sensors");
        assert!((c - 58.75).abs() < 1e-3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_directory_is_none() {
        let dir = std::env::temp_dir().join("ott-hwmon-does-not-exist");
        assert!(pick_cpu_temp(&dir).is_none());
    }
}
