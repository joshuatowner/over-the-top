//! Over-the-Top telemetry core.
//!
//! This crate is UI-agnostic by contract: it MUST NOT depend on `egui`,
//! `eframe`, or any other UI crate.

pub mod alerts;
pub mod battery;
pub mod clock;
pub mod config;
pub mod disk;
pub mod disk_deep;
pub mod disk_io;
pub mod disk_smart;
pub mod file_usage;
pub mod geoip;
pub mod gpu;
pub mod host_stats;
pub mod mock_provider;
pub mod net_diag;
pub mod net_err;
pub mod net_ports;
pub mod net_sockets;
pub mod net_wifi;
pub mod network;
pub mod probes;
pub mod process;
pub mod sysinfo_provider;
pub mod sysinfo_snapshot;
pub mod telemetry;
pub mod voronoi;

// CG4: shared macOS IOKit/CoreFoundation FFI for the cross-platform
// collectors (battery + disk_deep in CG4; disk_io/net_sockets in CG5 —
// the disk_io macOS walk reuses these helpers, net_sockets adds none).
// Declared only on macOS — Linux/Windows builds never see it.
#[cfg(target_os = "macos")]
mod xplat;

pub use alerts::{
    ActiveAlert, AlertEngine, AlertEvent, Metric, MetricSnapshot, MetricValue, Op, Rule, RuleView,
    Scope, Severity, Threshold,
};
pub use battery::{
    BatteryHistory, BatteryHistorySample, BatteryProvider, BatterySnapshot, BatteryState,
    MockBatteryProvider, PlugEvent, SysfsBatteryProvider, ETA_WINDOW_S, HISTORY_MAX_SAMPLES,
    HISTORY_WINDOW_S, LOW_SOC_PCT, MIN_ETA_SPAN_S, POWER_EWMA_TAU_S,
};
// W1a: the zero-dep local-timezone wall-clock formatter.
pub use clock::{format_local_clock, format_wall_clock, local_hour_minute, utc_hour_minute};
pub use config::{
    Config, DetailWindowMode, DEFAULT_CPU_SPEED_INTERVAL_MS, DEFAULT_CPU_TEMP_INTERVAL_MS,
    DEFAULT_GPU_POLL_INTERVAL_MS, DEFAULT_HISTORY_SAMPLES, DEFAULT_MEMORY_POLL_INTERVAL_MS,
    DEFAULT_NETWORK_BANDWIDTH_INTERVAL_MS, DEFAULT_NETWORK_INTERFACE, DEFAULT_PING_INTERVAL_MS,
    DEFAULT_PING_TARGET, DEFAULT_POLL_INTERVAL_MS, DEFAULT_PROCESS_POLL_INTERVAL_MS,
    DEFAULT_SUNBURST_DEPTH, DEFAULT_TREEMAP_DEPTH, DEFAULT_WEB_INTERVAL_MS, DEFAULT_WEB_TARGET,
    MAX_SUNBURST_DEPTH, MAX_TREEMAP_DEPTH, MIN_POLL_INTERVAL_MS, MIN_SUNBURST_DEPTH,
    MIN_TREEMAP_DEPTH,
};
pub use disk::{build_partitions, display_label, InodeCounts, PartitionInfo, RawPartition};
pub use disk_deep::{
    mock_partition_usage, Bus, DiskClass, DiskInventoryProvider, DiskPartition, MockDiskInventory,
    PartitionUsage, PhysicalDisk, SysfsDiskInventory,
};
pub use disk_io::{
    DiskIoCounters, DiskIoProvider, DiskIoSample, DiskIoTracker, ProcDiskIo, SystemDiskIo,
};
pub use disk_smart::{
    CachedSmartBackend, HealthSource, MockSmartBackend, NoSmartBackend, NvmeHwmonTemp,
    SmartAttribute, SmartBackend, SmartHealth, SmartSnapshot, SmartUnavailableReason,
    SMART_CACHE_MIN_S,
};
// SA1: the real UDisks2 SMART backend (Linux + `udisks` feature only).
#[cfg(all(feature = "udisks", target_os = "linux"))]
pub use disk_smart::udisks::UdisksSmartBackend;
pub use file_usage::{
    mock_file_usage_tree, nested_treemap, recommended_workers, squarified_treemap,
    sunburst_ring_radii, sunburst_rings, sunburst_spans, DirFinished, DirectFile, FileNode,
    MockFileUsage, MockFileUsageTree, NestedGroup, NestedOpts, NestedTile, NodeFlags, PoolWalker,
    Progress, Rect, ScanEvent, ScanJob, ScanOptions, ScanSummary, ScanWalker, SunburstArc,
    SunburstRing, TopFile, ARENA_ROOT, CHANNEL_CAP, DIRECT_FILES_K, MOCK_GB,
};
pub use geoip::{
    default_fetch, discover_mmdb, geoip_data_dir, install_payload, is_local_ip, DbFetch, DbPayload,
    DbSource, DownloadStatus, GeoDb, GeoDbKind, GeoHit, GeoIpDownloader, GeoResolver, GeoStatus,
    MmdbGeoDb, MockGeoDb, DB_FILE_NAME, DB_IP_ATTRIBUTION, GEO_CACHE_CAP,
};
pub use gpu::{GpuSnapshot, NvmlGpuProvider};
// SA4: the cheap global host-metrics bundle (iowait / load / PSI / net
// errors+drops) behind one 1 Hz feed.
pub use host_stats::{HostReadings, HostStats, PsiResource, PsiSample};
pub use mock_provider::{mock_disk_partitions, mock_process_rows, MockTelemetryProvider};
pub use net_diag::{
    build_dns_query, is_stub_resolver, live_default_route_v4, live_default_route_v6,
    live_icmp_probe, parse_default_route_v4, parse_default_route_v6, parse_dns_response,
    parse_resolv_conf, rcode_label, BurstReading, DefaultRoute, DefaultRouteV6, DnsKind,
    DnsOutcome, DnsProbe, DnsResponse, DnsTiming, HopOutcome, HopTracer, RttReading, TraceHop,
    TraceLimits, TraceReport,
};
pub use net_diag::{burst_from_results, compute_jitter_ms, compute_loss_pct, ping_burst};
pub use net_ports::{
    build_live_ports_view, build_ports_view, classify_exposure, is_ports_row, live_iface_networks,
    owner_token, port_class, unwrap_v4_mapped, Exposure, PortClass, PortGroup, PortMember,
    PortsCensus, PortsView, RowLabel,
};
pub use net_sockets::{
    owner_coverage, surface_host, surface_user, MockSocketProvider, OwnerCoverage, ProcNetSockets,
    Proto, SocketChurnTracker, SocketDiff, SocketProvider, SocketRow, SocketState, SocketTable,
};
pub use net_wifi::{
    band_from_mhz, channel_from_mhz, detect as detect_wifi_radios, live_rfkill, live_wifi_provider,
    rfkill_from, MockWifiProvider, RfkillEntry, RfkillKind, UnsupportedWifiProvider,
    WifiAssociation, WifiBand, WifiChannel, WifiChannelWidth, WifiDetection, WifiIfType,
    WifiNeighbor, WifiProvider, WifiRadio, WifiSample, WifiSecurity, WifiSnapshot,
    WifiStationStats, WifiSurveyEntry,
};
pub use network::{
    list_interface_names, resolve_default_interface, NetworkRateTracker, NetworkSnapshot,
};
pub use probes::{
    HttpProbe, MockHttpProbe, MockPingProbe, PingProbe, PingResult, ReqwestHttpProbe,
    SurgePingProbe, UnavailablePingProbe, WebResult,
};
pub use process::{
    normalize_process_cpu, reduce_by_name, sort_groups, ProcStatusCounts, ProcessGroup,
    ProcessInstance, ProcessSort,
};
pub use sysinfo_provider::SysinfoProvider;
pub use sysinfo_snapshot::{DiskSummary, SystemInfoSnapshot};
pub use telemetry::{
    CpuSnapshot, MemorySnapshot, RingBuffer, SystemSnapshot, TempReading, DEFAULT_RING_CAPACITY,
};
pub use voronoi::{
    build_adjacency, build_diagram, clip_to_disk, edge_proportional_assign, eroding_river_assign,
    evaluate_run, filter_min_proportional_sites, generate_sites, lloyd_relaxation, mark_used_cells,
    optimizing_assign, polygon_area, polygon_centroid, target_cell_counts, v1_disk_site_config,
    Adjacency, Bbox, BorderPath, Cell, ClusterRequest, ClusteredCell, Diagram, DiskAnalyzer, Prng,
    Pt, Site, SiteConfig, BOUNDARY_RADIUS_FACTOR, RIVER, V1_OPTIMIZER_RUNS,
    V1_RELAXATION_ITERATIONS, V1_VISIBLE_RADIUS,
};

