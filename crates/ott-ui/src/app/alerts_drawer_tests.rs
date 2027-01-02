//! AL5 app-side contract tests: the drawer frame derivations (the E19 §12
//! text grammar — firing/ACK'd/cooldown rows, newest-first history, the
//! rule ledger), the ACK bookkeeping lifecycle and the hit dispatch
//! (ack insert + prune, instant engine toggles, the sink/reload feedback).
//! The widget-side grammar lives in `widgets::alerts_drawer`; the count-chip
//! wiring is pinned end-to-end in `tests/ui_snapshots.rs`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use super::alerts_drawer::DrawerData;
use super::alerts_rows::utc_hms;
use super::*;
use crate::widgets::alerts_drawer::{ActiveKind, DrawerHit, HistoryGlyph};
use ott_core::alerts::{AlertEngine, Metric, MetricSnapshot, MetricValue};

/// Assemble a direct-mode app over the pre-seeded mock with `config`.
fn app_with(config: ott_core::Config) -> OverTheTopApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
        ott_core::MockTelemetryProvider::preseeded(),
    )));
    let probes = probes::ProbeSource::direct(&config);
    OverTheTopApp::assemble(provider, None, config, probes)
}

/// The E19 §12 red-path engine (the AL4 test's): `disk_usage_critical`
/// fired on `sdb2` past the boot warmup with an instant hold.
///
/// W5: uses `disk_usage_critical` (the only disk-usage rule after removing
/// the noisy 90% warn) as the firing fixture.
fn firing_engine() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"disk_usage_critical\"\nfor_seconds = 0.0\n",
    ));
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(99.0));
    engine.tick(&snap, Instant::now() + Duration::from_secs(120));
    engine
}

/// The cooldown engine (the AL4 test's): `network_down` fires on a down
/// probe, resolves on the up probe — the resolved instance sits in its
/// 300s suppression window.
fn cooldown_engine() -> AlertEngine {
    let mut engine =
        AlertEngine::with_user(Some("[[rule]]\nid = \"network_down\"\nfor_seconds = 0.0\n"));
    let t0 = Instant::now() + Duration::from_secs(120);
    let mut down = MetricSnapshot::new();
    down.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(false));
    engine.tick(&down, t0);
    let mut up = MetricSnapshot::new();
    up.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    engine.tick(&up, t0 + Duration::from_secs(1));
    engine
}

/// The firing card grammar: the crit row leads, carries the (rule, scope)
/// ACK key, the live readout detail and the `FOR … · CRIT` meta.
#[test]
fn firing_card_grammar_and_ack_key() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(firing_engine());
    let data = app.build_drawer_data();
    assert_eq!(data.active.len(), 1, "one firing row: {:?}", data.active);
    let row = &data.active[0];
    assert_eq!(row.kind, ActiveKind::FiringCrit);
    assert_eq!(row.title, "DISK_USAGE_CRITICAL");
    assert_eq!(row.detail, "SDB2 · 99%");
    assert!(row.status.starts_with("FIRING "), "got: {}", row.status);
    assert_eq!(row.status_meta, "· FOR 0S · CRIT");
    assert_eq!(
        data.active_keys[0],
        ("disk_usage_critical".to_owned(), Some("sdb2".to_owned()))
    );
    // The history carries the fire (newest first) with the crit glyph.
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].text, "FIRED · DISK_USAGE_CRITICAL");
    assert_eq!(data.history[0].glyph, HistoryGlyph::FiredCrit);
    // The footer readout + the engine meta.
    assert_eq!(data.history_count, 1);
    assert_eq!(data.history_cap, 200);
    // W5: 12 rules after removing disk_usage_high.
    assert!(
        data.engine_meta
            .starts_with("ENGINE OK · 12 RULES · SINK: NONE"),
        "got: {}",
        data.engine_meta
    );
    assert!(data.history_note.contains("CAPPED 200 · TIMES UTC"));
}

/// The ACK lifecycle: dispatching `Ack(0)` records the (rule, scope) key,
/// the rebuilt frame de-escalates the row to `FiringAcked`, and the prune
/// drops the key once the instance resolves (a re-fire shows unacked).
#[test]
fn ack_escalates_down_and_prunes_on_resolve() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(firing_engine());
    let data = app.build_drawer_data();
    app.dispatch_drawer_hit(DrawerHit::Ack(0), &data);
    assert!(app.acked_alerts.contains(&data.active_keys[0]));
    // The rebuilt frame de-escalates (quiet card, no red).
    let acked = app.build_drawer_data();
    assert_eq!(acked.active[0].kind, ActiveKind::FiringAcked);
    // The instance resolves (a fresh engine carries no firing instances):
    // the prune drops the stale key — a re-fire shows unacked again.
    app.seed_alerts_preview(AlertEngine::with_defaults());
    app.prune_acked_alerts();
    assert!(
        app.acked_alerts.is_empty(),
        "the resolved instance's key must prune: {:?}",
        app.acked_alerts
    );
}

