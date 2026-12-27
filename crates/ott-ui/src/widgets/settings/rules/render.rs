//! AL5: the rule editor's render flow — the `[GENERAL │ ALERT RULES]`
//! section toggle, the ledger table (hit pass → dispatch → paint pass) and
//! the action band. The draft band's grammar lives in [`super::draft`].

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::alerts::RuleView;

use super::super::render::{clicked, label_node};
use super::super::SettingsState;
use super::draft::{
    paint_draft_band, paint_draft_text_fields, stepper_minus, stepper_plus, DraftHits,
};
use super::{RuleAction, SECTIONS, TOGGLE_H, TOGGLE_W};
use crate::{
    theme,
    widgets::detail_shell::{header_band_above, header_slots, segmented_toggle},
    widgets::processes,
};

// Table geometry.
const HEAD_H: f32 = 24.0;
const ROW_H: f32 = 28.0;
/// The action band's height (22px buttons + slack).
const ACTION_H: f32 = 34.0;
/// The draft editor band's height (four 28px rows + hairline slack).
const DRAFT_H: f32 = 136.0;
/// The sharp toggle's geometry (the drawer's grammar).
const TOG_W: f32 = 24.0;
const TOG_H: f32 = 12.0;

/// Paints the `[GENERAL │ ALERT RULES]` section toggle in the shell header
/// band (P0.1 `header_slots` — the file-usage mode-toggle pattern) and
/// applies the clicked section.
pub fn paint_section_toggle(ui: &mut egui::Ui, content: Rect, state: &mut SettingsState) {
    let band = header_band_above(content);
    let slots = header_slots(band, TOGGLE_W);
    let toggle = Rect::from_min_size(
        Pos2::new(slots.actions.max.x - TOGGLE_W, slots.cy - TOGGLE_H / 2.0),
        Vec2::new(TOGGLE_W, TOGGLE_H),
    );
    let resp = segmented_toggle(ui, toggle, &SECTIONS, usize::from(state.rules_mode));
    if let Some(index) = resp.clicked {
        state.rules_mode = index == 1;
    }
}

