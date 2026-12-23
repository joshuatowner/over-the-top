//! AL2: the `notify-rust` XDG D-Bus desktop backend (E19 §7) — the
//! only place `notify-rust` (and its `zbus` stack) enters the build,
//! strictly behind the off-by-default `desktop-notify` feature so the
//! default build stays zero-D-Bus.
//!
//! Platform behaviour (E19 §1.3/§7):
//! - Linux/BSD: the XDG notification server over D-Bus. `available()`
//!   is a one-shot startup probe (`get_capabilities()`); no server ⇒
//!   `send` returns [`NotifyError::Unavailable`] and the in-app
//!   annunciator remains the source of truth.
//! - macOS: `NSUserNotificationCenter` works from a plain binary
//!   without an app bundle; the default backend ignores urgency (the
//!   `preview-macos-un` mapping is future work, E19 §1.3).
//! - Windows: winrt toasts work from console apps; reported available
//!   (no capability probe exists).

use std::sync::atomic::{AtomicBool, Ordering};

use notify_rust::{Notification, Timeout};

use super::{AlertNotifier, NotificationSpec, NotificationTone, NotifyError};

#[cfg(not(target_os = "macos"))]
use notify_rust::Urgency;

/// XDG app identity (E19 §7: `appname("Over-the-Top")`).
const APP_NAME: &str = "Over-the-Top";
/// Transient warn-banner lifetime (E19 §7: 8 s, self-dismissing).
const WARN_BANNER_MS: u32 = 8_000;

/// Real desktop backend (E19 §7). `available` caches the startup
/// probe result — a server that appears after launch is not picked up
/// until restart (E19 §7 probes at startup).
pub struct DesktopNotifier {
    available: AtomicBool,
}

impl DesktopNotifier {
    /// Construct + probe the notification server once (E19 §7). On a
    /// headless host the probe fails fast and `available()` stays
    /// `false` — delivery silently no-ops.
    pub fn new() -> Self {
        Self {
            available: AtomicBool::new(probe_server()),
        }
    }

    /// Skip the probe with a known availability (deterministic tests +
    /// headless sinks). `with_available(true)` + `send` really
    /// delivers — the caller owns that choice.
    pub fn with_available(available: bool) -> Self {
        Self {
            available: AtomicBool::new(available),
        }
    }
}

impl Default for DesktopNotifier {
    fn default() -> Self {
        Self::new()
    }
}

impl AlertNotifier for DesktopNotifier {
    fn send(&self, spec: &NotificationSpec) -> Result<(), NotifyError> {
        if !self.available() {
            return Err(NotifyError::Unavailable);
        }
        let mut notification = Notification::new();
        notification
            .appname(APP_NAME)
            .summary(&spec.title)
            .body(&spec.body);
        match spec.tone() {
            NotificationTone::Persistent => {
                // E19 §7: `Timeout::Never` is the reliable persistence
                // knob across servers (`Hint::Resident` is
                // server-dependent and XDG-only — E19 §1.3).
                #[cfg(not(target_os = "macos"))]
                notification.urgency(Urgency::Critical);
                notification.timeout(Timeout::Never);
            }
            NotificationTone::Transient => {
                #[cfg(not(target_os = "macos"))]
                notification.urgency(Urgency::Normal);
                notification.timeout(Timeout::Milliseconds(WARN_BANNER_MS));
            }
        }
        notification
            .show()
            .map(|_| ())
            .map_err(|err| NotifyError::Backend(err.to_string()))
    }

    fn available(&self) -> bool {
        self.available.load(Ordering::Relaxed)
    }
}

/// One-shot server probe (E19 §7 platform table). Linux/BSD: the XDG
/// capability probe. macOS/Windows: the default backends work from a
/// plain binary, so they report available.
#[cfg(all(unix, not(target_os = "macos")))]
fn probe_server() -> bool {
    notify_rust::get_capabilities().is_ok()
}

#[cfg(any(target_os = "macos", windows))]
fn probe_server() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The deterministic headless path: no server ⇒ every delivery is
    /// [`NotifyError::Unavailable`] (never a panic, never a popup).
    #[test]
    fn headless_notifier_is_unavailable() {
        let notifier = DesktopNotifier::with_available(false);
        assert!(!notifier.available());
        assert_eq!(
            notifier.send(&NotificationSpec::test_alert()),
            Err(NotifyError::Unavailable)
        );
        assert_eq!(notifier.send_test_alert(), Err(NotifyError::Unavailable));
    }

    /// The startup probe must not panic on any host (with a server,
    /// without one, or without a bus at all); `available()` is a
    /// cached bool either way. Deliveries are NOT exercised here —
    /// this host may carry a real notification server.
    #[test]
    fn startup_probe_is_safe() {
        let notifier = DesktopNotifier::new();
        let _ = notifier.available();
    }
}
