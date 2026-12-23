//! Per-subsystem refresh cadence gate (T19), split out of `mod.rs` to keep
//! the app module under the T24 500-line file-size gate.

use std::time::Duration;

/// Per-subsystem refresh cadence (T19): a subsystem updates on its own
/// calmer interval than the main telemetry stream, so memory never churns on
/// every 1s poll. Time is injected as elapsed milliseconds by the caller —
/// no wall-clock dependency inside this type.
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

    /// N2: stamp the gate as fired at `now_ms` without testing — a subsystem
    /// emission driven by another event (a raw network sample arriving) keeps
    /// the free-running cadence phase-locked to it, so the next `due` waits a
    /// full interval instead of double-firing on the same frame.
    pub fn note(&mut self, now_ms: u64) {
        self.last_update_ms = Some(now_ms);
    }
}

impl super::OverTheTopApp {
    /// F7: the delay until the next frame that can change the rendered
    /// output — the fastest moving source wins (dial ease → speed walk →
    /// fades, badge fades, the dotflow's between-sample walk), snapped to an
    /// event landing sooner. `None` when nothing moves: the app sleeps until
    /// the poller's `request_repaint` lands the next sample (F1 measured the
    /// old fixed 33ms re-arm at 100% duty, 30–44 Hz forever).
    ///
    /// W3: lives here (repaint-cadence scheduling) to keep `mod.rs` under the
    /// 500-line gate while the var_c wiring + zoom land.
    pub(super) fn repaint_delay_ms(&self, now_ms: u64) -> Option<u64> {
        let cpu = self.cpu_anims.repaint_step_ms(now_ms);
        let net = self.net_status.repaint_step_ms(now_ms);
        let flow = self.network.emission_step_ms(now_ms);
        cpu.into_iter().chain(net).chain(flow).min()
    }
}