/// The cooldown row grammar: the resolved instance inside its suppression
/// window reads the re-fire-suppression story; the history shows both
/// transitions newest-first.
#[test]
fn cooldown_row_and_history_order() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(cooldown_engine());
    let data = app.build_drawer_data();
    let cooldown = data
        .active
        .iter()
        .find(|row| row.kind == ActiveKind::Cooldown)
        .expect("the resolved instance sits in its cooldown window");
    assert_eq!(cooldown.title, "NETWORK_DOWN");
    assert!(
        cooldown.detail.contains("RESOLVED"),
        "got: {}",
        cooldown.detail
    );
    assert!(
        cooldown.status.starts_with("COOLDOWN ") && cooldown.status.ends_with("RE-FIRE SUPPRESSED"),
        "got: {}",
        cooldown.status
    );
    // Newest first: the Resolved transition leads the ring.
    assert_eq!(data.history[0].text, "RESOLVED · NETWORK_DOWN");
    assert_eq!(data.history[0].glyph, HistoryGlyph::Resolved);
    assert_eq!(data.history[1].text, "FIRED · NETWORK_DOWN");
    assert_eq!(data.history[1].glyph, HistoryGlyph::FiredCrit);
}

/// The rule ledger: display upper-case ids over the real (lower-case) rule
/// ids, the shared condition grammar, and the instant toggle dispatch.
#[test]
fn rule_ledger_and_instant_toggle() {
    let mut app = app_with(ott_core::Config::default());
    let data = app.build_drawer_data();
    // W5: the 12-rule ladder after removing disk_usage_high (the drawer's
    // own fit overflow is the widget's `+N MORE` contract).
    assert_eq!(data.rules.len(), 12);
    assert_eq!(data.rule_ids[0], "cpu_temp_high");
    assert_eq!(data.rules[0].id, "CPU_TEMP_HIGH");
    assert_eq!(data.rules[0].condition, ">= 90°C · 10S · CRIT · GLOBAL");
    assert!(data.rules[0].enabled);
    // The toggle flips the engine instantly (the view follows).
    app.dispatch_drawer_hit(DrawerHit::RuleToggle(0), &data);
    let view = app
        .alert_engine
        .rules_view()
        .into_iter()
        .find(|v| v.id == "cpu_temp_high")
        .expect("the rule survives");
    assert!(!view.enabled, "the toggle disabled the rule");
    // Toggling back restores it.
    let data = app.build_drawer_data();
    app.dispatch_drawer_hit(DrawerHit::RuleToggle(0), &data);
    let view = app
        .alert_engine
        .rules_view()
        .into_iter()
        .find(|v| v.id == "cpu_temp_high")
        .expect("the rule survives");
    assert!(view.enabled);
}

/// The sink actions: the default build's `NoopNotifier` reports no sink —
/// the test-alert feedback says so honestly; the reload feedback names the
/// rule count (the user overlay may or may not exist on this host, so the
/// assertion stays at the prefix).
#[test]
fn sink_feedback_is_honest() {
    let mut app = app_with(ott_core::Config::default());
    app.dispatch_drawer_hit(DrawerHit::TestAlert, &DrawerData::default());
    assert_eq!(
        app.drawer_rule_note.as_deref(),
        Some("NO DESKTOP SINK · TEST ALERT NOT DELIVERED")
    );
    app.dispatch_drawer_hit(DrawerHit::ReloadRules, &DrawerData::default());
    assert!(
        app.drawer_rule_note
            .as_deref()
            .is_some_and(|note| note.starts_with("RULES RELOADED · ")),
        "got: {:?}",
        app.drawer_rule_note
    );
}

/// The OpenEditor hand-off: the drawer yields its slot and the Settings
/// shell opens on the rule-editor section.
#[test]
fn open_editor_hands_off_to_the_settings_section() {
    let mut app = app_with(ott_core::Config::default());
    app.alerts_drawer_open = true;
    app.dispatch_drawer_hit(DrawerHit::OpenEditor, &DrawerData::default());
    assert!(!app.alerts_drawer_open);
    assert!(app.overlays.settings_open);
    assert!(app.overlays.settings.rules_mode);
}

/// The UTC stamp grammar: epoch seconds → `HH:MM:SS` (zero-dep, honest).
#[test]
fn utc_stamps_format() {
    assert_eq!(utc_hms(UNIX_EPOCH), "00:00:00");
    let noon = UNIX_EPOCH + Duration::from_secs(12 * 3600 + 41 * 60 + 7);
    assert_eq!(utc_hms(noon), "12:41:07");
    let day = UNIX_EPOCH + Duration::from_secs(25 * 3600);
    assert_eq!(utc_hms(day), "01:00:00", "the day rolls over mod 24");
}

/// The engine meta degrades honestly under load warnings (a skipped rule
/// flips `OK` → `DEGRADED` — the drawer never hides a bad merge).
#[test]
fn engine_meta_degrades_with_warnings() {
    let mut app = app_with(ott_core::Config::default());
    // The unknown metric skips the rule with a warning at load.
    let engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"broken\"\nmetric = \"nope\"\nop = \">=\"\nthreshold = 1.0\n",
    ));
    app.seed_alerts_preview(engine);
    let data = app.build_drawer_data();
    assert!(
        data.engine_meta.starts_with("ENGINE DEGRADED"),
        "got: {}",
        data.engine_meta
    );
}
