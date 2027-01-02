//! AL1 engine tests II: the surfaces — scoped instantiation/retirement,
//! reload survival (E19 §3.2), runtime toggles, the history ring, active
//! alert payloads, and the settings rule views.

use std::time::UNIX_EPOCH;

use super::testutil::{
    at, base, engine_with, summarize, BUNDLED_IDS, DISK_RULE, INSTANT_RULE, PING_DOWN_RULE,
};
use super::{AlertEngine, AlertEvent, Metric, MetricSnapshot, MetricValue, Severity};

#[test]
fn disk_scope_instantiates_per_disk_and_retires_vanished_ones() {
    let mut engine = engine_with(DISK_RULE);
    let t0 = base();

    // Two disks observed → one instance each, firing independently.
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(91.0));
    snap.set_scoped(Metric::DiskUsedPct, "sdb", MetricValue::F(95.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:disk_full:sda", "fired:disk_full:sdb"]
    );

    // sdb disappears from the snapshot → its instance retires with
    // Resolved; sda keeps firing (live value updates, no event).
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(92.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 10))),
        ["resolved:disk_full:sdb"]
    );
    let alerts = engine.active_alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].scope.as_deref(), Some("sda"));
    assert_eq!(
        alerts[0].value, 92.0,
        "live readout tracks the latest value"
    );

    // A new disk appears lazily → a fresh instance fires.
    snap.set_scoped(Metric::DiskUsedPct, "nvme0n1", MetricValue::F(99.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 20))),
        ["fired:disk_full:nvme0n1"]
    );
    assert_eq!(engine.active_alerts().len(), 2);
}

#[test]
fn scoped_rules_ignore_mismatched_scope_rows() {
    // A disk rule with only a global row never instantiates (strict scope).
    let mut engine = engine_with(DISK_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::DiskUsedPct, MetricValue::F(95.0));
    assert!(engine.tick(&snap, at(t0, 0)).is_empty());
    assert!(engine.active_alerts().is_empty());

    // A global rule with only scoped rows stays dormant.
    let mut engine = engine_with(INSTANT_RULE);
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::CpuTempC, "core0", MetricValue::F(95.0));
    assert!(engine.tick(&snap, at(t0, 0)).is_empty());
    assert!(engine.active_alerts().is_empty());
}

#[test]
fn reload_preserves_firing_state_and_timers() {
    let mut engine = engine_with(DISK_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(91.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:disk_full:sda"]
    );

    // Innocuous overlay (same id/scope) → the firing instance survives.
    engine.reload(Some("[[rule]]\nid = \"disk_full\"\nthreshold = 80.0\n"));
    let alerts = engine.active_alerts();
    assert_eq!(alerts.len(), 1, "firing state survived the reload");
    assert_eq!(alerts[0].scope.as_deref(), Some("sda"));

    // Still-true tick: no re-fire (no repeat while firing, E19 §5.3).
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(93.0));
    assert!(engine.tick(&snap, at(t0, 10)).is_empty());
}

#[test]
fn reload_scope_change_retires_with_resolved() {
    let mut engine = engine_with(DISK_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(91.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:disk_full:sda"]
    );

    // The user flips the rule to global scope → the (disk_full, "sda")
    // instance no longer survives and retires with Resolved (deferred to
    // the next tick — the event channel stays tick-driven).
    engine.reload(Some("[[rule]]\nid = \"disk_full\"\nscope = \"global\"\n"));
    assert!(
        engine.active_alerts().is_empty(),
        "surface clears on reload"
    );
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 10))),
        ["resolved:disk_full:sda"]
    );
}

#[test]
fn set_enabled_disable_retires_and_reenable_starts_fresh() {
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();
    let snap = temp_hot();
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:hot:global"]
    );

    // Disabling clears the annunciator surface immediately …
    engine.set_enabled("hot", false);
    assert!(engine.active_alerts().is_empty());
    // … and the Resolved retirement surfaces on the next tick.
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 5))),
        ["resolved:hot:global"]
    );
    assert!(
        engine.tick(&snap, at(t0, 6)).is_empty(),
        "disabled: never evaluated"
    );

    // Re-enabling starts a fresh instance (no cooldown carryover).
    engine.set_enabled("hot", true);
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 7))),
        ["fired:hot:global"],
        "for_seconds = 0 refires at once"
    );
}