/// Renders the rule editor inside `rect` (a detail-shell content rect):
/// the ledger table + the action band + the open draft band.
pub fn render_rules_editor(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut SettingsState,
    views: &[RuleView],
    action: &mut Option<RuleAction>,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let draft_open = state.rules_editor.draft.is_some();
    let draft_top = rect.bottom() - DRAFT_H;
    let floor = if draft_open {
        draft_top - ACTION_H - 4.0
    } else {
        rect.bottom() - 4.0
    };
    let room = ((floor - rect.top() - HEAD_H) / ROW_H).max(0.0) as usize;
    // Overflow (the 13-rule SA5 ladder exceeds this panel): the `+N MORE`
    // indicator takes the last table slot, so the action band — which
    // anchors under `table_bottom` — never collides with the indicator.
    let (shown, overflow) = if views.len() > room {
        (room.saturating_sub(1), true)
    } else {
        (views.len(), false)
    };
    // The table's bottom: under the last shown row (+ the indicator slot),
    // never past the floor (the action band anchors here).
    let table_bottom =
        (rect.top() + HEAD_H + (shown + usize::from(overflow)) as f32 * ROW_H).min(floor);
    // ── Hit pass (before the painter handle — the two-pass contract) ─────
    let hits = EditorHits {
        table: table_hits(ui, rect, shown),
        add: clicked(ui, button_rect(rect, 0, table_bottom + 8.0), true),
        test: clicked(ui, button_rect(rect, 1, table_bottom + 8.0), true),
        reload: clicked(ui, button_rect(rect, 2, table_bottom + 8.0), true),
        draft: if draft_open {
            draft_hit_rects(ui, rect, draft_top)
        } else {
            DraftHits::default()
        },
    };
    // ── Dispatch ──────────────────────────────────────────────────────────
    dispatch_editor(hits, state, views, action);
    // ── Paint pass ────────────────────────────────────────────────────────
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    paint_table_head(painter, &ctx, rect);
    for (i, view) in views.iter().take(shown).enumerate() {
        let y = rect.top() + HEAD_H + i as f32 * ROW_H;
        paint_table_row(
            painter,
            &ctx,
            rect,
            view,
            y,
            state.rules_editor.selected == Some(i),
        );
    }
    if overflow {
        // The indicator rides the reserved last slot — above the band.
        painter.text(
            Pos2::new(rect.min.x + 20.0, table_bottom - ROW_H / 2.0),
            egui::Align2::LEFT_CENTER,
            format!("+{} MORE", views.len() - shown),
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    paint_action_band(painter, &ctx, rect, table_bottom + 8.0, state);
    if let Some(draft) = state.rules_editor.draft.as_ref() {
        paint_draft_band(painter, &ctx, rect, draft_top, draft);
    }
    // The label `TextEdit`s allocate their own widgets — last (they sit in
    // the draft band, clear of every hit rect above).
    if draft_open {
        paint_draft_text_fields(ui, rect, draft_top, state);
    }
}

/// One frame's click results (the hit pass fills them; [`dispatch_editor`]
/// consumes them — the allocation and the side effects stay separated).
struct EditorHits {
    /// The table row's hits: `(row, toggle)` — the toggle wins when both
    /// rects contain the pointer (the smaller widget allocated later).
    table: (Option<usize>, Option<usize>),
    add: bool,
    test: bool,
    reload: bool,
    draft: DraftHits,
}

/// The table's hit rects: row 0..`shown` full-width + each row's sharp
/// toggle at the right edge (allocated after the row, so the toggle wins
/// the overlapping click — the file-usage ledger's icon grammar).
fn table_hits(ui: &mut egui::Ui, rect: Rect, shown: usize) -> (Option<usize>, Option<usize>) {
    let mut row_clicked: Option<usize> = None;
    let mut toggle_clicked: Option<usize> = None;
    for i in 0..shown {
        let y = rect.top() + HEAD_H + i as f32 * ROW_H;
        let row = Rect::from_min_size(Pos2::new(rect.min.x, y), Vec2::new(rect.width(), ROW_H));
        if clicked(ui, row, true) {
            row_clicked = Some(i);
        }
        let tog = Rect::from_min_size(
            Pos2::new(rect.max.x - 48.0, y + (ROW_H - TOG_H) / 2.0),
            Vec2::new(TOG_W, TOG_H),
        );
        if clicked(ui, tog, true) {
            toggle_clicked = Some(i);
        }
    }
    (row_clicked, toggle_clicked)
}

/// The draft band's hit rects (mirroring [`super::draft`]'s paint geometry:
/// the three steppers, the severity/notify boxes, APPLY/DISCARD).
fn draft_hit_rects(ui: &mut egui::Ui, rect: Rect, draft_top: f32) -> DraftHits {
    let mut hits = DraftHits::default();
    let cy = draft_top + 42.0;
    hits.th_minus = clicked(ui, stepper_minus(rect, 20.0, cy), true);
    hits.th_plus = clicked(ui, stepper_plus(rect, 20.0, cy), true);
    hits.for_minus = clicked(ui, stepper_minus(rect, 264.0, cy), true);
    hits.for_plus = clicked(ui, stepper_plus(rect, 264.0, cy), true);
    hits.cd_minus = clicked(ui, stepper_minus(rect, 508.0, cy), true);
    hits.cd_plus = clicked(ui, stepper_plus(rect, 508.0, cy), true);
    let cy3 = draft_top + 74.0;
    hits.sev = clicked(
        ui,
        Rect::from_min_size(
            Pos2::new(110.0 + rect.min.x, cy3 - 9.0),
            Vec2::new(70.0, 18.0),
        ),
        true,
    );
    hits.notify = clicked(
        ui,
        Rect::from_min_size(
            Pos2::new(280.0 + rect.min.x, cy3 - 9.0),
            Vec2::new(54.0, 18.0),
        ),
        true,
    );
    let cy4 = draft_top + 106.0;
    hits.apply = clicked(
        ui,
        Rect::from_min_size(
            Pos2::new(rect.min.x + 20.0, cy4 - 11.0),
            Vec2::new(90.0, 22.0),
        ),
        true,
    );
    hits.discard = clicked(
        ui,
        Rect::from_min_size(
            Pos2::new(rect.min.x + 120.0, cy4 - 11.0),
            Vec2::new(90.0, 22.0),
        ),
        true,
    );
    hits
}

/// The editor's side-effect dispatch — the widget reports, the app acts.
fn dispatch_editor(
    hits: EditorHits,
    state: &mut SettingsState,
    views: &[RuleView],
    action: &mut Option<RuleAction>,
) {
    let (row_clicked, toggle_clicked) = hits.table;
    if let Some(i) = toggle_clicked {
        if let Some(view) = views.get(i) {
            *action = Some(RuleAction::SetEnabled(view.id.clone(), !view.enabled));
        }
    } else if let Some(i) = row_clicked {
        if let Some(view) = views.get(i) {
            state.rules_editor.toggle_row(i, view);
        }
    }
    if hits.add {
        state.rules_editor.open_add(views);
    }
    if hits.test {
        *action = Some(RuleAction::TestAlert);
    }
    if hits.reload {
        *action = Some(RuleAction::Reload);
    }
    dispatch_draft(&hits.draft, state, action);
}

/// The draft band's dispatch: the steppers, the severity cycle, the notify
/// toggle and APPLY/DISCARD (an empty `DraftHits` — no draft open — is a
/// no-op).
fn dispatch_draft(hits: &DraftHits, state: &mut SettingsState, action: &mut Option<RuleAction>) {
    if hits.th_minus {
        state.rules_editor.step_threshold(-5.0);
    }
    if hits.th_plus {
        state.rules_editor.step_threshold(5.0);
    }
    if hits.for_minus {
        state.rules_editor.step_for(-5.0);
    }
    if hits.for_plus {
        state.rules_editor.step_for(5.0);
    }
    if hits.cd_minus {
        state.rules_editor.step_cooldown(-60.0);
    }
    if hits.cd_plus {
        state.rules_editor.step_cooldown(60.0);
    }
    if hits.sev {
        state.rules_editor.cycle_severity();
    }
    if hits.notify {
        state.rules_editor.toggle_notify();
    }
    if hits.discard {
        state.rules_editor.close();
    }
    if hits.apply {
        match state.rules_editor.to_rule() {
            Some(rule) => {
                *action = Some(RuleAction::Upsert(rule));
                state.rules_editor.close();
            }
            None => {
                state.rule_status = Some("RULE ID MUST NOT BE EMPTY".to_owned());
            }
        }
    }
}

/// One action-band button's rect (three left-anchored 132×22 buttons).
fn button_rect(rect: Rect, index: usize, y: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.min.x + 20.0 + index as f32 * 140.0, y),
        Vec2::new(132.0, 22.0),
    )
}

