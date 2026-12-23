//! Real system telemetry via the `sysinfo` crate (zero shell commands).
//!
//! CPU usage is computed from successive refreshes (sysinfo semantics), so
//! callers are expected to poll periodically. On Linux, CPU temperature is
//! read directly from `/sys/class/hwmon` (no `sensors` subprocess); on other
//! platforms it is reported as [`TempReading::Unavailable`].

use std::ffi::OsStr;
#[cfg(target_os = "linux")]
use std::fs;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System, UpdateKind,
};

mod hwmon;
/// GN6: the socket-table sampler (the `sample_socket_table` inherent impl).
mod socket_table;

use crate::config::Config;
use crate::disk::{build_partitions, PartitionInfo, RawPartition};
use crate::geoip::GeoResolver;
use crate::gpu::{GpuSnapshot, GpuSource};
use crate::network::{
    oper_state_label, resolve_default_interface, NetworkRateTracker, NetworkSnapshot,
};
use crate::process::{normalize_process_cpu, reduce_by_name, ProcessGroup, ProcessInstance};
use crate::sysinfo_provider::hwmon::read_cpu_temp;
// S2: the rated-max-freq reader is shared with the `sysinfo_snapshot` module.
pub(crate) use crate::sysinfo_provider::hwmon::read_rated_max_freq_khz;
use crate::sysinfo_snapshot::SystemInfoSnapshot;
use crate::telemetry::{CpuSnapshot, MemorySnapshot, SystemSnapshot, TempReading};

/// Telemetry provider backed by `sysinfo` + direct procfs/sysfs reads.
pub struct SysinfoProvider {
    // S2: `system`, `gpu` and `disks` are `pub(crate)` so the sibling
    // `sysinfo_snapshot` module can build the cached one-shot snapshot from
    // them; still crate-internal (constructed only via `new`/`with_config`).
    pub(crate) system: Result<System, sysinfo::Error>,
    last_cpu_sample: Instant,
    /// T22: cadence state for [`sample_processes`](Self::sample_processes)
    /// (`None` until the first call, which always refreshes).
    last_process_sample: Option<Instant>,
    /// T22: grouped process list from the last refresh (cached between fires).
    process_groups: Vec<ProcessGroup>,
    /// O3: process-list refresh cadence (v1 `process.timing.updateInterval`).
    process_interval: Duration,
    /// O3: CPU-temperature refresh cadence (v1 `cpu.timing.tempInterval`);
    /// temps re-read at most this often, cached between fires.
    temp_interval: Duration,
    /// O3: cadence state for [`sample_temp`](Self::sample_temp).
    last_temp_read: Option<Instant>,
    /// O3: last CPU-temperature reading (cached between temp-interval fires).
    last_temp: TempReading,
    /// T1: CPU-frequency refresh cadence — the snappy 256ms CPU tick only
    /// reads cheap `/proc/stat` usage; frequency re-reads at most this often.
    speed_interval: Duration,
    /// T1: cadence state for [`sample_speed`](Self::sample_speed).
    last_speed_read: Option<Instant>,
    /// T1: last `(avg GHz, rated max GHz)` pair, cached between
    /// speed-interval fires.
    last_speed: (Option<f32>, Option<f32>),
    /// O3: configured interface preference (`"default"` auto-resolves).
    interface: String,
    /// T26: live interface counters for throughput sampling.
    networks: Result<Networks, sysinfo::Error>,
    /// T26: rolling tx/rx rate tracker over [`Self::networks`] totals.
    net_tracker: NetworkRateTracker,
    /// T29: mounted-filesystem list for partition sampling.
    pub(crate) disks: Result<Disks, sysinfo::Error>,
    /// T34/CG2: boot-probed GPU source (v1 `gpuPresent()`) — NVML when it
    /// answers, else the amdgpu sysfs fallback (Linux); `None` when no GPU
    /// source answers (the VRAM strip stays hidden).
    pub(crate) gpu: Option<GpuSource>,
    /// S2: cached static portion of the one-shot system-info snapshot
    /// (uptime stays `None` inside; re-read fresh on every
    /// [`system_info`](Self::system_info) call). Populated lazily on the
    /// first `system_info()` call.
    pub(crate) sysinfo_statics: Option<SystemInfoSnapshot>,
    /// GN6: the geo resolver backing [`sample_socket_table`](Self::sample_socket_table)
    /// — built once at construction (drop-dir scan) so the LRU cache and
    /// the loaded MMDB persist across the surface's cadence ticks.
    geo: GeoResolver,
}

impl SysinfoProvider {
    /// Create a provider with [`Config::default()`] cadences/targets.
    pub fn new() -> Self {
        Self::with_config(&Config::default())
    }