#[test]
fn unknown_rule_toggle_is_a_noop() {
    let mut engine = engine_with(INSTANT_RULE);
    engine.set_enabled("no_such_rule", false);
    engine.set_enabled("no_such_rule", true);
    assert_eq!(engine.rules_view().len(), 1);
}

#[test]
fn history_ring_caps_at_the_engine_setting() {
    let rule = INSTANT_RULE.replace("cooldown_seconds = 300.0", "cooldown_seconds = 5.0");
    let bundled = format!("[engine]\nwarmup_seconds = 0.0\nhistory_size = 2\n\n{rule}");
    let mut engine = AlertEngine::load(&bundled, None);
    let t0 = base();
    let hot = temp_hot();
    let cold = temp_cold();

    engine.tick(&hot, at(t0, 0)); // Fired
    engine.tick(&cold, at(t0, 10)); // Resolved (cooldown until t15)
    assert_eq!(engine.recent_history().len(), 2);
    engine.tick(&hot, at(t0, 16)); // cooldown expiry → Ok
    engine.tick(&hot, at(t0, 17)); // Fired again → ring evicts the oldest

    let history = engine.recent_history();
    assert_eq!(history.len(), 2, "history_size caps the ring");
    assert!(matches!(history[0], AlertEvent::Resolved { .. }));
    assert!(matches!(history[1], AlertEvent::Fired { .. }));
}

#[test]
fn active_alert_payload_pins_rule_scope_and_live_value() {
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();
    let snap = temp_hot_cold(91.0);
    engine.tick(&snap, at(t0, 0));

    let alerts = engine.active_alerts();
    assert_eq!(alerts.len(), 1);
    let alert = &alerts[0];
    assert_eq!(alert.rule_id, "hot");
    assert_eq!(alert.scope, None);
    assert_eq!(alert.severity, Severity::Crit);
    assert_eq!(alert.metric, Metric::CpuTempC);
    assert_eq!(alert.value, 91.0);
    assert_eq!(alert.threshold, 90.0);
    assert!(
        alert
            .started_at
            .duration_since(UNIX_EPOCH)
            .expect("wall clock ahead of epoch")
            .as_secs()
            > 1_700_000_000,
        "started_at is a real wall-clock stamp"
    );

    // The value tracks the latest reading while firing (live readout).
    let snap = temp_hot_cold(93.0);
    assert!(engine.tick(&snap, at(t0, 5)).is_empty());
    assert_eq!(engine.active_alerts()[0].value, 93.0);
}

#[test]
fn bool_metric_ping_down_fires_with_zeroed_payload() {
    let mut engine = engine_with(PING_DOWN_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    assert!(engine.tick(&snap, at(t0, 0)).is_empty());

    // Down → holds 30 s (absorbs Wi-Fi roaming handoffs), then fires.
    snap.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(false));
    assert!(engine.tick(&snap, at(t0, 5)).is_empty());
    assert!(engine.tick(&snap, at(t0, 34)).is_empty(), "held 29 < 30");
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 35))),
        ["fired:net_down:8.8.8.8"]
    );

    let alert = &engine.active_alerts()[0];
    assert_eq!(alert.scope.as_deref(), Some("8.8.8.8"));
    assert_eq!(alert.severity, Severity::Crit);
    assert_eq!(alert.value, 0.0, "false maps to 0.0 in the f64 payload");
    assert_eq!(alert.threshold, 0.0);
    // Back up again → resolves.
    snap.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 40))),
        ["resolved:net_down:8.8.8.8"]
    );
}

