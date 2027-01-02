//! AL5/S3: the Settings rule-editor contract tests — the rail switches to
//! the editor view, the aligned columns share one geometry seam (heads on
//! the cells' exact x anchors), CRIT rows carry the reserved `#c40606` dot
//! (WARN stays monochrome), the sharp 32×16 toggle reports instant
//! `SetEnabled`s, the action band reports test/reload/add, and the inline
//! draft band commits typed buffers, picks the metric through the clamped
//! dropdown, picks severity through the segmented toggle and round-trips
//! the rule. Clicks ride the two-pass [`click_at`] grammar; geometry rides
//! the pure [`EditorGeo`](super::rules::render::EditorGeo) seam.

use eframe::egui::{self, Pos2, Vec2};

use super::rules::render::{action_band_rects, EditorGeo};
use super::rules::table::{
    crit_dot_rect, row_rect, row_toggle_rect, TableColumns, ROW_H, TOG_H, TOG_W,
};
use super::rules::METRICS;
use crate::widgets::{
    settings::{layout, render_settings_shell, rules_rect, RuleAction, SettingsState},
    testutil::click_at,
};
use ott_core::alerts::{AlertEngine, Metric, Op, RuleView, Scope, Severity, Threshold};

/// The screen the shell content sits on (the `click_at` surface).
fn screen() -> egui::Rect {
    egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))
}

/// The content rect the app hands the widget — derived from the shared
/// `MODAL_PANEL` through the real shell geometry (no production drift).
fn content() -> egui::Rect {
    let modal = crate::widgets::settings::MODAL_PANEL;
    crate::widgets::detail_shell::shell_geometry(
        crate::widgets::detail_shell::ResolvedMode::InlineModal,
        screen(),
        egui::Vec2::new(modal.0, modal.1),
        false,
    )
    .content
}

/// The rule editor's rect — the shell content minus the 150px rail.
fn rules_area() -> egui::Rect {
    rules_rect(&layout(content()))
}

/// The editor's geometry for the rules area (the renderer's pure seam —
/// `draft_open` seats the draft band).
fn geo(draft_open: bool) -> EditorGeo {
    EditorGeo::new(rules_area(), draft_open, false)
}

/// The rule views under test — the 12-rule SA5 ladder in engine order.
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

/// The rail item centers (the v4 150px category rail — the painter's geometry).
fn rail_item(index: usize) -> Pos2 {
    layout(content()).rail_items[index].center()
}

/// The open draft (the test's read seam — every draft assert rides it).
fn draft_of(state: &SettingsState) -> &super::rules::RuleDraft {
    state
        .rules_editor
        .draft
        .as_ref()
        .expect("the draft is open")
}

/// Row 0's toggle center (head + row 0, the toggle at the column's anchor).
fn row_toggle_center() -> Pos2 {
    row_toggle_rect(&geo(false).cols, row_rect(rules_area(), 0, 0.0)).center()
}

/// Row 0's center (the row click opens its draft).
fn row0_center() -> Pos2 {
    row_rect(rules_area(), 0, 0.0).center()
}

/// S2: the rail switches the view — `ALERT RULES` opens the editor,
/// `POLLING` returns; switching requests no action.
#[test]
fn rail_switches_rules_view() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    let mut action = None;
    // The rail order: POLLING, NETWORK, DISPLAY, ALERT RULES, FILE.
    click(&mut state, &mut action, &views, rail_item(3));
    assert!(state.rules_mode(), "ALERT RULES opens the editor");
    assert!(action.is_none(), "switching the view requests nothing");
    click(&mut state, &mut action, &views, rail_item(0));
    assert!(!state.rules_mode(), "POLLING switches back to the form");
}