/// Source of [`SystemSnapshot`] telemetry.
///
/// Implementations must be cheap enough to call on a polling loop; blocking
/// work belongs on the caller's thread (e.g. a background poll thread).
pub trait TelemetryProvider: Send {
    /// Take a fresh system snapshot.
    fn sample(&mut self) -> SystemSnapshot;

    /// T25: grouped, read-only process list; implementations cache between
    /// refreshes. Default: no process telemetry.
    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        Vec::new()
    }

    /// SA4: zombie (Z) + uninterruptible-sleep (D) process counts from
    /// the provider's last process-table walk (cached between the 3 s
    /// refreshes; a plain cache read — no walk, no I/O). Default: `None`
    /// — providers without the walk keep the `ZombieProcCount` /
    /// `DStateProcCount` rules dormant.
    fn sample_proc_status(&mut self) -> Option<ProcStatusCounts> {
        None
    }

    /// T26: network throughput sample (up/down bytes-per-second on the
    /// resolved default interface). Default: no network telemetry.
    fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        None
    }

    /// T29: filtered + sorted partition list for the disk widget.
    /// Default: no disk telemetry.
    fn sample_disks(&mut self) -> Vec<PartitionInfo> {
        Vec::new()
    }

    /// T34: GPU/VRAM sample (v1 `GpuUsageUpdate`). Default: no GPU telemetry.
    fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        None
    }

    /// T34: whether this provider can report GPU telemetry (v1 boot probe
    /// `gpuPresent()`). Default: no GPU.
    fn gpu_available(&self) -> bool {
        false
    }

    /// BA5: aggregated system battery sample (E06 §4). Default: no battery —
    /// the desktop auto-hide contract; the layout reserves zero space for it.
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        None
    }

    /// BA5: whether this provider can report battery telemetry (boot probe,
    /// E06 §4: desktops / UPS-only / non-Linux read `false` and the battery
    /// band collapses with a 0px reserved gap).
    fn battery_available(&self) -> bool {
        false
    }

    /// GN6: one Global Network tick — the socket table + per-row geo hits +
    /// the geo load state (E15 §2.5 cadence). Default: the empty table
    /// (GEO-OFFLINE) — the container / non-Linux seam; the surface degrades
    /// per field instead of hiding (E15 §3.4).
    fn sample_socket_table(&mut self) -> SocketTable {
        SocketTable::empty()
    }

    /// PA10: re-scan the GeoIP drop directory and hot-reload the geo
    /// resolver, so a one-click DB install lights up the map / globe / CC
    /// column with zero app restart. Default: no-op (providers without a
    /// geo layer keep the GEO-OFFLINE degrade).
    fn reload_geo(&mut self) {}

    /// S2: one-shot system identity snapshot (OS/kernel/hostname/uptime,
    /// CPU identity, RAM/swap totals, GPU model, disk inventory) for the
    /// System Info detail view. Default: [`SystemInfoSnapshot::unavailable`]
    /// — providers that cannot report system identity keep the default and
    /// the view renders its "Unavailable" rows.
    fn system_info(&mut self) -> SystemInfoSnapshot {
        SystemInfoSnapshot::unavailable()
    }

    /// DD5: physical-disk inventory for the Disk Deep-Dive (DD1 scan).
    /// Default: no disks — the container/chroot seam where the deep-dive
    /// entry never opens.
    fn sample_disk_inventory(&mut self) -> Vec<PhysicalDisk> {
        Vec::new()
    }

    /// DD5: SMART snapshot for one physical disk (DD3 backend contract;
    /// `None` = the backend has no story for the device). Default: none.
    fn smart_snapshot(&mut self, disk: &str) -> Option<SmartSnapshot> {
        let _ = disk;
        None
    }

    /// DD5: per-partition mount/usage join rows for the deep-dive partition
    /// map (E09 §6). Default: empty — the map degrades to `—` mounts.
    fn sample_partition_usage(&mut self) -> Vec<PartitionUsage> {
        Vec::new()
    }
}

