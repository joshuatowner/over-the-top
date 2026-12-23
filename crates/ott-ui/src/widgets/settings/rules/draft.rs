//! AL5: the draft editor band — the inline rule editor's grammar: the three
//! D3 steppers (`[-] [value] [+]`), the severity cycle + notify boxes, the
//! APPLY/DISCARD buttons and the real `egui::TextEdit` label/ID fields. The
//! hit rects live in [`super::render`] (they mirror this geometry).

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::alerts::Scope;

use super::super::render::{label_node, paint_box, paint_glyph, paint_text_row, KEY_INK};
use super::super::SettingsState;
use super::{RuleDraft, RulesEditorState};
use crate::theme;

/// The draft band's clickable rects (the hit pass fills them; this module's
/// paint pass mirrors the same geometry).
#[derive(Debug, Default)]
pub(super) struct DraftHits {
    pub(super) th_minus: bool,
    pub(super) th_plus: bool,
    pub(super) for_minus: bool,
    pub(super) for_plus: bool,
    pub(super) cd_minus: bool,
    pub(super) cd_plus: bool,
    pub(super) sev: bool,
    pub(super) notify: bool,
    pub(super) apply: bool,
    pub(super) discard: bool,
}

/// A stepper's `[-]` square (18×18, `x` = the group's left edge).
pub(super) fn stepper_minus(rect: Rect, x: f32, cy: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.min.x + x + 80.0, cy - 9.0),
        Vec2::splat(18.0),
    )
}

/// A stepper's `[+]` square.
pub(super) fn stepper_plus(rect: Rect, x: f32, cy: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.min.x + x + 186.0, cy - 9.0),
        Vec2::splat(18.0),
    )
}

/// A stepper's value box.
fn stepper_value(rect: Rect, x: f32, cy: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.min.x + x + 102.0, cy - 9.0),
        Vec2::new(80.0, 18.0),
    )
}