/// S3: every head anchor shares its column's exact cell x — the columns
/// never overlap, left to right (the 16–26px head/cell misalignment the
/// diagnosis flagged cannot recur).
#[test]
fn columns_align_heads_to_cells() {
    let rect = rules_area();
    let cols = TableColumns::new(rect);
    assert_eq!(cols.rule_x, rect.min.x + 20.0, "the RULE anchor");
    assert_eq!(cols.metric_x, rect.min.x + 200.0, "the METRIC anchor");
    assert_eq!(cols.threshold_x, rect.min.x + 380.0, "the THRESHOLD anchor");
    assert_eq!(cols.severity_x, rect.min.x + 530.0, "the SEVERITY anchor");
    // The ENABLED head right-aligns to the toggle's right edge.
    assert_eq!(cols.toggle_right, rect.max.x - 20.0);
    assert_eq!(cols.toggle_x, cols.toggle_right - TOG_W);
    // The columns never overlap, left to right.
    assert!(cols.rule_x < cols.metric_x);
    assert!(cols.metric_x < cols.threshold_x);
    assert!(cols.threshold_x < cols.severity_x);
    assert!(cols.severity_x < cols.toggle_x);
}

/// S3: the stack rides the 28px pitch, the scroll shifts it up and the
/// 32×16 toggle vertically centers in its row at the column's anchor.
#[test]
fn row_stack_rides_the_pitch() {
    let rect = rules_area();
    let g = geo(false);
    let r0 = row_rect(rect, 0, 0.0);
    let r1 = row_rect(rect, 1, 0.0);
    assert_eq!(r1.min.y - r0.min.y, ROW_H);
    let plain = row_rect(rect, 2, 0.0);
    assert_eq!(row_rect(rect, 2, 8.0).min.y, plain.min.y - 8.0);
    let tog = row_toggle_rect(&g.cols, r0);
    assert_eq!(tog.width(), TOG_W);
    assert_eq!(tog.height(), TOG_H);
    assert_eq!(tog.center().y, r0.center().y);
    assert_eq!(tog.min.x, g.cols.toggle_x);
}

/// S3: the subtle `#c40606` dot rides CRIT rows only (a 4px square in the
/// SEVERITY gutter); WARN rows carry none (they stay monochrome).
#[test]
fn crit_dot_only_on_crit_rows() {
    let views = views();
    let rect = rules_area();
    let g = geo(false);
    let crit = views.iter().find(|v| v.severity.is_crit()).unwrap();
    let warn = views.iter().find(|v| !v.severity.is_crit()).unwrap();
    let cy = row_rect(rect, 0, 0.0).center().y;
    let dot = crit_dot_rect(&g.cols, crit, cy).expect("CRIT rows carry the dot");
    assert_eq!(dot.width(), 4.0, "the subtle 4px square");
    assert!(dot.max.x < g.cols.severity_x, "the dot rides the gutter");
    assert_eq!(dot.center().y, cy);
    let warn_dot = crit_dot_rect(&g.cols, warn, cy);
    assert!(warn_dot.is_none(), "WARN stays monochrome");
}

/// S3: the table scroll clamps into the stack's tail every frame (the
/// viewport shrinks under the draft band) — an oversized offset lands on
/// the tail.
#[test]
fn table_scroll_clamps_into_the_stack_tail() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    state.rules_editor.table_scroll = 10_000.0;
    let mut action = None;
    // Any frame through the shell clamps the offset.
    let corner = Pos2::new(rules_area().min.x + 4.0, rules_area().top() + 4.0);
    click(&mut state, &mut action, &views, corner);
    let g = geo(false);
    let max = (views.len() as f32 * ROW_H - g.viewport.height()).max(0.0);
    assert_eq!(state.rules_editor.table_scroll, max, "the offset clamps");
}

/// The table's sharp toggle reports `SetEnabled(id, !enabled)` instantly —
/// the app owns the engine call; the widget stays IO-free.
#[test]
fn table_toggle_reports_set_enabled() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    let mut action = None;
    click(&mut state, &mut action, &views, row_toggle_center());
    match action {
        Some(RuleAction::SetEnabled(id, enabled)) => {
            assert_eq!(id, "cpu_temp_high");
            assert!(!enabled, "the enabled rule toggles off");
        }
        other => panic!("expected SetEnabled, got {other:?}"),
    }
}