    /// O3: create a provider wired to a loaded config — process-refresh and
    /// temperature cadences plus the interface preference. Priming CPU
    /// counters with an initial refresh so the first [`sample`](Self::sample)
    /// call has a baseline to diff against; if sysinfo fails to initialize,
    /// [`sample`](Self::sample) returns a zeroed snapshot (never panics).
    pub fn with_config(config: &Config) -> Self {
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
            process_interval: Duration::from_millis(config.process_poll_interval_ms.max(1)),
            temp_interval: Duration::from_millis(config.cpu_temp_interval_ms.max(1)),
            last_temp_read: None,
            last_temp: TempReading::Unavailable,
            speed_interval: Duration::from_millis(config.cpu_speed_interval_ms.max(1)),
            last_speed_read: None,
            last_speed: (None, None),
            interface: config.network_interface.clone(),
            networks: Networks::new_with_refreshed_list(),
            net_tracker: NetworkRateTracker::default(),
            disks: Disks::new_with_refreshed_list(),
            gpu: GpuSource::probe(),
            sysinfo_statics: None,
            // GN6: the geo resolver is built once (drop-dir scan) so its
            // LRU cache + loaded MMDB persist across cadence ticks (the
            // sampler itself lives in the sibling `socket_table` module).
            geo: GeoResolver::auto(),
        }
    }

    /// Take a fresh system snapshot.
    ///
    /// CPU usage percentages are relative to the previous call to this method
    /// (or construction); the very first sample may read as 0%.
    ///
    /// Returns a zeroed snapshot if sysinfo initialization failed.
    pub fn sample(&mut self) -> SystemSnapshot {
        // O3: temp rides the calm `cpu_temp_interval_ms` cadence, read
        // before the `system` borrow below (v1 `cpu.timing.tempInterval`).
        let temp = self.sample_temp();
        let system = match self.system.as_mut() {
            Ok(sys) => sys,
            Err(_) => {
                // Return a zeroed snapshot if sysinfo is unavailable.
                return SystemSnapshot::zeroed();
            }
        };

        system.refresh_cpu_usage();
        system.refresh_memory();
        self.last_cpu_sample = Instant::now();

        let per_core: Vec<f32> = system
            .cpus()
            .iter()
            .map(|c| (c.usage() / 100.0).clamp(0.0, 1.0))
            .collect();
        let overall = system.global_cpu_usage() / 100.0;

        let memory = {
            let mut mem = MemorySnapshot {
                total: system.total_memory(),
                used: system.used_memory(),
                available: system.available_memory(),
                active: 0,
                buffcache: 0,
                swap_total: system.total_swap(),
                swap_used: system.used_swap(),
            };
            // Unconditional: the non-Linux stub is a no-op, and the `&mut`
            // reborrow keeps the binding's mutability honest on every OS
            // (no `unused_mut` allow needed — PK4).
            fill_meminfo_detail(&mut mem);
            mem
        };

        // Q0: T1's frequency read must ride **behind** the usage refresh.
        // sysinfo's Linux CPU wrapper gates every CPU refresh on one shared
        // 200ms `MINIMUM_CPU_UPDATE_INTERVAL` stamp: a frequency-only
        // refresh that passes the gate consumes the stamp *without* updating
        // CPU times, so a `refresh_cpu_usage()` issued right behind it is
        // silently skipped and the snapshot repeats the previous tick (the
        // live "CPU stuck / per-core bars blank" regression). Refreshing
        // usage first leaves the gated speed read a fresh stamp — its gate
        // is a no-op — while still re-reading cpufreq at the
        // `cpu_speed_interval_ms` cadence (T1's cheap-256ms-tick intent).
        let (avg_freq_ghz, max_freq_ghz) = self.sample_speed();

        SystemSnapshot {
            cpu: CpuSnapshot {
                overall: overall.clamp(0.0, 1.0),
                per_core,
                avg_freq_ghz,
                max_freq_ghz,
                temp,
            },
            memory,
        }
    }

    /// O3: CPU package temperature, re-read at most once per configured
    /// `cpu_temp_interval_ms` (v1 1s cadence) — between fires the cached
    /// reading is returned, so a 256ms CPU poll never sysfs-spams the sensor.
    pub fn sample_temp(&mut self) -> TempReading {
        let now = Instant::now();
        let due = match self.last_temp_read {
            None => true,
            Some(t) => now.saturating_duration_since(t) >= self.temp_interval,
        };
        if due {
            self.last_temp = read_cpu_temp();
            self.last_temp_read = Some(now);
        }
        self.last_temp
    }

    /// T1: CPU frequency pair `(avg GHz, rated max GHz)`, re-read at most
    /// once per configured `cpu_speed_interval_ms` (default 500ms) — between
    /// fires the cached pair is returned, so the snappy 256ms CPU tick never
    /// sysfs-spams the cpufreq / `/proc/cpuinfo` reads.
    ///
    /// Q0: callers must invoke this **after** `refresh_cpu_usage()` — a
    /// frequency-only sysinfo refresh consumes the shared 200ms CPU-update
    /// stamp it checks first, which would starve a usage refresh issued
    /// behind it (see [`sample`](Self::sample)).
    fn sample_speed(&mut self) -> (Option<f32>, Option<f32>) {
        let now = Instant::now();
        let due = match self.last_speed_read {
            None => true,
            Some(t) => now.saturating_duration_since(t) >= self.speed_interval,
        };
        if !due {
            return self.last_speed;
        }
        self.last_speed_read = Some(now);
        let Ok(system) = self.system.as_mut() else {
            // sysinfo unavailable: hold the cache (the snapshot zeroes out).
            return self.last_speed;
        };
        system.refresh_cpu_frequency();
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
        self.last_speed = (avg_freq_ghz, max_freq_ghz);
        self.last_speed
    }

    /// T22: grouped, read-only process list, refreshed at most once per
    /// configured `process_poll_interval_ms` (v1's 3s process
    /// `updateInterval`); the cached list is returned between refreshes. CPU
    /// percentages need two refreshes to be accurate (sysinfo diff
    /// semantics), so the very first call may report 0% usage.
    ///
    /// F6: sysinfo's per-core readings are normalized by the logical core
    /// count ([`normalize_process_cpu`]), so every CPU value here — list
    /// rows, tints, sorts and the detail modal alike — is a % of **total**
    /// system CPU on the 0.0–100.0 scale.
    pub fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        let now = Instant::now();
        if !process_refresh_due(self.last_process_sample, now, self.process_interval) {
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

        let cores = logical_core_count(system);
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
                cpu: normalize_process_cpu(p.cpu_usage(), cores),
                mem: p.memory(),
            })
            .collect();
        self.process_groups = reduce_by_name(&instances);
        self.process_groups.clone()
    }

    /// T26: fresh throughput sample on the configured interface (v1
    /// `networkTransferUpdate`; the app layer polls at v1's 2s
    /// `bandwidthUpdateInterval`). Returns `None` until the first sample
    /// establishes a counter baseline, or when sysinfo cannot read
    /// interfaces / no interface can be resolved.
    ///
    /// O3: a configured interface name (anything but `"default"`) wins when
    /// present; a name that vanished falls back to default-route resolution
    /// (graceful degradation, never a dead widget).
    pub fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        let networks = self.networks.as_mut().ok()?;
        networks.refresh(true);
        // Disjoint field borrows: the interface name vs. the counters.
        let iface = resolve_interface(&self.interface, networks)?;
        let data = networks.get(OsStr::new(&iface))?;
        let mut snapshot = self.net_tracker.observe(
            &iface,
            Instant::now(),
            data.total_received(),
            data.total_transmitted(),
        )?;
        // T2: link speed + operstate ride the same sysfs pass (no extra
        // reads, no shell); `None` speed/state degrades gracefully.
        snapshot.link_speed_mbps = data.transmit_link_speed().map(|bps| bps / 1_000_000);
        snapshot.oper_state = oper_state_label(data.operational_state());
        Some(snapshot)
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
    /// GPU source (NVML or amdgpu sysfs) answered the boot probe.
    pub fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        self.gpu.as_mut().and_then(GpuSource::sample)
    }

    /// T34/CG2: v1 `gpuPresent()` boot-probe result — gates the VRAM strip;
    /// true when NVML or (on Linux) an amdgpu card answered.
    pub fn gpu_available(&self) -> bool {
        self.gpu.is_some()
    }
}

