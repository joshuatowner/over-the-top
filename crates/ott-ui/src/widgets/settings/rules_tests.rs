//! AL5: the Settings rule-editor contract tests — the `[GENERAL │ ALERT
//! RULES]` section toggle flips the content section, the table's sharp
//! toggle reports instant `SetEnabled`s, the action band reports
//! test/reload/add, and the draft editor steps/cycles/round-trips the rule
//! (APPLY → `Upsert`, DISCARD closes without one). All clicks ride the
//! shared two-pass [`click_at`] grammar (the file-usage chrome pattern).

use eframe::egui::{self, Pos2, Vec2};

use super::rules::TOGGLE_W;
use crate::widgets::{
    detail_shell::{header_band_above, header_slots},
    settings::{render_settings_shell, RuleAction, SettingsState},
    testutil::click_at,
};
use ott_core::alerts::{AlertEngine, Metric, Op, RuleView, Scope, Severity, Threshold};

/// The screen the shell content sits on (the `click_at` surface — the
/// header band above the content rect must fit inside it).
fn screen() -> egui::Rect {
    egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))
}

/// The content rect the app hands the widget — derived from the shared
/// [`crate::widgets::settings::MODAL_PANEL`] through the real shell geometry,
/// so the fixture can never drift from the production panel size.
fn content() -> egui::Rect {
    crate::widgets::detail_shell::shell_geometry(
        crate::widgets::detail_shell::ResolvedMode::InlineModal,
        screen(),
        egui::Vec2::new(
            crate::widgets::settings::MODAL_PANEL.0,
            crate::widgets::settings::MODAL_PANEL.1,
        ),
        false,
    )
    .content
}

/// The rule views under test — the 13-rule SA5 ladder in engine order
/// (`cpu_temp_high` first, the E19 §8 originals keeping their slots).
fn views() -> Vec<RuleView> {
    AlertEngine::with_defaults().rules_view()
}

/// One two-pass click frame over the rules shell at `pos`.
fn click(
    state: &mut SettingsState,
    action: &mut Option<RuleAction>,
    views: &[RuleView],
    pos: Pos2,
) {
    let rect = content();
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    click_at(screen(), pos, |ui| {
        render_settings_shell(ui, rect, state, views, action, &geo_view, &mut geo_action);
    });
}

/// The section toggle's cell centers (the P0.1 `header_slots` grammar —
/// the same derivation the painter uses).
fn toggle_cell(index: usize) -> Pos2 {
    let slots = header_slots(header_band_above(content()), TOGGLE_W);
    let x = slots.actions.max.x - TOGGLE_W + TOGGLE_W * (index as f32 + 0.5) / 2.0;
    Pos2::new(x, slots.cy)
}

/// The table row 0's toggle center (the hit-pass geometry: head 24 + row
/// 0, right edge minus 48).
fn row_toggle_cx() -> (f32, f32) {
    let rect = content();
    (rect.max.x - 36.0, rect.top() + 24.0 + 14.0)
}

/// The section toggle flips the mode: `ALERT RULES` opens the editor
/// section, `GENERAL` returns to the form. Flipping requests no action.
#[test]
fn section_toggle_flips_rules_mode() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    let mut action = None;
    click(&mut state, &mut action, &views, toggle_cell(1));
    assert!(state.rules_mode, "the ALERT RULES half flips the mode");
    assert!(action.is_none(), "flipping the section requests nothing");
    click(&mut state, &mut action, &views, toggle_cell(0));
    assert!(!state.rules_mode, "GENERAL flips back");
}

/// The table's sharp toggle reports `SetEnabled(id, !enabled)` instantly —
/// the app owns the engine call; the widget stays IO-free.
#[test]
fn table_toggle_reports_set_enabled() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.rules_mode = true;
    let mut action = None;
    let (cx, cy) = row_toggle_cx();
    click(&mut state, &mut action, &views, Pos2::new(cx, cy));
    match action {
        Some(RuleAction::SetEnabled(id, enabled)) => {
            assert_eq!(id, "cpu_temp_high");
            assert!(!enabled, "the enabled rule toggles off");
        }
        other => panic!("expected SetEnabled, got {other:?}"),
    }
}