#[test]
fn rules_view_pins_defaults_and_live_state() {
    let mut engine = AlertEngine::with_defaults();
    let views = engine.rules_view();
    let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, BUNDLED_IDS);
    let labels: Vec<&str> = views.iter().map(|v| v.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "CPU temperature critical",
            "RAM usage warning",
            "Ping connectivity critical",
            "CPU iowait warning",
            "Load per core warning",
            "Network utilization warning",
            "Disk busy warning",
            "Swap usage warning",
            "Battery charge warning",
            "Zombie processes warning",
            "Disk usage critical",
            "D-state processes critical",
        ]
    );
    // Everything is enabled, unfired and uninstanced pre-tick (the quiet
    // tier's notify policy is pinned field-for-field in `ladder_tests`).
    assert!(views
        .iter()
        .all(|v| v.enabled && !v.firing && v.instances == 0));

    // W5: fire the disk critical rule (98% threshold, 30 s hold, warmup 5 s)
    // → the view goes live.
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(99.0));
    engine.tick(&snap, at(t0, 5));
    engine.tick(&snap, at(t0, 35));
    let views = engine.rules_view();
    // disk_usage_critical is now at index 10 (after removing disk_usage_high)
    assert!(views[10].instances == 1 && views[10].firing);
    // The global rules materialize exactly one (dormant) instance on the
    // first tick — E19 §3.1 "global = exactly one instance"; `disk_busy_watch`
    // (no `disk_busy_pct` row) and the host rule stay at zero, while the
    // disk_usage_critical rule takes the sda instance.
    let expected_instances = [1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1];
    for (view, expected) in views.iter().zip(expected_instances) {
        assert_eq!(view.instances, expected, "{}", view.id);
    }
    // The firing disk's payload matches the W5 default (98% ≥, crit).
    let alert = &engine.active_alerts()[0];
    assert_eq!(alert.rule_id, "disk_usage_critical");
    assert_eq!(alert.severity, Severity::Crit);
    assert_eq!(alert.threshold, 98.0);
}

/// AL4: `with_user` merges the user overlay over the bundled defaults
/// (E19 §3 field-level overlay by `id`), and `rule()` hands the sink glue
/// the loaded rule for `NotificationSpec::from_fired`.
///
/// W5: uses `disk_usage_critical` (the only disk-usage rule after removing
/// the noisy 90% warn) as the overlay fixture.
#[test]
fn with_user_overlays_defaults_and_rule_accessor_resolves() {
    let user = "[[rule]]\nid = \"disk_usage_critical\"\nfor_seconds = 0.0\n";
    let engine = AlertEngine::with_user(Some(user));

    // The bundled ids survive the merge; the disk rule carries the
    // overlay's instant hold (the §12 red-path variant).
    let views = engine.rules_view();
    let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, BUNDLED_IDS);
    let disk = engine.rule("disk_usage_critical").expect("bundled id");
    assert_eq!(disk.severity, Severity::Crit);
    assert_eq!(disk.for_seconds, 0.0);
    // Untouched defaults keep their bundled fields.
    let cpu = engine.rule("cpu_temp_high").expect("bundled id");
    assert_eq!(cpu.severity, Severity::Crit);
    assert_eq!(cpu.for_seconds, 10.0);
    assert!(engine.rule("no_such_rule").is_none());

    // The overlaid disk rule fires instantly past warmup (red path).
    let mut engine = engine;
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sda", MetricValue::F(99.0));
    let events = engine.tick(&snap, at(t0, 5));
    assert_eq!(summarize(&events), ["fired:disk_usage_critical:sda"]);
    let alert = &engine.active_alerts()[0];
    assert_eq!(alert.severity, Severity::Crit);
    // The sink glue renders the spec off the resolved rule.
    let rule = engine.rule(alert.rule_id.as_str()).expect("fired rule");
    let spec = crate::alerts::NotificationSpec::from_fired(&events[0], rule);
    assert_eq!(spec.severity, Severity::Crit);
    assert!(!spec.body.is_empty());
}

/// AL4: `with_user(None)` is exactly the bundled-defaults engine.
#[test]
fn with_user_none_matches_bundled_defaults() {
    let a = AlertEngine::with_user(None);
    let b = AlertEngine::with_defaults();
    let view_a = a.rules_view();
    let view_b = b.rules_view();
    let ids_a: Vec<&str> = view_a.iter().map(|v| v.id.as_str()).collect();
    let ids_b: Vec<&str> = view_b.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids_a, ids_b);
    assert!(a.warnings().is_empty());
}

fn temp_hot() -> MetricSnapshot {
    temp_hot_cold(95.0)
}

fn temp_cold() -> MetricSnapshot {
    temp_hot_cold(50.0)
}

fn temp_hot_cold(value: f64) -> MetricSnapshot {
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::CpuTempC, MetricValue::F(value));
    snap
}
