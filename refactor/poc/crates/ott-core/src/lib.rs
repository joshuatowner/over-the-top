//! Over-the-Top telemetry core.
//!
//! This crate is UI-agnostic by contract: it MUST NOT depend on `egui`,
//! `eframe`, or any other UI crate.

pub mod config;
pub mod mock_provider;
pub mod process;
pub mod sysinfo_provider;
pub mod telemetry;

pub use config::Config;
pub use mock_provider::{mock_process_rows, MockTelemetryProvider};
pub use process::{reduce_by_name, sort_groups, ProcessGroup, ProcessInstance, ProcessSort};
pub use sysinfo_provider::SysinfoProvider;
pub use telemetry::{
    CpuSnapshot, MemorySnapshot, RingBuffer, SystemSnapshot, TempReading, DEFAULT_RING_CAPACITY,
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
}

impl TelemetryProvider for SysinfoProvider {
    fn sample(&mut self) -> SystemSnapshot {
        sysinfo_provider::SysinfoProvider::sample(self)
    }

    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        SysinfoProvider::sample_processes(self)
    }
}

impl TelemetryProvider for MockTelemetryProvider {
    fn sample(&mut self) -> SystemSnapshot {
        mock_provider::MockTelemetryProvider::next_snapshot(self)
    }

    fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        reduce_by_name(&mock_process_rows())
    }
}
