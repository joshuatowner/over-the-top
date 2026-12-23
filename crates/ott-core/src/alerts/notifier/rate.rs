//! AL2: E19 §7 storm protection — the 6-per-minute delivery rate limit
//! with the suppression suffix.
//!
//! [`RateGate`] is the pure policy (caller-supplied monotonic time —
//! fully deterministic in tests, no IO); [`RateLimitedNotifier`] is the
//! [`AlertNotifier`](super::AlertNotifier) wrapper applying it to any
//! inner sink. Intended for the single-owner alert sink task (AL4):
//! the gate mutex keeps state consistent under shared `&self`, but the
//! admit→deliver sequence is not atomic across threads — the limit is
//! best-effort storm protection, not a hard boundary.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{AlertNotifier, NotificationSpec, NotifyError};

/// E19 §7: max delivered notifications per window.
pub const RATE_LIMIT_MAX: usize = 6;
/// E19 §7: the rate-limit window.
pub const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

/// Pure 6-per-minute admission policy (E19 §7) — caller-supplied
/// monotonic `now`, no IO, deterministic in tests.
#[derive(Debug)]
pub struct RateGate {
    limit: usize,
    window: Duration,
    sent: VecDeque<Instant>,
    suppressed: usize,
}

impl RateGate {
    /// A gate allowing `limit` deliveries per `window`.
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            sent: VecDeque::new(),
            suppressed: 0,
        }
    }

    /// Admission decision for one notification at `now`: `false` =
    /// dropped by the limit (counts as a suppression carried by the
    /// next delivered notification's suffix).
    pub fn admit(&mut self, now: Instant) -> bool {
        self.prune(now);
        if self.sent.len() >= self.limit {
            self.suppressed += 1;
            false
        } else {
            true
        }
    }

    /// Record a successful delivery at `now` (the slot is consumed and
    /// the pending suppression suffix clears — a suffix only resets
    /// when a notification actually goes out).
    pub fn record_delivered(&mut self, now: Instant) {
        self.sent.push_back(now);
        self.suppressed = 0;
    }

    /// The pending `(+N more alert[s]) suppressed` suffix (E19 §7) —
    /// `None` when nothing was dropped since the last delivery.
    pub fn pending_suffix(&self) -> Option<String> {
        if self.suppressed == 0 {
            None
        } else {
            let plural = if self.suppressed == 1 { "" } else { "s" };
            Some(format!(
                " (+{} more alert{plural} suppressed)",
                self.suppressed
            ))
        }
    }

    /// Drops pending since the last delivered notification.
    pub fn suppressed(&self) -> usize {
        self.suppressed
    }

    /// Drop delivery stamps that left the window (saturating — a
    /// backwards clock never panics, it just keeps the stamps).
    fn prune(&mut self, now: Instant) {
        self.sent
            .retain(|ts| now.saturating_duration_since(*ts) < self.window);
    }
}

/// [`AlertNotifier`] wrapper applying the E19 §7 rate limit to any
/// inner sink: excess is dropped with [`NotifyError::RateLimited`],
/// and the next successful delivery appends the suppression suffix to
/// its body.
pub struct RateLimitedNotifier<N> {
    inner: N,
    gate: Mutex<RateGate>,
}

impl<N: AlertNotifier> RateLimitedNotifier<N> {
    /// Default policy: [`RATE_LIMIT_MAX`] per [`RATE_LIMIT_WINDOW`].
    pub fn new(inner: N) -> Self {
        Self::with_policy(inner, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW)
    }

    /// Custom limit/window (tests + future policy tuning).
    pub fn with_policy(inner: N, limit: usize, window: Duration) -> Self {
        Self {
            inner,
            gate: Mutex::new(RateGate::new(limit, window)),
        }
    }

    /// Rate-limited delivery at a caller-supplied monotonic `now`
    /// (deterministic in tests; production callers use
    /// [`AlertNotifier::send`]). A backend failure consumes no slot
    /// and keeps the pending suffix — the next successful delivery
    /// carries it.
    pub fn send_at(&self, spec: &NotificationSpec, now: Instant) -> Result<(), NotifyError> {
        let suffix = {
            let mut gate = self.gate.lock().expect("rate gate");
            if !gate.admit(now) {
                return Err(NotifyError::RateLimited);
            }
            gate.pending_suffix()
        };
        let mut spec = spec.clone();
        if let Some(suffix) = suffix {
            spec.body.push_str(&suffix);
        }
        self.inner.send(&spec)?;
        self.gate.lock().expect("rate gate").record_delivered(now);
        Ok(())
    }

    /// Drops pending since the last delivered notification (E19 §7's
    /// "excess dropped + logged" — the sink logs this counter).
    pub fn suppressed(&self) -> usize {
        self.gate.lock().expect("rate gate").suppressed()
    }

    /// The inner sink (availability passthrough + tests).
    pub fn inner(&self) -> &N {
        &self.inner
    }
}

impl<N: AlertNotifier> AlertNotifier for RateLimitedNotifier<N> {
    fn send(&self, spec: &NotificationSpec) -> Result<(), NotifyError> {
        self.send_at(spec, Instant::now())
    }

    fn available(&self) -> bool {
        self.inner.available()
    }
}