/// S3: the typed buffers — a valid threshold mirrors into the slot on
/// commit; a bad one keeps the last-good value and flags the box; the
/// seconds buffers share the grammar (finite, ≥ 0).
#[test]
fn draft_band_commits_typed_buffers() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    state.rules_editor.toggle_row(0, &views[0]);
    // The bundled crit rule seeds its buffers from the committed slots.
    assert_eq!(draft_of(&state).threshold_text, "90");
    assert!(state.rules_editor.threshold_ok());
    // A valid edit mirrors on commit…
    state.rules_editor.draft.as_mut().unwrap().threshold_text = "95".to_owned();
    state.rules_editor.commit_threshold();
    assert_eq!(draft_of(&state).threshold, 95.0);
    // …a bad one keeps the last-good slot and flags the box.
    state.rules_editor.draft.as_mut().unwrap().threshold_text = "abc".to_owned();
    assert!(
        !state.rules_editor.threshold_ok(),
        "bad buffers flag the box"
    );
    state.rules_editor.commit_threshold();
    assert_eq!(draft_of(&state).threshold, 95.0, "last-good stands");
    // The seconds buffers: finite, ≥ 0 (the hold round-trips).
    state.rules_editor.draft.as_mut().unwrap().for_text = "-5".to_owned();
    assert!(!state.rules_editor.for_ok());
    state.rules_editor.commit_for();
    assert_eq!(draft_of(&state).for_seconds, 10.0);
    state.rules_editor.draft.as_mut().unwrap().for_text = "45".to_owned();
    state.rules_editor.commit_for();
    assert_eq!(draft_of(&state).for_seconds, 45.0);
}

/// S3: the metric dropdown — the box click opens it, the panel clamps into
/// the editor rect (the 21-metric stack scrolls inside it), a row pick
/// adopts the metric and closes, a click far outside closes without one.
#[test]
fn metric_dropdown_opens_picks_and_closes() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    let mut action = None;
    // Row 0 opens its draft (the metric = the bundled rule's).
    click(&mut state, &mut action, &views, row0_center());
    assert!(state.rules_editor.draft_open());
    let metric_box = geo(true).draft.as_ref().unwrap().metric_box;
    // The selector click opens the dropdown…
    click(&mut state, &mut action, &views, metric_box.center());
    assert!(state.rules_editor.metric_popup_open, "the click opens it");
    // …the panel clamps into the editor rect and overflows (scrolls).
    let panel = layout::dropdown_panel(metric_box, METRICS.len(), rules_area(), 0.0);
    assert!(rules_area().contains_rect(panel.panel), "inside the editor");
    assert!(panel.overflowing, "the 21-metric stack overflows the panel");
    // …a row pick adopts the metric and closes.
    let current = draft_of(&state).metric;
    let target = METRICS
        .iter()
        .position(|m| *m != current)
        .expect("a second metric exists");
    let row = panel
        .items
        .iter()
        .find(|(i, _)| *i == target)
        .expect("the target row is visible at scroll 0")
        .1;
    click(&mut state, &mut action, &views, row.center());
    assert_eq!(draft_of(&state).metric, METRICS[target], "the pick adopts");
    assert!(!state.rules_editor.metric_popup_open, "the pick closes it");
    // Re-open, then click far outside (the action band): the catcher closes
    // the dropdown without picking.
    click(&mut state, &mut action, &views, metric_box.center());
    assert!(state.rules_editor.metric_popup_open);
    let band = action_band_rects(rules_area(), geo(true).band_y);
    click(&mut state, &mut action, &views, band[0].center());
    assert!(!state.rules_editor.metric_popup_open, "outside closes it");
    assert_eq!(draft_of(&state).metric, METRICS[target], "the pick is kept");
}

