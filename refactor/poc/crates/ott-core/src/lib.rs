//! Over-the-Top telemetry core.
//!
//! This crate is UI-agnostic by contract: it MUST NOT depend on `egui`,
//! `eframe`, or any other UI crate.

pub mod config;
pub mod disk;
pub mod gpu;
pub mod mock_provider;
pub mod network;
pub mod probes;
pub mod process;
pub mod sysinfo_provider;
pub mod telemetry;
pub mod voronoi;

pub use config::{
    Config, DEFAULT_CPU_TEMP_INTERVAL_MS, DEFAULT_GPU_POLL_INTERVAL_MS, DEFAULT_HISTORY_SAMPLES,
    DEFAULT_MEMORY_POLL_INTERVAL_MS, DEFAULT_NETWORK_BANDWIDTH_INTERVAL_MS,
    DEFAULT_NETWORK_INTERFACE, DEFAULT_PING_INTERVAL_MS, DEFAULT_PING_TARGET,
    DEFAULT_POLL_INTERVAL_MS, DEFAULT_PROCESS_POLL_INTERVAL_MS, DEFAULT_WEB_INTERVAL_MS,
    DEFAULT_WEB_TARGET, MIN_POLL_INTERVAL_MS,
};
pub use disk::{build_partitions, PartitionInfo, RawPartition};
pub use gpu::{GpuSnapshot, NvmlGpuProvider};
pub use mock_provider::{mock_disk_partitions, mock_process_rows, MockTelemetryProvider};
pub use network::{resolve_default_interface, NetworkRateTracker, NetworkSnapshot};
pub use probes::{
    HttpProbe, MockHttpProbe, MockPingProbe, PingProbe, PingResult, ReqwestHttpProbe,
    SurgePingProbe, WebResult,
};
pub use process::{
    normalize_process_cpu, reduce_by_name, sort_groups, ProcessGroup, ProcessInstance, ProcessSort,
};
pub use sysinfo_provider::SysinfoProvider;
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
}

impl TelemetryProvider for SysinfoProvider {
    fn sample(&mut self) -> SystemSnapshot {
        sysinfo_provider::SysinfoProvider::sample(self)
    }

    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        SysinfoProvider::sample_processes(self)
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
        true
    }
}