/// SA1: the Linux + `udisks` SMART path — the real UDisks2 backend
/// behind the ≥60 s [`CachedSmartBackend`] + sleeping-drive guard. The
/// cache and its lazy bus connection live in a process-wide static (one
/// SMART cache per process is the right resource model; the host's
/// drives are provider-independent). A panic under the lock cannot
/// corrupt snapshots (immutable clones), so poison is ignored.
#[cfg(all(feature = "udisks", target_os = "linux"))]
fn udisks_smart_snapshot(disk: &str) -> Option<SmartSnapshot> {
    use std::sync::Mutex;
    static SMART_CACHE: Mutex<Option<CachedSmartBackend<disk_smart::udisks::UdisksSmartBackend>>> =
        Mutex::new(None);
    let mut guard = SMART_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let cache = guard.get_or_insert_with(|| {
        CachedSmartBackend::new(disk_smart::udisks::UdisksSmartBackend::new())
    });
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut snapshot = cache.poll(disk, now_s)?;
    // DF3 §3.2: the hwmon composite temp fills whenever the snapshot
    // reports none (NVMe-only reader; reading never wakes a drive).
    if snapshot.temp_c.is_none() {
        snapshot.temp_c = disk_smart::NvmeHwmonTemp.temp_c(disk);
    }
    Some(snapshot)
}