/// S3: the `WARN | CRIT` segmented toggle picks severity directly (no
/// cycle) and the notify toggle flips the draft — real clicks on the
/// painted geometry.
#[test]
fn severity_segmented_and_notify_toggle_pick_directly() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    let mut action = None;
    click(&mut state, &mut action, &views, row0_center());
    let sev = geo(true).draft.as_ref().unwrap().sev_rect;
    let cell_w = sev.width() / 2.0;
    // The bundled rule is crit: the WARN cell flips it, the CRIT cell back.
    assert_eq!(draft_of(&state).severity, Severity::Crit);
    let warn_cell = Pos2::new(sev.min.x + cell_w / 2.0, sev.center().y);
    click(&mut state, &mut action, &views, warn_cell);
    assert_eq!(draft_of(&state).severity, Severity::Warn, "WARN picks warn");
    let crit_cell = Pos2::new(sev.min.x + cell_w * 1.5, sev.center().y);
    click(&mut state, &mut action, &views, crit_cell);
    assert_eq!(draft_of(&state).severity, Severity::Crit, "CRIT picks crit");
    // The notify toggle flips the draft's state.
    let before = draft_of(&state).desktop_notify;
    let notify = geo(true).draft.as_ref().unwrap().notify_rect;
    click(&mut state, &mut action, &views, notify.center());
    assert_eq!(draft_of(&state).desktop_notify, !before, "the toggle flips");
}

/// S3: APPLY reports the round-tripped rule (`Upsert`) and closes the
/// draft; DISCARD closes the next one without reporting an action.
#[test]
fn apply_and_discard_close_the_draft() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    let mut action = None;
    click(&mut state, &mut action, &views, row0_center());
    assert!(state.rules_editor.draft_open(), "the row click opens it");
    let apply = geo(true).draft.as_ref().unwrap().apply_rect;
    click(&mut state, &mut action, &views, apply.center());
    match action {
        Some(RuleAction::Upsert(rule)) => {
            assert_eq!(rule.id, "cpu_temp_high");
            assert_eq!(rule.metric, Metric::CpuTempC);
            assert_eq!(rule.threshold, Threshold::F(90.0), "the slot round-trips");
            assert_eq!(rule.severity, Severity::Crit, "the bundled rule is crit");
        }
        other => panic!("expected Upsert, got {other:?}"),
    }
    assert!(!state.rules_editor.draft_open(), "APPLY closes the draft");
    // DISCARD closes the next draft without reporting an action.
    action = None;
    click(&mut state, &mut action, &views, row0_center());
    let discard = geo(true).draft.as_ref().unwrap().discard_rect;
    click(&mut state, &mut action, &views, discard.center());
    assert!(!state.rules_editor.draft_open(), "DISCARD closes the draft");
    assert!(action.is_none(), "DISCARD reports nothing");
}

/// The action band: `RELOAD RULES` reports `Reload`, `+ ADD RULE` opens a
/// new-rule draft over the first free `custom_N` id.
#[test]
fn action_band_reports_and_add_opens_draft() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    let mut action = None;
    let buttons = action_band_rects(rules_area(), geo(false).band_y);
    click(&mut state, &mut action, &views, buttons[2].center());
    assert!(matches!(action, Some(RuleAction::Reload)));
    action = None;
    click(&mut state, &mut action, &views, buttons[0].center());
    assert!(state.rules_editor.draft_open(), "ADD RULE opens the draft");
    let draft = draft_of(&state);
    assert!(draft.id_editable, "the new-rule draft edits its id");
    assert_eq!(draft.id, "custom_1", "the first free custom id");
}