/// The draft editor: the row click opens the draft, the threshold stepper
/// nudges (90 → 95), the severity cycle flips crit → warn, and APPLY
/// reports the round-tripped rule (`Upsert`); the draft then closes.
#[test]
fn draft_editor_steps_cycles_and_round_trips() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.rules_mode = true;
    let mut action = None;
    let rect = content();
    // Row 0 click opens its draft.
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 100.0, rect.top() + 24.0 + 14.0),
    );
    assert!(
        state.rules_editor.draft_open(),
        "the row click opens the draft"
    );
    // The threshold stepper `[+]` (draft band: THRESHOLD group at x 20).
    let draft_top = rect.bottom() - 136.0;
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 20.0 + 186.0 + 9.0, draft_top + 42.0),
    );
    // The severity cycle box (crit → warn for the bundled crit rule).
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 145.0, draft_top + 74.0),
    );
    // APPLY: the round-tripped rule leaves as `Upsert`.
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 65.0, draft_top + 106.0),
    );
    match action {
        Some(RuleAction::Upsert(rule)) => {
            assert_eq!(rule.id, "cpu_temp_high");
            assert_eq!(rule.metric, Metric::CpuTempC);
            assert_eq!(rule.op, Op::Ge);
            assert_eq!(rule.threshold, Threshold::F(95.0), "stepped 90 → 95");
            assert_eq!(rule.severity, Severity::Warn, "crit → warn cycled");
            assert_eq!(rule.scope, Scope::Global);
            assert_eq!(rule.for_seconds, 10.0, "the hold round-trips");
            assert_eq!(rule.cooldown_seconds, 300.0);
            assert!(rule.enabled, "the enabled state round-trips");
            assert!(rule.desktop_notify);
        }
        other => panic!("expected Upsert, got {other:?}"),
    }
    assert!(!state.rules_editor.draft_open(), "APPLY closes the draft");
}

/// DISCARD closes the open draft without reporting an action.
#[test]
fn discard_closes_without_action() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.rules_mode = true;
    let mut action = None;
    let rect = content();
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 100.0, rect.top() + 24.0 + 14.0),
    );
    assert!(state.rules_editor.draft_open());
    let draft_top = rect.bottom() - 136.0;
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 165.0, draft_top + 106.0),
    );
    assert!(!state.rules_editor.draft_open(), "DISCARD closes the draft");
    assert!(action.is_none(), "DISCARD reports nothing");
}

/// The action band: `RELOAD RULES` reports `Reload`, `+ ADD RULE` opens a
/// new-rule draft over the first free `custom_N` id.
#[test]
fn action_band_reports_and_add_opens_draft() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.rules_mode = true;
    let mut action = None;
    let rect = content();
    // The band sits under the head + the table rows: the 13-rule ladder
    // overflows the panel's 12-slot room, so the fit is `room` rows (11
    // rules + the `+N MORE` indicator slot — the renderer's fit, derived
    // here so the fixture never drifts from the paint).
    let room = ((rect.bottom() - 4.0 - rect.top() - 24.0) / 28.0) as usize;
    let rows = views.len().min(room);
    let band_cy = rect.top() + 24.0 + rows as f32 * 28.0 + 8.0 + 11.0;
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 20.0 + 280.0 + 66.0, band_cy),
    );
    assert!(matches!(action, Some(RuleAction::Reload)));
    // `+ ADD RULE` opens the new-rule draft.
    click(
        &mut state,
        &mut action,
        &views,
        Pos2::new(rect.min.x + 20.0 + 66.0, band_cy),
    );
    assert!(state.rules_editor.draft_open(), "ADD RULE opens the draft");
}

