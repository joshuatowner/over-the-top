//! AL1: engine event stream + view models (E19 §6).
//!
//! The engine is **notify-agnostic**: it emits [`AlertEvent`]s and exposes
//! query methods; `ott-ui` subscribes for enter/exit transitions and reads
//! [`ActiveAlert`]s for the persistent annunciator surface, while a thin
//! sink task drains events into the desktop [`Notifier`](crate::alerts)
//! (AL2). Wall-clock stamps use `SystemTime`; state-machine timing is
//! monotonic (`Instant`), so [`AlertEvent::Resolved`] durations are exact
//! and test-deterministic.

use std::time::{Duration, SystemTime};

use super::rule::{Metric, Op, Scope, Severity, Threshold};

/// One alert state transition (E19 §6).
///
/// `Fired` carries the value/threshold at the transition (bool metrics map
/// `true` → 1.0 / `false` → 0.0); `Resolved` carries the total firing
/// duration. Emitted exactly once per transition — **no repeats** while
/// firing (v1, E19 §5.3/§7).
#[derive(Debug, Clone, PartialEq)]
pub enum AlertEvent {
    /// A rule instance entered [`Firing`](enum@AlertEvent) — the condition
    /// held for `for_seconds` and the warmup window had passed.
    Fired {
        /// The rule's `id`.
        rule_id: String,
        /// Scope key: `None` for global rules, device/target name for
        /// `disk`/`host` rules (E19 §3.1).
        scope: Option<String>,
        /// The rule's severity.
        severity: Severity,
        /// The monitored metric.
        metric: Metric,
        /// Observed value at the transition (bool → 1.0/0.0).
        value: f64,
        /// The rule's threshold as `f64` (bool → 1.0/0.0).
        threshold: f64,
        /// The rule's debounce hold that had to elapse.
        for_seconds: f64,
        /// Wall-clock emission time.
        at: SystemTime,
    },
    /// A firing instance resolved (condition went false, the metric went
    /// unavailable, the rule was disabled/removed, or its scope retired) —
    /// always pairs a prior [`Fired`](AlertEvent::Fired) (E19 §5).
    Resolved {
        /// The rule's `id`.
        rule_id: String,
        /// Scope key (see [`AlertEvent::Fired::scope`]).
        scope: Option<String>,
        /// The rule's severity.
        severity: Severity,
        /// Total time the instance spent firing (monotonic, exact).
        duration: Duration,
        /// Wall-clock emission time.
        at: SystemTime,
    },
}

impl AlertEvent {
    /// The rule's `id`.
    pub fn rule_id(&self) -> &str {
        match self {
            AlertEvent::Fired { rule_id, .. } | AlertEvent::Resolved { rule_id, .. } => rule_id,
        }
    }

    /// The event's severity.
    pub fn severity(&self) -> Severity {
        match self {
            AlertEvent::Fired { severity, .. } | AlertEvent::Resolved { severity, .. } => *severity,
        }
    }

    /// The scope key (`None` = global instance).
    pub fn scope(&self) -> Option<&str> {
        match self {
            AlertEvent::Fired { scope, .. } | AlertEvent::Resolved { scope, .. } => {
                scope.as_deref()
            }
        }
    }
}

/// View model for one firing alert — the annunciator / pill surface (E19 §6).
///
/// `value` tracks the latest observed value while firing (live readout for
/// the UI); `started_at` is the wall-clock fire time (the UI computes age).
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAlert {
    /// The rule's `id`.
    pub rule_id: String,
    /// Scope key: `None` for global rules (E19 §3.1).
    pub scope: Option<String>,
    /// The rule's severity (`crit` is the only `#c40606`-eligible tone).
    pub severity: Severity,
    /// The monitored metric.
    pub metric: Metric,
    /// Latest observed value while firing (bool → 1.0/0.0).
    pub value: f64,
    /// The rule's threshold as `f64`.
    pub threshold: f64,
    /// Wall-clock time the alert fired (UI computes age).
    pub started_at: SystemTime,
}

/// Flat per-rule view for the settings rule editor (E19 §6/§12 — AL5
/// consumes this; no engine internals leak).
#[derive(Debug, Clone, PartialEq)]
pub struct RuleView {
    /// The rule's `id`.
    pub id: String,
    /// Resolved display label (rule `label` or auto-generated).
    pub label: String,
    /// The monitored metric.
    pub metric: Metric,
    /// The comparison operator.
    pub op: Op,
    /// The threshold.
    pub threshold: Threshold,
    /// Debounce hold in seconds.
    pub for_seconds: f64,
    /// Re-fire suppression window in seconds.
    pub cooldown_seconds: f64,
    /// The rule's severity.
    pub severity: Severity,
    /// Whether transitions deliver desktop notifications.
    pub desktop_notify: bool,
    /// Instantiation scope.
    pub scope: Scope,
    /// The rule's optional `message` template (AL5 rule editor: editing a
    /// rule must round-trip its template, so the view carries it).
    pub message: Option<String>,
    /// Whether the rule is enabled (user-silenceable).
    pub enabled: bool,
    /// Live instance count (1 for global; per-disks/hosts otherwise).
    pub instances: usize,
    /// `true` when any instance is currently firing.
    pub firing: bool,
}

impl RuleView {
    /// The one-line condition grammar shared by the drawer's quick-rules
    /// ledger and the Settings rule editor (AL5): `>= 90°C · 10S · CRIT ·
    /// GLOBAL` / `== FALSE · 30S · CRIT · HOST` — the op's TOML spelling,
    /// the integer-trimmed threshold with its unit, the debounce hold, the
    /// severity and the scope.
    pub fn condition_text(&self) -> String {
        let threshold = self.threshold.text();
        let value = if self.metric.is_bool() {
            threshold.to_uppercase()
        } else {
            format!("{threshold}{}", self.metric.unit())
        };
        let for_s = if self.for_seconds == self.for_seconds.trunc() && self.for_seconds.is_finite()
        {
            format!("{}", self.for_seconds as i64)
        } else {
            format!("{:.1}", self.for_seconds)
        };
        format!(
            "{} {value} · {for_s}S · {} · {}",
            self.op.as_str(),
            self.severity.as_str().to_uppercase(),
            match self.scope {
                Scope::Global => "GLOBAL",
                Scope::Disk => "DISK",
                Scope::Host => "HOST",
            },
        )
    }
}