/// SA5/S3: every bundled rule's untouched draft round-trips every field
/// (seed fidelity — no panic on any metric kind, bool included).
#[test]
fn draft_seeds_every_bundled_rule() {
    let views = views();
    // W5: 12 rules after removing disk_usage_high.
    assert_eq!(views.len(), 12, "the SA5 ladder");
    for (index, view) in views.iter().enumerate() {
        let mut state = SettingsState::new(None, None);
        state.set_rules_mode(true);
        state.rules_editor.toggle_row(index, view);
        assert!(state.rules_editor.draft_open(), "{} draft opens", view.id);
        let rule = state.rules_editor.to_rule().unwrap();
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

/// SA5/S3: the mutate-and-revert grammar — the typed hold buffer, the
/// severity pick and the notify toggle each return their control to origin.
#[test]
fn draft_controls_revert_to_origin() {
    let views = views();
    for (index, view) in views.iter().enumerate() {
        let mut state = SettingsState::new(None, None);
        state.set_rules_mode(true);
        state.rules_editor.toggle_row(index, view);
        // Mutate-and-revert: every control returns to origin.
        let editor = &mut state.rules_editor;
        let seeded_for = editor.draft.as_ref().unwrap().for_text.clone();
        editor.draft.as_mut().unwrap().for_text = "999".to_owned();
        editor.commit_for();
        assert_eq!(editor.draft.as_ref().unwrap().for_seconds, 999.0);
        editor.draft.as_mut().unwrap().for_text = seeded_for;
        editor.commit_for();
        let other = if view.severity.is_crit() {
            Severity::Warn
        } else {
            Severity::Crit
        };
        editor.set_severity(other);
        editor.set_severity(view.severity);
        editor.toggle_notify();
        editor.toggle_notify();
        let rule = state.rules_editor.to_rule().unwrap();
        assert_eq!(
            rule.for_seconds, view.for_seconds,
            "{} hold reverts",
            view.id
        );
        assert_eq!(rule.severity, view.severity, "{} severity reverts", view.id);
        assert_eq!(
            rule.desktop_notify, view.desktop_notify,
            "{} notify reverts",
            view.id
        );
    }
}

/// S1/P0: editing a rule preserves its label — an explicit label
/// round-trips into the upserted rule; an auto-generated one stays
/// `label = none` (the draft never materializes the auto string).
#[test]
fn rule_edit_preserves_label() {
    let views = views();
    let mut state = SettingsState::new(None, None);
    state.set_rules_mode(true);
    // The bundled ladder carries no explicit labels — the auto grammar is
    // detected and the draft label stays empty.
    state.rules_editor.toggle_row(0, &views[0]);
    assert_eq!(draft_of(&state).label, "", "auto labels stay empty");
    let rule = state.rules_editor.to_rule().expect("rule builds");
    assert_eq!(rule.label, None, "label = none round-trips");
    // A labelled rule keeps its label through the draft.
    state.rules_editor.close();
    let mut labelled = views[0].clone();
    labelled.label = "CPU PANIC WATCH".to_owned();
    state.rules_editor.toggle_row(0, &labelled);
    assert_eq!(draft_of(&state).label, "CPU PANIC WATCH", "labels survive");
    let rule = state.rules_editor.to_rule().expect("rule builds");
    assert_eq!(rule.label.as_deref(), Some("CPU PANIC WATCH"));
}

/// The `RuleView` condition grammar (shared by the drawer's quick-rules
/// ledger and this editor): op + integer-trimmed threshold + unit + hold +
/// severity + scope.
#[test]
fn condition_grammar() {
    let views = views();
    assert_eq!(views[0].condition_text(), ">= 90°C · 10S · CRIT · GLOBAL");
    // The bool rule reads `== FALSE`.
    let network = views.iter().find(|v| v.id == "network_down").unwrap();
    assert_eq!(network.condition_text(), "== FALSE · 30S · CRIT · HOST");
    // The SA5 ladder reads the same grammar across the new metric kinds:
    // percent metrics carry `%`, the dimensionless counts read bare.
    let iowait = views.iter().find(|v| v.id == "cpu_iowait_watch").unwrap();
    assert_eq!(iowait.condition_text(), ">= 30% · 60S · WARN · GLOBAL");
    let battery = views.iter().find(|v| v.id == "battery_low").unwrap();
    assert_eq!(battery.condition_text(), "<= 15% · 0S · WARN · GLOBAL");
    let dstate = views.iter().find(|v| v.id == "d_state_stall").unwrap();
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