/// The table head: the column labels + the hairline under them.
fn paint_table_head(painter: &egui::Painter, ctx: &egui::Context, rect: Rect) {
    let font = theme::exo(theme::CAP_SIZE);
    for (text, x) in [
        ("ID", rect.min.x + 20.0),
        ("CONDITION", rect.min.x + 250.0),
        ("SEVERITY", rect.max.x - 176.0),
        ("NOTIFY", rect.max.x - 96.0),
        ("ENABLED", rect.max.x - 60.0),
    ] {
        label_node(ctx, text);
        painter.text(
            Pos2::new(x, rect.top() + HEAD_H / 2.0),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            theme::INK_DIM,
        );
    }
    painter.hline(
        rect.min.x..=rect.max.x,
        rect.top() + HEAD_H - 0.5,
        egui::Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
}

/// One ledger row: the firing LED + id + condition + severity + notify +
/// the sharp toggle; the selected row carries a 1px frame.
#[allow(clippy::too_many_arguments)]
fn paint_table_row(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    view: &RuleView,
    y: f32,
    selected: bool,
) {
    let row = Rect::from_min_size(Pos2::new(rect.min.x, y), Vec2::new(rect.width(), ROW_H));
    if selected {
        painter.rect_stroke(
            row,
            theme::RADIUS_SHARP,
            egui::Stroke::new(1.0, theme::GUIDE_PRIMARY),
            egui::StrokeKind::Middle,
        );
    }
    // The LED: filled red while firing (the only red — E19 §12), dim
    // otherwise.
    let led = if view.firing {
        theme::ERROR
    } else {
        theme::GUIDE_SECONDARY
    };
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(rect.min.x + 8.0, y + 12.0), Vec2::splat(4.0)),
        theme::RADIUS_SHARP,
        led,
    );
    let id_ink = if view.enabled {
        theme::INK_PRIMARY
    } else {
        theme::INK_DIM
    };
    let id_font = theme::exo_medium(theme::MICRO_SIZE);
    label_node(ctx, &view.id);
    painter.text(
        Pos2::new(rect.min.x + 20.0, y + ROW_H / 2.0),
        egui::Align2::LEFT_CENTER,
        processes::truncate(ctx, &id_font, &view.id, 210.0),
        id_font,
        id_ink,
    );
    let body_font = theme::exo(theme::MICRO_SIZE);
    let cond_w = (rect.max.x - 190.0) - (rect.min.x + 250.0);
    painter.text(
        Pos2::new(rect.min.x + 250.0, y + ROW_H / 2.0),
        egui::Align2::LEFT_CENTER,
        processes::truncate(ctx, &body_font, &view.condition_text(), cond_w.max(0.0)),
        body_font.clone(),
        if view.enabled {
            theme::INK_SUB
        } else {
            theme::INK_DIM
        },
    );
    let sev = view.severity.as_str().to_uppercase();
    label_node(ctx, &sev);
    painter.text(
        Pos2::new(rect.max.x - 150.0, y + ROW_H / 2.0),
        egui::Align2::CENTER_CENTER,
        &sev,
        body_font.clone(),
        if view.severity.is_crit() {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    let notify = if view.desktop_notify { "ON" } else { "—" };
    label_node(ctx, notify);
    painter.text(
        Pos2::new(rect.max.x - 80.0, y + ROW_H / 2.0),
        egui::Align2::CENTER_CENTER,
        notify,
        body_font,
        if view.desktop_notify {
            theme::INK_SUB
        } else {
            theme::INK_DIM
        },
    );
    paint_toggle(
        painter,
        Rect::from_min_size(
            Pos2::new(rect.max.x - 48.0, y + (ROW_H - TOG_H) / 2.0),
            Vec2::new(TOG_W, TOG_H),
        ),
        view.enabled,
    );
}

/// The sharp 24×12 on/off toggle (the drawer's grammar: `#333333` track +
/// the 8px knob square — right/white on, left/dim off).
fn paint_toggle(painter: &egui::Painter, rect: Rect, enabled: bool) {
    painter.rect_filled(rect, theme::RADIUS_SHARP, theme::FEATURE_BG);
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        egui::Stroke::new(
            1.0,
            if enabled {
                theme::INK_SUB
            } else {
                theme::GUIDE_PRIMARY
            },
        ),
        egui::StrokeKind::Middle,
    );
    let knob = if enabled {
        Rect::from_min_size(
            Pos2::new(rect.right() - 10.0, rect.top() + 2.0),
            Vec2::splat(8.0),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
            Vec2::splat(8.0),
        )
    };
    painter.rect_filled(
        knob,
        theme::RADIUS_SHARP,
        if enabled {
            theme::INK_PRIMARY
        } else {
            theme::INK_DIM
        },
    );
}

/// The action band: the three sharp buttons + the dim feedback line.
fn paint_action_band(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    y: f32,
    state: &SettingsState,
) {
    for (index, label) in ["+ ADD RULE", "SEND TEST ALERT", "RELOAD RULES"]
        .iter()
        .enumerate()
    {
        let button = button_rect(rect, index, y);
        painter.rect_stroke(
            button,
            theme::RADIUS_SHARP,
            egui::Stroke::new(1.0, theme::GUIDE_PRIMARY),
            egui::StrokeKind::Middle,
        );
        label_node(ctx, label);
        painter.text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_PRIMARY,
        );
    }
    if let Some(status) = &state.rule_status {
        let font = theme::exo(theme::CAP_SIZE);
        let shown = processes::truncate(ctx, &font, status, 420.0);
        label_node(ctx, &shown);
        painter.text(
            Pos2::new(rect.max.x - 20.0, y + ACTION_H / 2.0 - 3.0),
            egui::Align2::RIGHT_CENTER,
            &shown,
            font,
            theme::INK_SUB,
        );
    }
}
