//! SA4 line-budget split: the config-derived cadence interval helpers
//! (formerly inline in `mod.rs`). Pure config→`Duration` math, clamped
//! to ≥1ms so a 0 config value can never busy-loop a cadence.

use std::time::Duration;

/// Poll interval from config: O3/T1 clamps to the
/// [`ott_core::MIN_POLL_INTERVAL_MS`] floor (a sub-floor value would burn
/// CPU for no visible gain; 0ms would busy-loop the poll thread).
pub(super) fn poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.effective_poll_interval_ms())
}

/// O3: network throughput poll interval from config (v1 2s default),
/// clamped to ≥1ms (a 0ms value would sample network on every CPU poll).
pub(super) fn network_bandwidth_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.network_bandwidth_interval_ms.max(1))
}

/// T19: memory refresh interval from config, clamped to ≥1ms (a 0ms value
/// would refresh memory on every frame — the opposite of the calm cadence).
pub(super) fn memory_poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.memory_poll_interval_ms.max(1))
}

/// T34: GPU poll interval from config (v1 4s default), clamped to ≥1ms.
pub(super) fn gpu_poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.gpu_poll_interval_ms.max(1))
}
