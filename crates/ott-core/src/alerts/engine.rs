//! AL1: the alerts engine facade (E19 §5/§6) — tick orchestration, scope
//! instantiation, history ring, reload/toggle; the pure per-instance
//! `Ok → Pending → Firing → Cooldown` transition rules live in [`state`].
//!
//! Pull-based, single-owner, UI- and notify-agnostic: [`AlertEngine::tick`]
//! takes a [`MetricSnapshot`] + monotonic `Instant` and emits the
//! transitions that happened (plus any deferred retirement events); the UI
//! queries [`active_alerts`](AlertEngine::active_alerts) /
//! [`recent_history`](AlertEngine::recent_history) and a sink task (AL2)
//! drains events into the desktop notifier. No locks, no IO inside
//! evaluation.
//!
//! - **Scoped rules** (E19 §3.1): `scope = "disk"` / `"host"` instantiate
//!   one instance per scope key observed in the snapshot; a scope whose
//!   row disappears retires its state (emitting `Resolved` if it was
//!   firing). `global` = exactly one instance.
//! - **Reload** (E19 §3.2): instances whose `(id, scope)` survive keep
//!   their `Firing`/`Cooldown` state and timers; removed/disabled/
//!   scope-mismatched rules retire firing instances with `Resolved`
//!   (deferred to the next tick — the event channel stays tick-driven).
//! - **Degraded, never fatal**: bad rules never reach the engine (the
//!   loader skips them with warnings — [`warnings`](AlertEngine::warnings)).

use std::collections::BTreeMap;
use std::time::Instant;

use crate::telemetry::RingBuffer;

use super::config::{self, LoadedRules};
use super::events::{ActiveAlert, AlertEvent, RuleView};
use super::rule::{Rule, Scope};
use super::state::{self, InstanceState, StepCtx};
use super::{MetricSnapshot, MetricValue};

/// A rule plus its live instances (scope key → state; global rules use the
/// `None` key, scoped rules the device/target name).
#[derive(Debug)]
struct RuleRuntime {
    rule: Rule,
    instances: BTreeMap<Option<String>, InstanceState>,
}

impl RuleRuntime {
    fn new(rule: Rule) -> Self {
        Self {
            rule,
            instances: BTreeMap::new(),
        }
    }
}

/// The alerts engine (E19 §6 facade). Owned by one task — no locks.
#[derive(Debug)]
pub struct AlertEngine {
    bundled: String,
    rules: Vec<RuleRuntime>,
    warmup_seconds: f64,
    history: RingBuffer<AlertEvent>,
    warnings: Vec<String>,
    deferred: Vec<AlertEvent>,
    started: Instant,
}

impl AlertEngine {
    /// Merge + validate the bundled defaults with an optional user
    /// overlay (E19 §6). Degraded, never fatal: bad rules are skipped with
    /// warnings ([`warnings`](Self::warnings)).
    pub fn load(bundled: &str, user: Option<&str>) -> Self {
        let loaded = config::load_rules(bundled, user);
        Self::from_loaded(bundled.to_string(), loaded)
    }

    /// Engine over the bundled defaults only (E19 §8 + the SA5 v2 ladder).
    pub fn with_defaults() -> Self {
        Self::load(config::DEFAULT_RULES_TOML, None)
    }

    /// Engine over the bundled defaults merged with an optional user
    /// `alerts.toml` overlay (E19 §3 — the AL4 startup constructor: the
    /// app reads `alerts::user_rules_path()` and hands the raw TOML here;
    /// an unparseable overlay keeps the defaults).
    pub fn with_user(user: Option<&str>) -> Self {
        Self::load(config::DEFAULT_RULES_TOML, user)
    }

