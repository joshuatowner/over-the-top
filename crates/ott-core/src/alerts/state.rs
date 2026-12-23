//! AL1: the pure `Ok → Pending → Firing → Cooldown` state machine (E19 §5)
//! — one instance's transition rules, split from the [`AlertEngine`]
//! facade (`engine.rs`) for the line budget.
//!
//! ```text
//!             cond true                    held for_seconds            cond false
//!    ┌──┐  sample true   ┌─────────┐   (monotonic, uninterrupted)  ┌─────────┐
//!    │OK│ ─────────────► │ PENDING │ ────────────────────────────► │ FIRING  │
//!    └──┘                └─────────┘                                └────┬────┘
//!     ▲  ▲                     │ any false sample                        │
//!     │  │ timer expired       ▼                                         │ cond false
//!     │  │  cooldown_seconds  ┌────┐  → back to OK (no event)            ▼
//!     │  └─────────────────── │COOL│ ◄────────────────────────  emit Resolved
//!     └───────────────────────┤DOWN└──────────────────────────────────────
//! ```
//!
//! - **Warmup**: during the first `warmup_seconds` after engine start,
//!   `Pending` may accumulate but **cannot transition to Firing**; a
//!   still-true condition fires immediately after warmup (E19 §5.5).
//! - **Dormant** ([`MetricValue::Unavailable`]): parked in `Ok`, never
//!   fires; while *firing*, an unavailable metric resolves (the condition
//!   can no longer be confirmed true) and cools down (E19 §5.6).
//! - **Anti-flap**: a condition that re-trues during cooldown is
//!   suppressed (no state change, no event); `for_seconds` requires the
//!   condition to stay true *continuously* — any false sample resets
//!   (E19 §5.2/§5.4). No sliding-window averaging in v1.
//! - **No re-notify**: a firing instance stays firing on true samples —
//!   exactly one `Fired` per transition (E19 §5.3/§7).

use std::time::{Duration, Instant, SystemTime};

use super::events::AlertEvent;
use super::rule::{Rule, Scope, Threshold};
use super::MetricValue;

/// One (rule, scope) instance's state machine position (E19 §5).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum InstanceState {
    /// Condition false (or no true sample seen yet).
    #[default]
    Ok,
    /// Condition true, holding the `for_seconds` debounce.
    Pending { since: Instant },
    /// Condition held — the alert is live; `value` tracks the latest
    /// reading for the live annunciator readout.
    Firing {
        since: Instant,
        started_at: SystemTime,
        value: f64,
    },
    /// Resolved; time-based only until `until` (re-true suppressed).
    Cooldown { until: Instant },
}

/// Per-tick evaluation context (keeps the transition helpers small).
pub(super) struct StepCtx<'a> {
    pub rule: &'a Rule,
    pub now: Instant,
    pub warmup: bool,
    pub events: &'a mut Vec<AlertEvent>,
}

/// One evaluated sample: the scope key, the condition truth, and the
/// numeric payload (bool → 1.0/0.0) for events/view models.
struct Sample<'a> {
    scope: Option<&'a str>,
    condition: bool,
    value: f64,
}

/// Advance one instance's state machine (E19 §5 transition rules): the
/// condition truth is computed from the sample, the next state derived,
/// and any `Fired`/`Resolved` event pushed into `ctx.events`.
pub(super) fn advance(
    state: &mut InstanceState,
    ctx: &mut StepCtx,
    scope: Option<&str>,
    value: MetricValue,
) {
    let condition = condition_holds(ctx.rule, value);
    let sample = Sample {
        scope,
        condition,
        value: numeric_value(value),
    };
    let next = next_state(state, ctx, &sample);
    *state = next;
}

/// Pure state transition: current state + sample → next state.
fn next_state(state: &InstanceState, ctx: &mut StepCtx, sample: &Sample) -> InstanceState {
    match state {
        InstanceState::Ok => next_ok(ctx, sample),
        InstanceState::Pending { since } => next_pending(*since, ctx, sample),
        InstanceState::Firing {
            since, started_at, ..
        } => next_firing(*since, *started_at, ctx, sample),
        InstanceState::Cooldown { until } => {
            if ctx.now >= *until {
                InstanceState::Ok
            } else {
                InstanceState::Cooldown { until: *until }
            }
        }
    }
}

