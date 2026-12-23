//! AL2 rate-limit tests (E19 §7) — deterministic via caller-supplied
//! monotonic stamps (`send_at`), no sleeps, no desktop.

use std::time::Duration;

use super::rate::{RateGate, RateLimitedNotifier, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW};
use super::sinks::MockNotifier;
use super::{AlertNotifier, NotificationSpec, NotifyError};
use crate::alerts::testutil::{at, base};

fn spec(body: &str) -> NotificationSpec {
    NotificationSpec {
        title: "t".to_string(),
        body: body.to_string(),
        severity: crate::alerts::Severity::Warn,
    }
}

/// The E19 §7 policy constants are pinned (6 / 60 s).
#[test]
fn policy_constants_pinned() {
    assert_eq!(RATE_LIMIT_MAX, 6);
    assert_eq!(RATE_LIMIT_WINDOW, Duration::from_secs(60));
}

/// The gate admits exactly `limit` deliveries per window; the excess
/// drops and counts as a pending suppression (singular grammar).
#[test]
fn gate_admits_up_to_limit() {
    let t0 = base();
    let mut gate = RateGate::new(3, Duration::from_secs(60));
    for _ in 0..3 {
        assert!(gate.admit(t0));
        gate.record_delivered(t0);
    }
    assert!(!gate.admit(t0));
    assert_eq!(gate.suppressed(), 1);
    assert_eq!(
        gate.pending_suffix().as_deref(),
        Some(" (+1 more alert suppressed)")
    );
}

/// Stamps leave the window after it elapses — delivery reopens.
#[test]
fn gate_window_slides() {
    let t0 = base();
    let mut gate = RateGate::new(2, Duration::from_secs(60));
    for _ in 0..2 {
        assert!(gate.admit(t0));
        gate.record_delivered(t0);
    }
    assert!(!gate.admit(t0));
    assert!(gate.admit(at(t0, 61)));
}

/// The suffix pluralizes and clears only on an actual delivery.
#[test]
fn gate_suffix_plural_and_clear() {
    let t0 = base();
    let mut gate = RateGate::new(1, Duration::from_secs(60));
    assert!(gate.admit(t0));
    gate.record_delivered(t0);
    assert!(!gate.admit(t0));
    assert!(!gate.admit(t0));
    assert_eq!(
        gate.pending_suffix().as_deref(),
        Some(" (+2 more alerts suppressed)")
    );
    gate.record_delivered(at(t0, 61));
    assert_eq!(gate.suppressed(), 0);
    assert_eq!(gate.pending_suffix(), None);
}

/// The wrapper delegates to the inner sink, gates the excess with
/// [`NotifyError::RateLimited`], and records nothing for drops.
#[test]
fn wrapper_gates_and_records() {
    let t0 = base();
    let mock = MockNotifier::new();
    let limiter = RateLimitedNotifier::with_policy(mock, 2, Duration::from_secs(60));
    assert!(limiter.inner().available());
    assert_eq!(limiter.send_at(&spec("a"), t0), Ok(()));
    assert_eq!(limiter.send_at(&spec("b"), t0), Ok(()));
    assert_eq!(
        limiter.send_at(&spec("c"), t0),
        Err(NotifyError::RateLimited)
    );
    assert_eq!(limiter.inner().sent_count(), 2);
    assert_eq!(limiter.suppressed(), 1);
}

/// The next *delivered* notification carries the suppression suffix
/// (E19 §7 storm protection) and the counter resets.
#[test]
fn wrapper_appends_suffix_to_next_delivered() {
    let t0 = base();
    let mock = MockNotifier::new();
    let limiter = RateLimitedNotifier::with_policy(mock, 1, Duration::from_secs(60));
    assert_eq!(limiter.send_at(&spec("first"), t0), Ok(()));
    assert_eq!(
        limiter.send_at(&spec("dropped"), t0),
        Err(NotifyError::RateLimited)
    );
    assert_eq!(limiter.send_at(&spec("after"), at(t0, 61)), Ok(()));
    assert_eq!(
        limiter.inner().last().map(|s| s.body),
        Some("after (+1 more alert suppressed)".to_string())
    );
    assert_eq!(limiter.suppressed(), 0);
}

/// A backend failure consumes no slot and keeps the pending suffix —
/// the next successful delivery still carries it (E19 §7 best-effort).
#[test]
fn wrapper_backend_failure_keeps_slot_and_suffix() {
    let t0 = base();
    let mock = MockNotifier::new();
    let limiter = RateLimitedNotifier::with_policy(mock, 1, Duration::from_secs(60));
    assert_eq!(limiter.send_at(&spec("first"), t0), Ok(()));
    assert_eq!(
        limiter.send_at(&spec("dropped"), t0),
        Err(NotifyError::RateLimited)
    );
    limiter
        .inner()
        .fail_with(Some(NotifyError::Backend("boom".to_string())));
    assert_eq!(
        limiter.send_at(&spec("fails"), at(t0, 61)),
        Err(NotifyError::Backend("boom".to_string()))
    );
    assert_eq!(limiter.suppressed(), 1);
    limiter.inner().fail_with(None);
    assert_eq!(limiter.send_at(&spec("recovers"), at(t0, 62)), Ok(()));
    assert_eq!(
        limiter.inner().last().map(|s| s.body),
        Some("recovers (+1 more alert suppressed)".to_string())
    );
    assert_eq!(limiter.suppressed(), 0);
}

/// `send_test_alert` rides the same gate (honest whole-pipeline
/// verification, E19 §7) and availability passes through.
#[test]
fn wrapper_test_alert_is_gated() {
    let t0 = base();
    let mock = MockNotifier::with_available(false);
    let limiter = RateLimitedNotifier::with_policy(mock, 1, Duration::from_secs(60));
    assert!(!limiter.available());
    assert_eq!(limiter.send_at(&spec("first"), t0), Ok(()));
    assert_eq!(limiter.send_test_alert(), Err(NotifyError::RateLimited));
}

/// The production `send` path (real clock) delivers under the default
/// 6/min policy — smoke only; the policy itself is pinned above.
#[test]
fn send_uses_real_clock() {
    let mock = MockNotifier::new();
    let limiter = RateLimitedNotifier::new(mock);
    assert_eq!(limiter.send(&spec("smoke")), Ok(()));
    assert_eq!(limiter.inner().sent_count(), 1);
}

/// Backwards stamps never panic (saturating prune keeps them fresh).
#[test]
fn gate_backwards_clock_is_safe() {
    let t0 = base();
    let mut gate = RateGate::new(2, Duration::from_secs(60));
    assert!(gate.admit(at(t0, 100)));
    gate.record_delivered(at(t0, 100));
    assert!(gate.admit(t0));
    gate.record_delivered(t0);
    assert!(!gate.admit(t0));
}