    /// The rule with this `id`, if loaded (AL4 sink glue:
    /// `NotificationSpec::from_fired` renders the message template off the
    /// rule's own `label`/`message` fields — the events carry only the id).
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules
            .iter()
            .find(|runtime| runtime.rule.id == id)
            .map(|runtime| &runtime.rule)
    }

    fn from_loaded(bundled: String, loaded: LoadedRules) -> Self {
        Self {
            bundled,
            rules: loaded.rules.into_iter().map(RuleRuntime::new).collect(),
            warmup_seconds: loaded.settings.warmup_seconds.max(0.0),
            history: RingBuffer::with_capacity(loaded.settings.history_size),
            warnings: loaded.warnings,
            deferred: Vec::new(),
            started: Instant::now(),
        }
    }

    /// One engine tick: evaluate every enabled rule's instances against the
    /// snapshot and return the transitions (deferred retirement events
    /// first). `now` is monotonic; out-of-order ticks saturate durations
    /// instead of panicking.
    pub fn tick(&mut self, snap: &MetricSnapshot, now: Instant) -> Vec<AlertEvent> {
        let mut events = std::mem::take(&mut self.deferred);
        let warmup = self.warmup_active(now);
        for runtime in &mut self.rules {
            if !runtime.rule.enabled {
                continue;
            }
            match runtime.rule.scope {
                Scope::Global => Self::tick_global(runtime, snap, now, warmup, &mut events),
                Scope::Disk | Scope::Host => {
                    Self::tick_scoped(runtime, snap, now, warmup, &mut events)
                }
            }
        }
        for event in &events {
            self.history.push(event.clone());
        }
        events
    }

    /// The currently firing instances (annunciator / pill surface, E19 §6).
    pub fn active_alerts(&self) -> Vec<ActiveAlert> {
        self.rules
            .iter()
            .filter(|runtime| runtime.rule.enabled)
            .flat_map(|runtime| {
                runtime.instances.iter().filter_map(move |(key, instance)| {
                    let InstanceState::Firing {
                        started_at, value, ..
                    } = instance
                    else {
                        return None;
                    };
                    Some(ActiveAlert {
                        rule_id: runtime.rule.id.clone(),
                        scope: key.clone(),
                        severity: runtime.rule.severity,
                        metric: runtime.rule.metric,
                        value: *value,
                        threshold: runtime.rule.threshold.as_f64(),
                        started_at: *started_at,
                    })
                })
            })
            .collect()
    }

    /// The capped recent-event ring, chronological (oldest → newest).
    pub fn recent_history(&self) -> Vec<AlertEvent> {
        self.history.iter().cloned().collect()
    }

    /// Flat per-rule views for the settings rule editor (E19 §6/§12).
    pub fn rules_view(&self) -> Vec<RuleView> {
        self.rules
            .iter()
            .map(|runtime| RuleView {
                id: runtime.rule.id.clone(),
                label: runtime.rule.label_or_auto(),
                metric: runtime.rule.metric,
                op: runtime.rule.op,
                threshold: runtime.rule.threshold,
                for_seconds: runtime.rule.for_seconds,
                cooldown_seconds: runtime.rule.cooldown_seconds,
                severity: runtime.rule.severity,
                desktop_notify: runtime.rule.desktop_notify,
                scope: runtime.rule.scope,
                message: runtime.rule.message.clone(),
                enabled: runtime.rule.enabled,
                instances: runtime.instances.len(),
                firing: runtime
                    .instances
                    .values()
                    .any(|instance| matches!(instance, InstanceState::Firing { .. })),
            })
            .collect()
    }

    /// Toggle a rule at runtime (E19 §6). Disabling retires its instances;
    /// firing ones emit `Resolved` on the next tick so UI surfaces and
    /// notifications clear.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        let Some(runtime) = self.rules.iter_mut().find(|rt| rt.rule.id == id) else {
            return;
        };
        runtime.rule.enabled = enabled;
        if !enabled {
            Self::retire_not(runtime, |_| false, Instant::now(), &mut self.deferred);
        }
    }

    /// Hot reload (E19 §3.2): re-merge bundled defaults + the user overlay.
    /// Instances whose `(id, scope)` survive keep their state and timers;
    /// removed/disabled/scope-mismatched rules retire firing instances with
    /// `Resolved` (deferred to the next tick). An unparseable user file
    /// keeps the previously loaded good config (warning logged).
    pub fn reload(&mut self, user: Option<&str>) {
        let loaded = config::load_rules(&self.bundled, user);
        let now = Instant::now();
        let mut rules: Vec<RuleRuntime> = loaded.rules.into_iter().map(RuleRuntime::new).collect();
        let old = std::mem::take(&mut self.rules);
        let mut retired = std::mem::take(&mut self.deferred);
        for runtime in old {
            Self::rehome_runtime(&mut rules, &mut retired, runtime, now);
        }
        self.deferred = retired;
        self.rules = rules;
        self.warmup_seconds = loaded.settings.warmup_seconds.max(0.0);
        self.warnings = loaded.warnings;
        self.rebuild_history(loaded.settings.history_size);
    }

    /// Non-fatal load/reload warnings (skipped rules, parse errors).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The recent-history ring's capacity (AL5: the drawer's honest
    /// `CAPPED <n>` footnote and the footer's `HISTORY n / cap` readout —
    /// the UI never guesses the cap).
    pub fn history_cap(&self) -> usize {
        self.history.capacity()
    }

    /// `true` while the boot-transient warmup window is active (E19 §5.5).
    /// A tick stamped before engine start counts as warm (defensive).
    fn warmup_active(&self, now: Instant) -> bool {
        match now.checked_duration_since(self.started) {
            Some(elapsed) => elapsed.as_secs_f64() < self.warmup_seconds,
            None => true,
        }
    }

    fn tick_global(
        runtime: &mut RuleRuntime,
        snap: &MetricSnapshot,
        now: Instant,
        warmup: bool,
        events: &mut Vec<AlertEvent>,
    ) {
        let value = snap
            .get(runtime.rule.metric, None)
            .copied()
            .unwrap_or(MetricValue::Unavailable);
        let mut ctx = StepCtx {
            rule: &runtime.rule,
            now,
            warmup,
            events,
        };
        let instance = runtime.instances.entry(None).or_default();
        state::advance(instance, &mut ctx, None, value);
    }

    fn tick_scoped(
        runtime: &mut RuleRuntime,
        snap: &MetricSnapshot,
        now: Instant,
        warmup: bool,
        events: &mut Vec<AlertEvent>,
    ) {
        // The snapshot's rows for this metric define the live scope set: a
        // scope with no row is gone (E19 §3.1 retire) — callers keep
        // listing live scopes every tick (value `Unavailable` = dormant).
        let observed: Vec<Option<String>> = snap
            .scopes_for(runtime.rule.metric)
            .filter(|key| key.is_some())
            .cloned()
            .collect();
        Self::retire_not(runtime, |key| observed.contains(key), now, events);
        let mut ctx = StepCtx {
            rule: &runtime.rule,
            now,
            warmup,
            events,
        };
        for key in &observed {
            let value = snap
                .get(runtime.rule.metric, key.as_deref())
                .copied()
                .unwrap_or(MetricValue::Unavailable);
            let instance = runtime.instances.entry(key.clone()).or_default();
            state::advance(instance, &mut ctx, key.as_deref(), value);
        }
    }

    /// Retire every instance whose scope key fails `keep`; firing ones emit
    /// `Resolved` first (E19 §3.1 vanish / disable / removal).
    fn retire_not(
        runtime: &mut RuleRuntime,
        keep: impl Fn(&Option<String>) -> bool,
        now: Instant,
        events: &mut Vec<AlertEvent>,
    ) {
        runtime.instances.retain(|key, instance| {
            if keep(key) {
                return true;
            }
            if let InstanceState::Firing { since, .. } = instance {
                events.push(state::resolved_event(
                    &runtime.rule,
                    key.as_deref(),
                    now.saturating_duration_since(*since),
                ));
            }
            false
        });
    }

    /// Reload rehome: transplant instances whose `(id, scope)` survives
    /// (E19 §3.2), retire the rest (firing ones emit `Resolved`).
    fn rehome_runtime(
        rules: &mut [RuleRuntime],
        retired: &mut Vec<AlertEvent>,
        runtime: RuleRuntime,
        now: Instant,
    ) {
        for (key, instance) in runtime.instances {
            let survivor = rules
                .iter_mut()
                .find(|rt| rt.rule.id == runtime.rule.id && rt.rule.enabled);
            let survives = survivor
                .as_ref()
                .is_some_and(|rt| state::scope_survives(&rt.rule, &key));
            match (survives, survivor) {
                (true, Some(rt)) => {
                    rt.instances.insert(key, instance);
                }
                (_, _) => {
                    if let InstanceState::Firing { since, .. } = instance {
                        retired.push(state::resolved_event(
                            &runtime.rule,
                            key.as_deref(),
                            now.saturating_duration_since(since),
                        ));
                    }
                }
            }
        }
    }

    /// Rebuild the history ring at a new capacity, keeping the most recent
    /// events (reload may change `history_size`).
    fn rebuild_history(&mut self, capacity: usize) {
        if self.history.capacity() == capacity {
            return;
        }
        let items: Vec<AlertEvent> = self.history.iter().cloned().collect();
        let skip = items.len().saturating_sub(capacity);
        let mut ring = RingBuffer::with_capacity(capacity);
        for item in items.into_iter().skip(skip) {
            ring.push(item);
        }
        self.history = ring;
    }
}