fn next_ok(ctx: &mut StepCtx, sample: &Sample) -> InstanceState {
    if !sample.condition {
        return InstanceState::Ok;
    }
    if ctx.rule.for_seconds <= 0.0 && !ctx.warmup {
        fire(ctx, sample)
    } else {
        InstanceState::Pending { since: ctx.now }
    }
}

fn next_pending(since: Instant, ctx: &mut StepCtx, sample: &Sample) -> InstanceState {
    let held = ctx.now.saturating_duration_since(since).as_secs_f64();
    if !sample.condition {
        // Any false sample resets the timer — no event (E19 §5.2).
        InstanceState::Ok
    } else if held >= ctx.rule.for_seconds && !ctx.warmup {
        fire(ctx, sample)
    } else {
        InstanceState::Pending { since }
    }
}

fn next_firing(
    since: Instant,
    started_at: SystemTime,
    ctx: &mut StepCtx,
    sample: &Sample,
) -> InstanceState {
    if sample.condition {
        // Stay firing; no repeat/re-notify while firing (E19 §5.3).
        InstanceState::Firing {
            since,
            started_at,
            value: sample.value,
        }
    } else {
        resolve(ctx, sample, since)
    }
}

/// Firing → Cooldown: emit `Resolved` with the total duration and arm the
/// anti-flap window (E19 §5.3/§5.4).
fn resolve(ctx: &mut StepCtx, sample: &Sample, since: Instant) -> InstanceState {
    ctx.events.push(resolved_event(
        ctx.rule,
        sample.scope,
        ctx.now.saturating_duration_since(since),
    ));
    let cool = Duration::from_secs_f64(ctx.rule.cooldown_seconds.max(0.0));
    InstanceState::Cooldown {
        until: ctx.now + cool,
    }
}

/// Ok/Pending → Firing: emit `Fired` exactly once per transition.
fn fire(ctx: &mut StepCtx, sample: &Sample) -> InstanceState {
    ctx.events.push(AlertEvent::Fired {
        rule_id: ctx.rule.id.clone(),
        scope: sample.scope.map(str::to_string),
        severity: ctx.rule.severity,
        metric: ctx.rule.metric,
        value: sample.value,
        threshold: ctx.rule.threshold.as_f64(),
        for_seconds: ctx.rule.for_seconds,
        at: SystemTime::now(),
    });
    InstanceState::Firing {
        since: ctx.now,
        started_at: SystemTime::now(),
        value: sample.value,
    }
}

/// Build a `Resolved` event for a retiring instance (E19 §6).
pub(super) fn resolved_event(rule: &Rule, scope: Option<&str>, duration: Duration) -> AlertEvent {
    AlertEvent::Resolved {
        rule_id: rule.id.clone(),
        scope: scope.map(str::to_string),
        severity: rule.severity,
        duration,
        at: SystemTime::now(),
    }
}

/// Whether a retired instance's scope key still matches its (new) rule's
/// scope kind (E19 §3.2 `(id, scope)` survival on reload).
pub(super) fn scope_survives(rule: &Rule, key: &Option<String>) -> bool {
    matches!(
        (rule.scope, key),
        (Scope::Global, None) | (Scope::Disk | Scope::Host, Some(_))
    )
}

/// The condition truth for one sample. `Unavailable` (dormant, E19 §5.6)
/// and kind mismatches are never true — a garbage reading can never fire.
fn condition_holds(rule: &Rule, value: MetricValue) -> bool {
    match value {
        MetricValue::Unavailable => false,
        MetricValue::F(v) => match rule.threshold {
            Threshold::F(t) => rule.op.eval_f64(v, t),
            Threshold::B(_) => false,
        },
        MetricValue::B(v) => match rule.threshold {
            Threshold::B(t) => rule.op.eval_bool(v, t),
            Threshold::F(_) => false,
        },
    }
}

/// The event/payload numeric for a value (bool → 1.0/0.0, E19 §6).
fn numeric_value(value: MetricValue) -> f64 {
    match value {
        MetricValue::F(v) => v,
        MetricValue::B(b) => f64::from(b),
        MetricValue::Unavailable => f64::NAN,
    }
}
