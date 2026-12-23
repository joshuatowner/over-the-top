//! AL2: the always-compiled sinks — the silent fallback and the
//! recording test double (E19 §10: "Notifier mock records
//! NotificationSpecs — no desktop needed in CI"). Both ship unconditionally:
//! `NoopNotifier` is the default sink whenever the `desktop-notify`
//! feature is off or the XDG probe fails, and `MockNotifier` backs the
//! AL4/AL5 sink tests and preview fixtures.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::{AlertNotifier, NotificationSpec, NotifyError};

/// Silent fallback sink — no server probe, no delivery (E19 §7: "no
/// server ⇒ notifications silently skipped — the in-app annunciator
/// remains the source of truth").
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoopNotifier;

impl AlertNotifier for NoopNotifier {
    fn send(&self, _spec: &NotificationSpec) -> Result<(), NotifyError> {
        Ok(())
    }

    fn available(&self) -> bool {
        false
    }
}

/// Recording test double (E19 §10) — captures every delivered
/// [`NotificationSpec`] so sink tests never touch a desktop. `Send +
/// Sync` behind mutexes, so it composes with
/// [`RateLimitedNotifier`](super::RateLimitedNotifier).
#[derive(Debug, Default)]
pub struct MockNotifier {
    available: AtomicBool,
    sent: Mutex<Vec<NotificationSpec>>,
    fail: Mutex<Option<NotifyError>>,
}

impl MockNotifier {
    /// A recording mock with `available() == true` (the interesting
    /// case for sink tests).
    pub fn new() -> Self {
        Self {
            available: AtomicBool::new(true),
            ..Default::default()
        }
    }

    /// A mock with a specific availability (headless simulation).
    pub fn with_available(available: bool) -> Self {
        Self {
            available: AtomicBool::new(available),
            ..Default::default()
        }
    }

    /// Flip availability at runtime.
    pub fn set_available(&self, available: bool) {
        self.available.store(available, Ordering::Relaxed);
    }

    /// Inject a `send` failure — while set, every `send` returns it
    /// and records nothing (for the sink's error-logging path); `None`
    /// clears the injection.
    pub fn fail_with(&self, fail: Option<NotifyError>) {
        *self.fail.lock().expect("fail") = fail;
    }

    /// All specs delivered so far, in order.
    pub fn sent(&self) -> Vec<NotificationSpec> {
        self.sent.lock().expect("sent").clone()
    }

    /// The most recent delivered spec, if any.
    pub fn last(&self) -> Option<NotificationSpec> {
        self.sent.lock().expect("sent").last().cloned()
    }

    /// Number of delivered specs.
    pub fn sent_count(&self) -> usize {
        self.sent.lock().expect("sent").len()
    }

    /// Forget everything delivered and clear failure injection.
    pub fn clear(&self) {
        self.sent.lock().expect("sent").clear();
        *self.fail.lock().expect("fail") = None;
    }
}

impl AlertNotifier for MockNotifier {
    fn send(&self, spec: &NotificationSpec) -> Result<(), NotifyError> {
        if let Some(err) = self.fail.lock().expect("fail").clone() {
            return Err(err);
        }
        self.sent.lock().expect("sent").push(spec.clone());
        Ok(())
    }

    fn available(&self) -> bool {
        self.available.load(Ordering::Relaxed)
    }
}
