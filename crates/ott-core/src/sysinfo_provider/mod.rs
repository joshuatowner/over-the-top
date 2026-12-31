//! Real system telemetry via the `sysinfo` crate (zero shell commands).
//!
//! CPU usage is computed from successive refreshes (sysinfo semantics), so
//! callers are expected to poll periodically. On Linux, CPU temperature is
//! read directly from `/sys/class/hwmon` (no `sensors` subprocess); on other
//! platforms it is reported as [`TempReading::Unavailable`].

use std::ffi::OsStr;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System, UpdateKind,
};

mod hwmon;
mod macos;
/// SA4 line-budget split: the memory detail fill (`/proc/meminfo` on Linux,
/// the M1 `used`-mirror fallback off it).
mod meminfo;
/// GN6: the socket-table sampler (the `sample_socket_table` inherent impl).
mod socket_table;
/// T38/SA4: the per-mount statvfs sample (free bytes + inode counts).
/// Linux-only — the call site in [`sample_disks`](Self::sample_disks)
/// degrades to `None` elsewhere.
#[cfg(target_os = "linux")]
mod statvfs;

use crate::config::Config;
use crate::disk::{build_partitions, filter_raw, PartitionInfo, RawPartition};
use crate::geoip::GeoResolver;
use crate::gpu::{GpuSnapshot, GpuSource};
use crate::network::{
    oper_state_label, resolve_default_interface, NetworkRateTracker, NetworkSnapshot,
};
use crate::process::{
    normalize_process_cpu, reduce_by_name, ProcStatusCounts, ProcessGroup, ProcessInstance,
};
use crate::sysinfo_provider::hwmon::read_cpu_temp;
// S2: the rated-max-freq reader is shared with the `sysinfo_snapshot` module.
pub(crate) use crate::sysinfo_provider::hwmon::read_rated_max_freq_khz;
use crate::sysinfo_snapshot::SystemInfoSnapshot;
use crate::telemetry::{CpuSnapshot, MemorySnapshot, SystemSnapshot, TempReading};

/// Telemetry provider backed by `sysinfo` + direct procfs/sysfs reads.
pub struct SysinfoProvider {
    // S2/F6b: `system`, `gpu`, `disks` and `networks` are `pub(crate)` so the
    // sibling `sysinfo_snapshot` module can build the cached one-shot
    // snapshot from them; still crate-internal (only via `new`/`with_config`).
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
    /// T26: live interface counters; F6b: the snapshot's network trio source.
    pub(crate) networks: Result<Networks, sysinfo::Error>,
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
    /// SA4: zombie (Z) + uninterruptible-sleep (D) counts from the last
    /// process-table walk (cached between the 3 s refreshes; written only
    /// on Linux — off-Linux it stays `None`, the honest degrade).
    proc_status: Option<ProcStatusCounts>,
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
            proc_status: None,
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
            // Unconditional: Linux fills active/buffcache from
            // `/proc/meminfo`; off Linux (M1) `active` mirrors the `used`
            // reading instead of staying a permanent `0`. The `&mut`
            // reborrow keeps the binding's mutability honest on every OS
            // (no `unused_mut` allow needed — PK4).
            meminfo::fill_meminfo_detail(&mut mem);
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
        // M5/DF7: frozen scalar → avg None (no fake live arc); max preserved (see `static_max_degrade`).
        #[cfg(target_os = "macos")]
        if let Some(pair) = macos::static_max_degrade(&freqs) {
            self.last_speed = pair;
            return self.last_speed;
        }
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
        // SA4: count Z/D states while the table is hot — zero extra I/O
        // (sysinfo parses /proc/<pid>/stat for every refreshed process
        // anyway); Linux-only, off-Linux the cache stays None (the
        // honest degrade — the alert rules stay dormant).
        #[cfg(target_os = "linux")]
        {
            use sysinfo::ProcessStatus;
            let mut counts = ProcStatusCounts::default();
            for p in system.processes().values() {
                match p.status() {
                    ProcessStatus::Zombie => counts.zombie += 1,
                    ProcessStatus::UninterruptibleDiskSleep => counts.d_state += 1,
                    _ => {}
                }
            }
            self.proc_status = Some(counts);
        }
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

    /// SA4: the zombie (Z) + uninterruptible-sleep (D) counts cached from
    /// the last [`sample_processes`](Self::sample_processes) walk — a
    /// plain cache read (no walk, no I/O); `None` before the first walk
    /// and on non-Linux (the honest degrade — the alert rules stay
    /// dormant).
    pub fn sample_proc_status(&self) -> Option<ProcStatusCounts> {
        self.proc_status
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
    /// `diskRows.tsx` pipeline). DF1: rows first pass through [`filter_raw`]
    /// (btop/df/duf pseudo-disk filter — 0 B, denied fs types, empty names);
    /// empty if the disk list cannot be read. macOS: M4 collapses APFS first.
    pub fn sample_disks(&mut self) -> Vec<PartitionInfo> {
        let Some(disks) = self.disks.as_mut().ok() else {
            return Vec::new();
        };
        disks.refresh(true);
        let raw: Vec<RawPartition> = disks
            .iter()
            .map(|d| {
                // T38/SA4: one statvfs per mount — free bytes (reserved
                // included) + inode counts, zero extra syscalls; the
                // whole sample degrades to None off-Linux (the inode
                // alert rows stay dormant there).
                #[cfg(target_os = "linux")]
                let (free, inodes) = match statvfs::statvfs_reading(d.mount_point()) {
                    Some(stat) => (Some(stat.free), stat.inodes),
                    None => (None, None),
                };
                #[cfg(not(target_os = "linux"))]
                let (free, inodes) = (None, None);
                RawPartition {
                    name: d.name().to_string_lossy().into_owned(),
                    mount_point: d.mount_point().to_string_lossy().into_owned(),
                    fs_type: d.file_system().to_string_lossy().into_owned(),
                    capacity: d.total_space(),
                    available: d.available_space(),
                    free,
                    inodes,
                }
            })
            .collect();
        let raw = filter_raw(raw);
        // M4: macOS mounts one APFS container as several browsable volumes
        // (the `/` + `/System/Volumes/Data` pair, user-created siblings,
        // system helpers) — collapse them to one bar per container before
        // the v1 pipeline (pure helper; fixture-tested on every OS).
        #[cfg(target_os = "macos")]
        let raw = crate::disk::macos::dedup_apfs_mounts(raw);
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

#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod hwmon_tests;
#[cfg(test)]
mod macos_tests;
