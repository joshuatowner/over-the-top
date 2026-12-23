//! AL2: trait-abstracted desktop notification sink (E19 §6/§7).
//!
//! The engine is notify-agnostic — it emits [`AlertEvent`](super::AlertEvent)s
//! and never calls a notifier itself. This module is the delivery side:
//!
//! - [`AlertNotifier`] — the one `send`/`available`/`send_test_alert` seam;
//!   every platform backend sits behind it, so tests never touch a desktop.
//! - [`NotificationSpec`] / [`NotificationTone`] — the platform-neutral
//!   notification description with the E19 §7 severity mapping: `crit` ⇒
//!   persistent (XDG `Urgency::Critical` + `Timeout::Never`), `warn` ⇒
//!   transient 8 s banner (`Urgency::Normal`).
//! - [`RateLimitedNotifier`] / [`RateGate`] — E19 §7 storm protection: max
//!   6 notifications / 60 s, excess dropped, and the next delivered
//!   notification appends `(+N more alerts suppressed)`.
//! - [`NoopNotifier`] / [`MockNotifier`] — always-compiled sinks (silent
//!   fallback + recording test double).
//! - `DesktopNotifier` — the `notify-rust` XDG D-Bus adapter, strictly
//!   behind the off-by-default `desktop-notify` feature so the default
//!   build stays zero-D-Bus (`zbus` churn can never stall overnight
//!   builds).
//!
//! The delivery *policy* (one notification per `Fired`, no repeats while
//! firing, skip `desktop_notify = false` rules) belongs to the sink task
//! (AL4); `send` errors are logged by the sink, never propagated into the
//! engine (best-effort, E19 §7).

mod rate;
mod sinks;
mod spec;

#[cfg(feature = "desktop-notify")]
mod desktop;

#[cfg(feature = "desktop-notify")]
pub use desktop::DesktopNotifier;
pub use rate::{RateGate, RateLimitedNotifier, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW};
pub use sinks::{MockNotifier, NoopNotifier};
pub use spec::{NotificationSpec, NotificationTone};

use std::fmt;

/// Why a notification was not delivered (E19 §7 — best-effort: the sink
/// task logs these, they never propagate into the engine).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyError {
    /// No notification server reachable (headless host / XDG probe
    /// failed). The in-app annunciator remains the source of truth.
    Unavailable,
    /// The backend failed to deliver (message is for sink logging).
    Backend(String),
    /// Dropped by the 6/min storm-protection rate limit (E19 §7) — the
    /// next delivered notification carries the suppression suffix.
    RateLimited,
}

impl fmt::Display for NotifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotifyError::Unavailable => f.write_str("no notification server available"),
            NotifyError::Backend(msg) => write!(f, "notification backend failed: {msg}"),
            NotifyError::RateLimited => f.write_str("dropped by the 6/min notification rate limit"),
        }
    }
}

/// Desktop notification sink (E19 §6/§7) — the single seam the alert
/// sink task (AL4) drives.
///
/// Implementations must be `Send + Sync` (one instance per sink task)
/// and **best-effort**: `send` errors are logged by the sink, never
/// fed back into the [`AlertEngine`](super::AlertEngine).
pub trait AlertNotifier: Send + Sync {
    /// Deliver one notification (E19 §7: one per `Fired` transition,
    /// no repeats while firing — the cadence is the sink's job).
    fn send(&self, spec: &NotificationSpec) -> Result<(), NotifyError>;

    /// `true` when a notification backend can deliver (XDG server
    /// probe on Linux/BSD; the macOS/Windows backends work from a plain
    /// binary). `false` ⇒ the sink silently skips — the in-app
    /// annunciator remains the source of truth (E19 §7).
    fn available(&self) -> bool;

    /// The settings **send test alert** button (E19 §7 — iStat-style
    /// verification of the whole pipeline). Default: deliver the canned
    /// transient [`NotificationSpec::test_alert`].
    fn send_test_alert(&self) -> Result<(), NotifyError> {
        self.send(&NotificationSpec::test_alert())
    }
}

#[cfg(test)]
mod rate_tests;
#[cfg(test)]
mod tests;