/// T7c: the Windows unprivileged SMART path — `Win32SmartBackend`
/// (query-only `\\.\PhysicalDrive<N>` opens; the NVMe SMART/Health log
/// page or `IOCTL_STORAGE_PREDICT_FAILURE`) behind the same ≥60 s
/// [`CachedSmartBackend`] sleeping-drive guard as the UDisks seam. Same
/// process-wide static shape: one SMART cache per process (the host's
/// drives are provider-independent); poison is ignored (immutable
/// clones). No hwmon temp fill — the NVMe log page carries the composite
/// temperature itself, and the predict lane degrades it to `None`
/// honestly (the admin-only ATA attribute table stays deferred, DE1 §0).
#[cfg(target_os = "windows")]
fn win32_smart_snapshot(disk: &str) -> Option<SmartSnapshot> {
    use std::sync::Mutex;
    static SMART_CACHE: Mutex<Option<CachedSmartBackend<disk_smart::Win32SmartBackend>>> =
        Mutex::new(None);
    let mut guard = SMART_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let cache = guard.get_or_insert_with(|| CachedSmartBackend::new(disk_smart::Win32SmartBackend));
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    cache.poll(disk, now_s)
}

impl TelemetryProvider for SysinfoProvider {
    fn sample(&mut self) -> SystemSnapshot {
        sysinfo_provider::SysinfoProvider::sample(self)
    }

    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        SysinfoProvider::sample_processes(self)
    }

    fn sample_proc_status(&mut self) -> Option<ProcStatusCounts> {
        SysinfoProvider::sample_proc_status(self)
    }

    fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        sysinfo_provider::SysinfoProvider::sample_network(self)
    }

    fn sample_disks(&mut self) -> Vec<PartitionInfo> {
        sysinfo_provider::SysinfoProvider::sample_disks(self)
    }

    fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        sysinfo_provider::SysinfoProvider::sample_gpu(self)
    }

    fn gpu_available(&self) -> bool {
        SysinfoProvider::gpu_available(self)
    }

    fn system_info(&mut self) -> SystemInfoSnapshot {
        sysinfo_provider::SysinfoProvider::system_info(self)
    }

    fn sample_disk_inventory(&mut self) -> Vec<PhysicalDisk> {
        // DD5/CG4/T7a: the platform inventory source is a stateless
        // unit struct (sysfs on Linux, the IOKit IOMedia walk on
        // macOS, the query-only storage-IOCTL lane on Windows).
        let disks = disk_deep::SystemDiskInventory.scan_disks();
        // DF5: the optional cached UDisks2 `IdType`/`IdLabel`
        // enrichment (Linux + `udisks` feature; ≥60 s process-wide
        // cache — the shell re-samples per frame, so the D-Bus
        // surface is never touched per frame). Without the feature or
        // with the bus down, every field honestly stays `None` and the
        // sysfs `PARTNAME` from the scan is the whole story.
        #[cfg(all(feature = "udisks", target_os = "linux"))]
        return disk_deep::enrich_inventory(disks);
        #[cfg(not(all(feature = "udisks", target_os = "linux")))]
        disks
    }

    fn smart_snapshot(&mut self, disk: &str) -> Option<SmartSnapshot> {
        // SA1 (Linux + `udisks`): the real UDisks2 backend behind the
        // ≥60 s cache + sleeping-drive guard — the detail shell
        // re-samples per frame, so the backend must never be touched
        // per frame; the process-wide static cache lives in
        // `udisks_smart_snapshot` above.
        #[cfg(all(feature = "udisks", target_os = "linux"))]
        return udisks_smart_snapshot(disk);
        // T7c (Windows): the unprivileged query-only lane — the NVMe
        // SMART/Health log page / `IOCTL_STORAGE_PREDICT_FAILURE`
        // behind the same ≥60 s guard, zero UAC, zero D-Bus (the
        // `udisks` feature is Linux-only, so the two branches never
        // overlap).
        #[cfg(target_os = "windows")]
        return win32_smart_snapshot(disk);
        // DD5/E10 §4 default build (no `udisks` feature): zero D-Bus —
        // every drive answers `Unavailable(NoClient)` (DF2 §3.1: the
        // honest build-lacks-client story, true even where `udisksd`
        // runs).
        #[cfg(not(any(target_os = "windows", all(feature = "udisks", target_os = "linux"))))]
        {
            let mut backend = disk_smart::NoSmartBackend;
            let mut snapshot = backend.smart_for(disk)?;
            // DF3 §3.2: the one unprivileged health field — the kernel
            // hwmon composite temp — fills whenever the snapshot reports
            // none, so stat row and ledger agree (NVMe-only: the reader
            // rejects every non-NVMe name, so other families keep their
            // honest degrade; reading hwmon never wakes a drive — the
            // kernel fetches the SMART log internally).
            if snapshot.temp_c.is_none() {
                snapshot.temp_c = disk_smart::NvmeHwmonTemp.temp_c(disk);
            }
            Some(snapshot)
        }
    }

    fn sample_partition_usage(&mut self) -> Vec<PartitionUsage> {
        // DF1: the zero-dep /proc/self/mounts join — device names match
        // the DD1 sysfs scan exactly (`/dev/nvme0n1p6` → `nvme0n1p6`),
        // so the deep-dive partition map populates on real hosts.
        disk_deep::mounts::live_partition_usage()
    }

    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        // BA5/E06/CG4: the platform battery source is a stateless unit
        // struct (sysfs / GetSystemPowerStatus / IOPowerSources).
        battery::SystemBatteryProvider.sample_battery()
    }

    fn battery_available(&self) -> bool {
        // E06 §4 desktop probe: a cheap platform scan decides
        // availability (CG4: same source as `sample_battery`).
        battery::SystemBatteryProvider.sample_battery().is_some()
    }

    fn sample_socket_table(&mut self) -> SocketTable {
        // GN6: the zero-shell /proc/net table over the cached geo resolver.
        SysinfoProvider::sample_socket_table(self)
    }

    fn reload_geo(&mut self) {
        // PA10: re-scan the drop dir after a one-click install (hot reload).
        SysinfoProvider::reload_geo(self)
    }
}