/// SA5: every bundled rule — including the nine v2 additions with their
/// new metric variants — opens a draft and round-trips through the editor
/// state (metric/op/scope fixed at open; the threshold stepper, severity
/// cycle and notify toggle return every control to origin; the APPLY-shaped
/// `to_rule` keeps every field). No panic on any metric kind (bool included).
#[test]
fn draft_round_trips_every_bundled_rule() {
    let views = views();
    // W5: 12 rules after removing disk_usage_high.
    assert_eq!(views.len(), 12, "the SA5 ladder");
    for (index, view) in views.iter().enumerate() {
        let mut state = SettingsState::new(None, None);
        state.rules_mode = true;
        state.rules_editor.toggle_row(index, view);
        assert!(state.rules_editor.draft_open(), "{} draft opens", view.id);
        // Step, cycle and toggle — then return every control to origin.
        // (±1 keeps the 97 % crit threshold clear of the stepper's 0–100
        // clamp; the ±5 dispatch grammar is pinned by the stepper test.)
        state.rules_editor.step_threshold(1.0);
        state.rules_editor.step_threshold(-1.0);
        state.rules_editor.cycle_severity();
        state.rules_editor.cycle_severity();
        state.rules_editor.toggle_notify();
        state.rules_editor.toggle_notify();
        let rule = state
            .rules_editor
            .to_rule()
            .expect("APPLY builds a rule from every draft");
        assert_eq!(rule.id, view.id);
        assert_eq!(rule.metric, view.metric, "{} metric", view.id);
        assert_eq!(rule.op, view.op, "{} op", view.id);
        assert_eq!(rule.scope, view.scope, "{} scope", view.id);
        assert_eq!(rule.threshold, view.threshold, "{} threshold", view.id);
        assert_eq!(rule.severity, view.severity, "{} severity", view.id);
        assert_eq!(
            rule.desktop_notify, view.desktop_notify,
            "{} notify",
            view.id
        );
        assert_eq!(rule.enabled, view.enabled, "{} enabled", view.id);
        assert_eq!(rule.for_seconds, view.for_seconds, "{} hold", view.id);
        assert_eq!(
            rule.cooldown_seconds, view.cooldown_seconds,
            "{} cooldown",
            view.id
        );
        assert_eq!(rule.message, view.message, "{} message", view.id);
    }
}

/// The `RuleView` condition grammar (shared by the drawer's quick-rules
/// ledger and this editor): op + integer-trimmed threshold + unit + hold +
/// severity + scope.
#[test]
fn condition_grammar() {
    let views = views();
    assert_eq!(views[0].condition_text(), ">= 90°C · 10S · CRIT · GLOBAL");
    // The bool rule reads `== FALSE`.
    let network = views
        .iter()
        .find(|v| v.id == "network_down")
        .expect("the bundled network rule");
    assert_eq!(network.condition_text(), "== FALSE · 30S · CRIT · HOST");
    // The SA5 ladder reads the same grammar across the new metric kinds:
    // percent metrics carry `%`, the dimensionless counts read bare.
    let iowait = views
        .iter()
        .find(|v| v.id == "cpu_iowait_watch")
        .expect("the bundled iowait rule");
    assert_eq!(iowait.condition_text(), ">= 30% · 60S · WARN · GLOBAL");
    let battery = views
        .iter()
        .find(|v| v.id == "battery_low")
        .expect("the bundled battery rule");
    assert_eq!(battery.condition_text(), "<= 15% · 0S · WARN · GLOBAL");
    let dstate = views
        .iter()
        .find(|v| v.id == "d_state_stall")
        .expect("the bundled D-state rule");
    assert_eq!(dstate.condition_text(), ">= 3 · 30S · CRIT · GLOBAL");
    // A hand-built view reads the same grammar.
    let view = RuleView {
        id: "custom_1".to_owned(),
        label: "custom_1".to_owned(),
        metric: Metric::CpuUsagePct,
        op: Op::Ge,
        threshold: Threshold::F(90.0),
        for_seconds: 30.0,
        cooldown_seconds: 300.0,
        severity: Severity::Warn,
        desktop_notify: true,
        scope: Scope::Global,
        message: None,
        enabled: true,
        instances: 1,
        firing: false,
    };
    assert_eq!(view.condition_text(), ">= 90% · 30S · WARN · GLOBAL");
}
