//! P3 app-side contract tests: the drawer frame derivations (the E19 §12
//! text grammar — firing rows with badges/durations, newest-first history),
//! the ACK bookkeeping lifecycle, the hit dispatch (ack insert + prune, the
//! Settings hand-off) and the shared sink/reload feedback. The widget-side
//! grammar lives in `widgets::alerts_drawer`; the count-chip wiring is
//! pinned end-to-end in `tests/ui_snapshots.rs`.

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
fn firing_engine() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"disk_usage_critical\"\nfor_seconds = 0.0\n",
    ));
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(99.0));
    engine.tick(&snap, Instant::now() + Duration::from_secs(120));
    engine
}

/// The resolved engine (the AL4 test's): `network_down` fires on a down
/// probe, resolves on the up probe — nothing left firing at the end.
fn resolved_engine() -> AlertEngine {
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

/// The firing row grammar: the crit row leads, carries the (rule, scope)
/// ACK key, the live readout detail and the `MM:SS` duration.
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
    assert_eq!(
        row.duration.len(),
        5,
        "the duration is MM:SS, got {:?}",
        row.duration
    );
    assert_eq!(row.duration.as_bytes()[2], b':');
    assert_eq!(
        data.active_keys[0],
        ("disk_usage_critical".to_owned(), Some("sdb2".to_owned()))
    );
    // The history carries the fire (newest first) with the crit glyph.
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].text, "FIRED · DISK_USAGE_CRITICAL");
    assert_eq!(data.history[0].glyph, HistoryGlyph::FiredCrit);
}

/// The ACK lifecycle: dispatching `Ack(0)` records the (rule, scope) key,
/// the rebuilt frame de-escalates the row to `FiringAcked` (the dim badge),
/// and the prune drops the key once the instance resolves (a re-fire shows
/// unacked again).
#[test]
fn ack_escalates_down_and_prunes_on_resolve() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(firing_engine());
    let data = app.build_drawer_data();
    app.dispatch_drawer_hit(DrawerHit::Ack(0), &data);
    assert!(app.acked_alerts.contains(&data.active_keys[0]));
    // The rebuilt frame de-escalates (dim badge, no red).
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

/// The quiet feed: a resolved instance leaves no firing rows (the count
/// chip reads 0) while the cleared log keeps both transitions newest-first.
#[test]
fn resolved_instance_yields_an_empty_feed_with_cleared_history() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(resolved_engine());
    let data = app.build_drawer_data();
    assert_eq!(data.count, 0, "nothing fires anymore");
    assert!(data.active.is_empty(), "the firing feed stays empty");
    // Newest first: the Resolved transition leads the ring.
    assert_eq!(data.history[0].text, "RESOLVED · NETWORK_DOWN");
    assert_eq!(data.history[0].glyph, HistoryGlyph::Resolved);
    assert_eq!(data.history[1].text, "FIRED · NETWORK_DOWN");
    assert_eq!(data.history[1].glyph, HistoryGlyph::FiredCrit);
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
    assert!(app.overlays.settings.rules_mode());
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

/// The shared sink/reload feedback (the Settings rule editor's actions —
/// the drawer's old test/reload buttons died with Var 4B): the default
/// build's `NoopNotifier` reports no sink honestly; the reload names the
/// rule count (the user overlay may or may not exist on this host, so the
/// assertion stays at the prefix).
#[test]
fn sink_feedback_is_honest() {
    let mut app = app_with(ott_core::Config::default());
    assert_eq!(
        app.run_test_alert(),
        "NO DESKTOP SINK · TEST ALERT NOT DELIVERED"
    );
    let reload = app.run_reload_rules();
    assert!(reload.starts_with("RULES RELOADED · "), "got: {reload:?}");
}
