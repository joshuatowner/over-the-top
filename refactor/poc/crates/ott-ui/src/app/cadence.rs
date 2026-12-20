//! Per-subsystem refresh cadence gate (T19), split out of `mod.rs` to keep
//! the app module under the T24 500-line file-size gate.

use std::time::Duration;

/// Per-subsystem refresh cadence (T19): a subsystem (here, the memory block
/// matrix) updates on its own calmer interval than the main telemetry stream,
/// so memory never churns on every 1s poll. Time is injected as elapsed
/// milliseconds by the caller, keeping the gate fully deterministic under
/// test (no wall-clock dependency inside this type).
#[derive(Debug, Clone)]
pub struct UpdateCadence {
    interval: Duration,
    last_update_ms: Option<u64>,
}

impl UpdateCadence {
    /// A cadence that refreshes at most once per `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_update_ms: None,
        }
    }

    /// Refresh interval of this gate.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// `true` (and stamps `now_ms`) when at least `interval` has elapsed
    /// since the last update; the very first call always fires so the
    /// subsystem renders immediately at startup.
    pub fn due(&mut self, now_ms: u64) -> bool {
        match self.last_update_ms {
            None => {
                self.last_update_ms = Some(now_ms);
                true
            }
            Some(last) if now_ms.saturating_sub(last) >= self.interval.as_millis() as u64 => {
                self.last_update_ms = Some(now_ms);
                true
            }
            Some(_) => false,
        }
    }
}