/// T22 cadence gate: fires when never sampled or ≥ `interval` has elapsed.
/// Pure over injected `Instant`s so tests need no sleeping.
fn process_refresh_due(last: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last {
        None => true,
        Some(t) => now.saturating_duration_since(t) >= interval,
    }
}

/// O3: configured-interface preference (`"default"` / empty → auto-resolve
/// the egress interface); a configured name that is no longer present falls
/// back to default-route resolution instead of dead-ending the widget.
fn resolve_interface(interface: &str, networks: &Networks) -> Option<String> {
    if !interface.is_empty()
        && interface != "default"
        && networks.get(OsStr::new(interface)).is_some()
    {
        return Some(interface.to_string());
    }
    resolve_default_interface(networks)
}

/// F6: logical core count that per-process CPU% is normalized against —
/// sysinfo's detected CPU list (the same count its `cores × 100` cap uses),
/// falling back to the OS parallelism limit, then to 1. S2: shared with the
/// `sysinfo_snapshot` module.
pub(crate) fn logical_core_count(system: &System) -> usize {
    let detected = system.cpus().len();
    if detected > 0 {
        detected
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    }
}

impl Default for SysinfoProvider {
    fn default() -> Self {
        Self::new()
    }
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

/// Non-Linux platforms: no `/proc/meminfo` — `active`/`buffcache` stay 0
/// (the documented runtime degradation; the `&mut` reborrow at the call
/// site keeps the binding's mutability honest on every OS — PK4).
#[cfg(not(target_os = "linux"))]
fn fill_meminfo_detail(_mem: &mut MemorySnapshot) {}

#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod hwmon_tests;
