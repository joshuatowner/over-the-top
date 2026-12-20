//! Real system telemetry via the `sysinfo` crate (zero shell commands).
//!
//! CPU usage is computed from successive refreshes (sysinfo semantics), so
//! callers are expected to poll periodically. On Linux, CPU temperature is
//! read directly from `/sys/class/hwmon` (no `sensors` subprocess); on other
//! platforms it is reported as [`TempReading::Unavailable`].

use std::ffi::OsStr;
use std::fs;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System, UpdateKind,
};

use crate::disk::{build_partitions, PartitionInfo, RawPartition};
use crate::gpu::{GpuSnapshot, NvmlGpuProvider};
use crate::network::{resolve_default_interface, NetworkRateTracker, NetworkSnapshot};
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
    /// T26: live interface counters for throughput sampling.
    networks: Result<Networks, sysinfo::Error>,
    /// T26: rolling tx/rx rate tracker over [`Self::networks`] totals.
    net_tracker: NetworkRateTracker,
    /// T29: mounted-filesystem list for partition sampling.
    disks: Result<Disks, sysinfo::Error>,
    /// T34: NVML GPU source, boot-probed at construction (v1 `gpuPresent()`);
    /// `None` without the `nvml` feature or when no NVIDIA GPU answers.
    gpu: Option<NvmlGpuProvider>,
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
            networks: Networks::new_with_refreshed_list(),
            net_tracker: NetworkRateTracker::default(),
            disks: Disks::new_with_refreshed_list(),
            gpu: NvmlGpuProvider::probe(),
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
        // v1 renders the rated max (`lscpu` CPU max MHz); sysfs carries it in
        // `cpuinfo_max_freq`. Fall back to the current max without cpufreq.
        let max_freq_ghz = read_rated_max_freq_khz()
            .map(|khz| (khz as f64 / 1_000_000.0) as f32)
            .or_else(|| {
                positive
                    .iter()
                    .max()
                    .map(|&mhz| (mhz as f64 / 1000.0) as f32)
            });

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

    /// T26: fresh throughput sample on the resolved default interface
    /// (v1 `networkTransferUpdate`; the app layer polls at v1's 2s
    /// `bandwidthUpdateInterval`). Returns `None` until the first sample
    /// establishes a counter baseline, or when sysinfo cannot read
    /// interfaces / no interface can be resolved.
    pub fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        let networks = self.networks.as_mut().ok()?;
        networks.refresh(true);
        let iface = resolve_default_interface(networks)?;
        let data = networks.get(OsStr::new(&iface))?;
        self.net_tracker.observe(
            &iface,
            Instant::now(),
            data.total_received(),
            data.total_transmitted(),
        )
    }

    /// T29: filtered + sorted partition list (v1 `partitionInfo` + the
    /// `diskRows.tsx` pipeline). sysinfo's Linux mount parsing already drops
    /// pseudo-mounts (`/sys`, `/proc`, `/run`, sunrpc), the v1 `rw` filter's
    /// job; returns empty when the disk list cannot be read.
    pub fn sample_disks(&mut self) -> Vec<PartitionInfo> {
        let Some(disks) = self.disks.as_mut().ok() else {
            return Vec::new();
        };
        disks.refresh(true);
        let raw: Vec<RawPartition> = disks
            .iter()
            .map(|d| {
                #[cfg(target_os = "linux")]
                let free = statvfs_free_bytes(d.mount_point());
                #[cfg(not(target_os = "linux"))]
                let free = None;
                RawPartition {
                    name: d.name().to_string_lossy().into_owned(),
                    fs_type: d.file_system().to_string_lossy().into_owned(),
                    capacity: d.total_space(),
                    available: d.available_space(),
                    free,
                }
            })
            .collect();
        build_partitions(raw)
    }

    /// T34: latest GPU/VRAM sample (v1 `gpuUsageUpdate`); `None` when no
    /// NVIDIA GPU answered the boot probe (or the `nvml` feature is off).
    pub fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        self.gpu.as_mut().and_then(NvmlGpuProvider::sample)
    }

    /// T34: v1 `gpuPresent()` boot-probe result — gates the VRAM strip.
    pub fn gpu_available(&self) -> bool {
        self.gpu.is_some()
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

/// Rated max CPU frequency in kHz from sysfs `cpuinfo_max_freq` (max across
/// CPUs) — v1's speed-arc denominator (`lscpu` "CPU max MHz").
#[cfg(target_os = "linux")]
fn read_rated_max_freq_khz() -> Option<u64> {
    let entries = fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut max_khz = 0;
    for entry in entries.flatten() {
        let path = entry.path().join("cpufreq").join("cpuinfo_max_freq");
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(khz) = text.trim().parse::<u64>() {
                max_khz = max_khz.max(khz);
            }
        }
    }
    (max_khz > 0).then_some(max_khz)
}

/// Non-Linux platforms: no sysfs cpufreq; callers use current frequencies.
#[cfg(not(target_os = "linux"))]
fn read_rated_max_freq_khz() -> Option<u64> {
    None
}

/// Free space in bytes including reserved blocks (statvfs `f_bfree` ×
/// `f_frsize`) — what `df` subtracts for its `Used` column. sysinfo's `Disk`
/// drops `f_bfree`, hence this direct syscall (no subprocess).
#[cfg(target_os = "linux")]
fn statvfs_free_bytes(mount: &std::path::Path) -> Option<u64> {
    use std::mem::MaybeUninit;

    use std::os::unix::ffi::OsStrExt;

    let path = std::ffi::CString::new(mount.as_os_str().as_bytes()).ok()?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `stat` a valid out param; libc
    // fills the struct completely before returning.
    let rc = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    // SAFETY: rc == 0 means the out param is fully initialized.
    let stat = unsafe { stat.assume_init() };
    // u128 intermediate: the statvfs block fields are `c_ulong` (32 or 64
    // bit), and the product must not saturate below u64 on either.
    Some(
        u128::from(stat.f_frsize)
            .saturating_mul(u128::from(stat.f_bfree))
            .try_into()
            .unwrap_or(u64::MAX),
    )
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
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod hwmon_tests;