/// The draft band: the editing title + the fixed metric/op/scope readout,
/// the three steppers, the severity/notify boxes and the APPLY/DISCARD
/// buttons (the `TextEdit`s paint last — see [`paint_draft_text_fields`]).
pub(super) fn paint_draft_band(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    draft: &RuleDraft,
) {
    painter.hline(
        rect.min.x..=rect.max.x,
        top - 0.5,
        egui::Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    paint_draft_header(painter, ctx, rect, top, draft);
    paint_draft_steppers(painter, ctx, rect, top, draft);
    paint_draft_boxes(painter, ctx, rect, top, draft);
    paint_draft_buttons(painter, ctx, rect, top);
}

/// The draft band's title row: `NEW RULE` / `EDITING: <ID>` left, the fixed
/// metric/op/scope readout right.
fn paint_draft_header(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    draft: &RuleDraft,
) {
    let title = if draft.id_editable {
        "NEW RULE".to_owned()
    } else {
        format!("EDITING: {}", draft.id.to_uppercase())
    };
    label_node(ctx, &title);
    painter.text(
        Pos2::new(rect.min.x + 20.0, top + 14.0),
        egui::Align2::LEFT_CENTER,
        &title,
        theme::exo_medium(theme::MICRO_SIZE),
        theme::INK_PRIMARY,
    );
    let readout = format!(
        "{} · {} · {}",
        draft.metric.display_name().to_uppercase(),
        draft.op.as_str(),
        match draft.scope {
            Scope::Global => "GLOBAL",
            Scope::Disk => "DISK",
            Scope::Host => "HOST",
        },
    );
    label_node(ctx, &readout);
    painter.text(
        Pos2::new(rect.max.x - 20.0, top + 14.0),
        egui::Align2::RIGHT_CENTER,
        &readout,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}

/// The three steppers (D3 grammar: label + `[-] [value] [+]`).
fn paint_draft_steppers(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    draft: &RuleDraft,
) {
    let cy = top + 42.0;
    let steppers = [
        (20.0, "THRESHOLD", RulesEditorState::threshold_text(draft)),
        (264.0, "FOR", secs_text(draft.for_seconds)),
        (508.0, "COOLDOWN", secs_text(draft.cooldown_seconds)),
    ];
    for (x, label, value) in steppers {
        label_node(ctx, label);
        painter.text(
            Pos2::new(rect.min.x + x, cy),
            egui::Align2::LEFT_CENTER,
            label,
            theme::exo(theme::LABEL_SIZE),
            KEY_INK,
        );
        paint_box(painter, stepper_value(rect, x, cy), &value, false, true);
        paint_glyph(painter, stepper_minus(rect, x, cy), true, true);
        paint_glyph(painter, stepper_plus(rect, x, cy), false, true);
    }
}

/// The severity cycle + the notify toggle boxes.
fn paint_draft_boxes(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    draft: &RuleDraft,
) {
    let cy3 = top + 74.0;
    label_node(ctx, "SEVERITY");
    painter.text(
        Pos2::new(rect.min.x + 20.0, cy3),
        egui::Align2::LEFT_CENTER,
        "SEVERITY",
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    let sev = draft.severity.as_str().to_uppercase();
    paint_box(
        painter,
        Rect::from_min_size(
            Pos2::new(rect.min.x + 110.0, cy3 - 9.0),
            Vec2::new(70.0, 18.0),
        ),
        &sev,
        false,
        true,
    );
    label_node(ctx, "NOTIFY");
    painter.text(
        Pos2::new(rect.min.x + 210.0, cy3),
        egui::Align2::LEFT_CENTER,
        "NOTIFY",
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    paint_box(
        painter,
        Rect::from_min_size(
            Pos2::new(rect.min.x + 280.0, cy3 - 9.0),
            Vec2::new(54.0, 18.0),
        ),
        if draft.desktop_notify { "ON" } else { "—" },
        false,
        true,
    );
}

/// APPLY (white-inverted, D3 SAVE grammar) + DISCARD (stroke).
fn paint_draft_buttons(painter: &egui::Painter, ctx: &egui::Context, rect: Rect, top: f32) {
    let cy4 = top + 106.0;
    let apply = Rect::from_min_size(
        Pos2::new(rect.min.x + 20.0, cy4 - 11.0),
        Vec2::new(90.0, 22.0),
    );
    painter.rect_filled(apply, theme::RADIUS_SHARP, theme::PRIMARY);
    label_node(ctx, "APPLY");
    painter.text(
        apply.center(),
        egui::Align2::CENTER_CENTER,
        "APPLY",
        theme::exo(theme::LABEL_SIZE),
        theme::BG,
    );
    let discard = Rect::from_min_size(
        Pos2::new(rect.min.x + 120.0, cy4 - 11.0),
        Vec2::new(90.0, 22.0),
    );
    painter.rect_stroke(
        discard,
        theme::RADIUS_SHARP,
        egui::Stroke::new(1.0, theme::SECONDARY),
        egui::StrokeKind::Middle,
    );
    label_node(ctx, "DISCARD");
    painter.text(
        discard.center(),
        egui::Align2::CENTER_CENTER,
        "DISCARD",
        theme::exo(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
}

/// The draft band's real `egui::TextEdit`s (the ID field for new rules +
/// the label field) — allocated last so their click senses sit above every
/// painted rect. Both ride the shared `paint_text_row` grammar (label left
/// of the box, `#444` frame).
pub(super) fn paint_draft_text_fields(
    ui: &mut egui::Ui,
    rect: Rect,
    top: f32,
    state: &mut SettingsState,
) {
    let Some(draft) = state.rules_editor.draft.as_mut() else {
        return;
    };
    if draft.id_editable {
        let id_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 140.0, top + 3.0),
            Vec2::new(220.0, 22.0),
        );
        paint_text_row(ui, &id_rect, "ID", &mut draft.id);
    }
    let label_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + 430.0, top + 74.0 - 11.0),
        Vec2::new((rect.width() - 450.0).max(80.0), 22.0),
    );
    paint_text_row(ui, &label_rect, "LABEL", &mut draft.label);
}

/// A seconds readout, integer-trimmed (`60` not `60.0` — the stepper steps
/// in whole seconds, but a hand-authored TOML hold may not be).
fn secs_text(secs: f64) -> String {
    if secs == secs.trunc() && secs.is_finite() {
        format!("{}S", secs as i64)
    } else {
        format!("{secs:.1}S")
    }
}
