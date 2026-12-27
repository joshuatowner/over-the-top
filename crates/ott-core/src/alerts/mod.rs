//! AL1: UI-agnostic alerts & rules engine (E19 — `08_alerts_rules/TECH_SPEC.md`).
//!
//! Over-the-Top v3 alerting: a TOML rule schema merged by `id` over the
//! bundled default ladder (E19 §8's four — CPU temp ≥90 °C crit, disk
//! ≥90 % warn, RAM ≥90 % warn, ping down ≥30 s crit — plus the SA5
//! ALERTS_V2_SPEC §6 additions: the quiet iowait/load/net-util/disk-busy
//! watch tier, the swap/battery/zombie warn tier and the disk-crit +
//! D-state-stall crit escalations), and an `Ok → Pending → Firing →
//! Cooldown` state machine per rule × scope instance.
//!
//! Contract highlights (E19 §2/§5):
//!
//! - **UI-free & notify-free:** the engine consumes a [`MetricSnapshot`]
//!   and emits [`AlertEvent`]s; desktop delivery goes through the
//!   [`AlertNotifier`] sink (AL2 — `notifier`), so tests never touch a
//!   desktop session.
//! - **Dormant-when-unavailable:** a metric with no reading
//!   ([`MetricValue::Unavailable`]) never leaves `Ok` and never fires —
//!   no false alarms on sensorless machines/desktops (Glances `None → ok`).
//! - **Debounce + anti-flap:** `for_seconds` holds (any false sample
//!   resets), `cooldown_seconds` suppresses re-fire after a resolve, and
//!   the boot `warmup_seconds` absorbs startup transients.
//! - **Scoped rules:** `scope = "disk"` / `"host"` instantiate one
//!   instance per scope key observed in the snapshot; a scope that
//!   disappears retires its state (emitting `Resolved` if it was firing).
//! - **Degraded, never fatal:** invalid rules are skipped with warnings
//!   ([`AlertEngine::warnings`]); an unparseable user file keeps the last
//!   good config.
//!
//! The notifier sink + 6/min rate limiting landed with AL2
//! (`notifier`); the UI surfaces (annunciator / alerts bar / rule
//! editor) land in AL4/AL5 — this module is the pure core they build
//! on.

mod config;
mod engine;
mod events;
mod notifier;
mod rule;
mod state;

pub use config::{upsert_user_rule, user_rules_path};
pub use engine::AlertEngine;
pub use events::{ActiveAlert, AlertEvent, RuleView};
#[cfg(feature = "desktop-notify")]
pub use notifier::DesktopNotifier;
pub use notifier::{
    AlertNotifier, MockNotifier, NoopNotifier, NotificationSpec, NotificationTone, NotifyError,
    RateGate, RateLimitedNotifier, RATE_LIMIT_MAX, RATE_LIMIT_WINDOW,
};
pub use rule::{Metric, Op, Rule, Scope, Severity, Threshold};

/// One observed metric reading at one scope (E19 §2.1 input contract).
///
/// [`MetricValue::Unavailable`] (sensor missing / permission denied /
/// probe off) makes its rules **dormant**: they never leave `Ok` and
/// never fire; availability re-checks every tick, so a sensor that
/// appears (hotplug disk, ping probe enabled) activates its rules
/// automatically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MetricValue {
    /// A numeric reading (°C, %, ms — the unit is implicit in the metric).
    F(f64),
    /// A state reading (`ping_up`, …).
    B(bool),
    /// No reading available — the rule stays dormant.
    Unavailable,
}

impl From<f64> for MetricValue {
    fn from(v: f64) -> Self {
        MetricValue::F(v)
    }
}

impl From<bool> for MetricValue {
    fn from(v: bool) -> Self {
        MetricValue::B(v)
    }
}

/// The per-tick metric inputs for [`AlertEngine::tick`] (E19 §2.1).
///
/// Built by the caller from the existing collectors (sysinfo CPU/RAM, disk
/// usage scan, network ping probe, battery sysfs): one row per
/// `(metric, scope)` — `scope = None` for global metrics, the device/target
/// name for `disk`/`host` rules. **The row set defines the live scope set
/// for scoped rules each tick**: keep listing every live disk/target every
/// tick (value [`MetricValue::Unavailable`] = dormant); a scope whose row
/// disappears is retired (E19 §3.1).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MetricSnapshot {
    samples: Vec<(Metric, Option<String>, MetricValue)>,
}

impl MetricSnapshot {
    /// An empty snapshot — every rule is dormant/unfired against it.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set one row — **replaces** any existing row for the same
    /// `(metric, scope)` key (the snapshot is a per-tick map, not a log;
    /// reusing a builder across ticks can never leave a stale reading).
    pub fn push(&mut self, metric: Metric, scope: Option<&str>, value: MetricValue) -> &mut Self {
        match self
            .samples
            .iter_mut()
            .find(|(m, s, _)| *m == metric && s.as_deref() == scope)
        {
            Some(row) => row.2 = value,
            None => self
                .samples
                .push((metric, scope.map(str::to_string), value)),
        }
        self
    }

    /// Append a global-scope row (convenience).
    pub fn set(&mut self, metric: Metric, value: MetricValue) -> &mut Self {
        self.push(metric, None, value)
    }

    /// Append a scoped row (convenience; `scope` = device/target name).
    pub fn set_scoped(&mut self, metric: Metric, scope: &str, value: MetricValue) -> &mut Self {
        self.push(metric, Some(scope), value)
    }

    /// The value for one `(metric, scope)` row, if present (first match —
    /// duplicate rows are a caller bug).
    pub fn get(&self, metric: Metric, scope: Option<&str>) -> Option<&MetricValue> {
        self.samples
            .iter()
            .find(|(m, s, _)| *m == metric && s.as_deref() == scope)
            .map(|(_, _, v)| v)
    }

    /// The scope keys observed for a metric this tick, in row order
    /// (engine-internal contract: scoped rules instantiate per key).
    pub fn scopes_for(&self, metric: Metric) -> impl Iterator<Item = &Option<String>> + '_ {
        self.samples
            .iter()
            .filter(move |(m, _, _)| *m == metric)
            .map(|(_, s, _)| s)
    }
}

#[cfg(test)]
mod config_tests;
#[cfg(test)]
mod engine_surface_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod ladder_tests;
#[cfg(test)]
mod rule_tests;
#[cfg(test)]
mod testutil;