impl TelemetryProvider for MockTelemetryProvider {
    fn sample(&mut self) -> SystemSnapshot {
        mock_provider::MockTelemetryProvider::next_snapshot(self)
    }

    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        reduce_by_name(&mock_process_rows())
    }

    fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        mock_provider::MockTelemetryProvider::sample_network(self)
    }

    fn sample_disks(&mut self) -> Vec<PartitionInfo> {
        mock_provider::mock_disk_partitions()
    }

    fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        mock_provider::MockTelemetryProvider::sample_gpu(self)
    }

    fn gpu_available(&self) -> bool {
        mock_provider::MockTelemetryProvider::gpu_available(self)
    }

    fn system_info(&mut self) -> SystemInfoSnapshot {
        mock_provider::MockTelemetryProvider::system_info(self)
    }

    fn sample_disk_inventory(&mut self) -> Vec<PhysicalDisk> {
        // DD5: the deterministic E09 §6 three-disk inventory.
        disk_deep::MockDiskInventory::standard().scan_disks()
    }

    fn smart_snapshot(&mut self, disk: &str) -> Option<SmartSnapshot> {
        // DD5: the deterministic E10 §6 three-disk SMART contract.
        disk_smart::MockSmartBackend::standard().smart_for(disk)
    }

    fn sample_partition_usage(&mut self) -> Vec<PartitionUsage> {
        // DD5: the §6 mount/usage join for all three mock disks.
        disk_deep::MockDiskInventory::standard()
            .scan_disks()
            .iter()
            .flat_map(|d| mock_partition_usage(&d.name))
            .collect()
    }

    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        mock_provider::MockTelemetryProvider::sample_battery(self)
    }

    fn battery_available(&self) -> bool {
        mock_provider::MockTelemetryProvider::battery_available(self)
    }

    fn sample_socket_table(&mut self) -> SocketTable {
        // GN6: the deterministic E15 §6 18-row table over the MockGeoDb
        // country lens (the r2 sheet's exact story: GEO LOADED + partial
        // ownership). The mock resolver is rebuilt per tick — an in-memory
        // table, no file I/O to cache.
        let mut sockets = MockSocketProvider::standard();
        let rows = sockets.sample_sockets();
        let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
        let geo = resolver.status().clone();
        let hits = rows
            .iter()
            .map(|row| match row.raddr {
                Some(ip) => resolver.resolve(ip),
                None => GeoHit::unknown(),
            })
            .collect();
        SocketTable { rows, hits, geo }
    }
}
