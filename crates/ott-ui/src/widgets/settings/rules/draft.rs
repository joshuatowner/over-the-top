//! AL5/S3: the inline draft band — the v4 inline edit grammar: the sharp
//! 2px white left accent, the header row (`NEW RULE` / `EDITING: <ID>` +
//! the new rule's ID box left, the fixed metric·op·scope readout right),
//! the typed threshold/hold/suppression boxes (plain sharp text inputs —
//! the quiet `S` suffix inside the seconds boxes' right edges), the metric
//! selector ([`super::metric_popup`]), the `WARN | CRIT` segmented toggle,
//! the notify toggle, the label field and APPLY (white-filled) / DISCARD.
//!
//! [`DraftGeo`] is the pure geometry the hit pass ([`super::render`]), the
//! paint passes and the tests all derive from.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use ott_core::alerts::{Scope, Severity};

use super::super::controls::{
    add_text_box, paint_input_fill, paint_text_box_border, ButtonStyle, UNIT_INK, VALUE_SIZE,
};
use super::super::render::{clicked, label_node};
use super::super::SettingsState;
use super::render::DRAFT_H;
use super::table::{paint_toggle, TOG_H, TOG_W};
use crate::{theme, widgets::detail_shell::segmented_toggle, widgets::processes};

/// The draft band's row centers (band-top-relative: the header, the two
/// 32px field rows and the button row).
const HEADER_CY: f32 = 16.0;
const ROW1_CY: f32 = 48.0;
const ROW2_CY: f32 = 80.0;
const ROW3_CY: f32 = 112.0;
/// The control-box height (the v4 uniform 22px).
const BOX_H: f32 = 22.0;
/// The `WARN | CRIT` segmented options (the severity cell).
const SEV_OPTS: [&str; 2] = ["WARN", "CRIT"];

/// The draft band's control rects (pure — paint + hits + tests share).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DraftGeo {
    /// The sharp 2px white left accent bar (the band's full height).
    pub accent: Rect,
    /// The new rule's ID text box (`None` for an existing rule's edit).
    pub id_box: Option<Rect>,
    /// The typed threshold box.
    pub threshold_box: Rect,
    /// The metric selector box (opens the dropdown).
    pub metric_box: Rect,
    /// The typed hold box (seconds).
    pub for_box: Rect,
    /// The typed suppression box (seconds).
    pub cooldown_box: Rect,
    /// The `WARN | CRIT` segmented toggle.
    pub sev_rect: Rect,
    /// The notify toggle (the sharp 32×16 grammar).
    pub notify_rect: Rect,
    /// The label text box.
    pub label_box: Rect,
    /// APPLY (white-filled) + DISCARD (stroke).
    pub apply_rect: Rect,
    pub discard_rect: Rect,
}

impl DraftGeo {
    pub(crate) fn new(rect: Rect, top: f32, id_editable: bool) -> Self {
        let x = rect.min.x;
        let row1 = top + ROW1_CY - BOX_H / 2.0;
        let row2 = top + ROW2_CY - BOX_H / 2.0;
        let row3 = top + ROW3_CY - BOX_H / 2.0;
        Self {
            accent: Rect::from_min_size(Pos2::new(x, top), Vec2::new(2.0, DRAFT_H)),
            id_box: id_editable.then(|| {
                Rect::from_min_size(
                    Pos2::new(x + 110.0, top + HEADER_CY - BOX_H / 2.0),
                    Vec2::new(200.0, BOX_H),
                )
            }),
            threshold_box: Rect::from_min_size(Pos2::new(x + 94.0, row1), Vec2::new(96.0, BOX_H)),
            metric_box: Rect::from_min_size(Pos2::new(x + 257.0, row1), Vec2::new(180.0, BOX_H)),
            for_box: Rect::from_min_size(Pos2::new(x + 489.0, row1), Vec2::new(64.0, BOX_H)),
            cooldown_box: Rect::from_min_size(Pos2::new(x + 643.0, row1), Vec2::new(64.0, BOX_H)),
            sev_rect: Rect::from_min_size(Pos2::new(x + 94.0, row2), Vec2::new(112.0, BOX_H)),
            notify_rect: Rect::from_min_size(
                Pos2::new(x + 278.0, top + ROW2_CY - TOG_H / 2.0),
                Vec2::new(TOG_W, TOG_H),
            ),
            label_box: Rect::from_min_size(
                Pos2::new(x + 378.0, row2),
                Vec2::new((rect.width() - 398.0).max(80.0), BOX_H),
            ),
            apply_rect: Rect::from_min_size(Pos2::new(x + 18.0, row3), Vec2::new(90.0, BOX_H)),
            discard_rect: Rect::from_min_size(Pos2::new(x + 118.0, row3), Vec2::new(90.0, BOX_H)),
        }
    }
}

/// The draft band's clickable rects (the hit pass fills them; the paint
/// passes mirror the same geometry through [`DraftGeo`]).
#[derive(Debug, Default)]
pub(super) struct DraftHits {
    pub(super) metric_box: bool,
    pub(super) apply: bool,
    pub(super) discard: bool,
}

/// The draft band's hit rects (the metric selector's toggle, APPLY and
/// DISCARD — the segmented toggle + the notify toggle ride the house
/// grammar's coupled allocate+paint call in [`paint_draft_controls`]).
pub(super) fn draft_hits(ui: &mut egui::Ui, geo: &DraftGeo) -> DraftHits {
    DraftHits {
        metric_box: clicked(ui, geo.metric_box, true),
        apply: clicked(ui, geo.apply_rect, true),
        discard: clicked(ui, geo.discard_rect, true),
    }
}

/// The draft band: the hairline + the sharp 2px white accent, the header
/// row, the field rows' labels + control beds + the metric selector's
/// value/caret and the APPLY/DISCARD buttons (the real `TextEdit`s ride
/// [`paint_draft_text_fields`], the segmented/notify toggles
/// [`paint_draft_controls`]).
#[allow(clippy::too_many_arguments)] // the `paint_row` precedent
pub(super) fn paint_draft_band(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    geo: &DraftGeo,
    state: &SettingsState,
) {
    painter.hline(
        rect.min.x..=rect.max.x,
        top - 0.5,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    painter.rect_filled(geo.accent, theme::RADIUS_SHARP, theme::PRIMARY);
    paint_draft_header(painter, ctx, rect, top, state);
    paint_draft_fields(painter, ctx, top, geo, state);
    super::super::controls::paint_sharp_button(
        painter,
        geo.apply_rect,
        "APPLY",
        ButtonStyle::Filled,
        true,
    );
    super::super::controls::paint_sharp_button(
        painter,
        geo.discard_rect,
        "DISCARD",
        ButtonStyle::Stroke,
        true,
    );
}

/// The header row: `NEW RULE` / `EDITING: <ID>` left (+ the new rule's ID
/// box) and the fixed metric·op·scope readout right.
fn paint_draft_header(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    top: f32,
    state: &SettingsState,
) {
    let Some(draft) = state.rules_editor.draft.as_ref() else {
        return;
    };
    let title = if draft.id_editable {
        "NEW RULE".to_owned()
    } else {
        format!("EDITING: {}", draft.id.to_uppercase())
    };
    label_node(ctx, &title);
    painter.text(
        Pos2::new(rect.min.x + 18.0, top + HEADER_CY),
        Align2::LEFT_CENTER,
        &title,
        theme::exo_medium(theme::MICRO_SIZE),
        theme::INK_PRIMARY,
    );
    let readout = format!(
        "{} · {} · {}",
        draft.metric.display_name().to_uppercase(),
        draft.op.as_str(),
        scope_word(draft.scope),
    );
    label_node(ctx, &readout);
    painter.text(
        Pos2::new(rect.max.x - 20.0, top + HEADER_CY),
        Align2::RIGHT_CENTER,
        &readout,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// The field rows: the `#2B2B2B` beds (the `TextEdit`s paint over them),
/// the calm-gray field labels, the metric selector's value + caret and the
/// quiet `S` suffixes inside the seconds boxes.
fn paint_draft_fields(
    painter: &egui::Painter,
    ctx: &egui::Context,
    top: f32,
    geo: &DraftGeo,
    state: &SettingsState,
) {
    for bed in [
        geo.threshold_box,
        geo.metric_box,
        geo.for_box,
        geo.cooldown_box,
        geo.label_box,
    ] {
        paint_input_fill(painter, bed);
    }
    if let Some(id_box) = geo.id_box {
        paint_input_fill(painter, id_box);
    }
    for (label, x, cy) in [
        ("THRESHOLD", 18.0, ROW1_CY),
        ("METRIC", 205.0, ROW1_CY),
        ("FOR", 457.0, ROW1_CY),
        ("COOLDOWN", 573.0, ROW1_CY),
        ("SEVERITY", 18.0, ROW2_CY),
        ("NOTIFY", 226.0, ROW2_CY),
        ("LABEL", 330.0, ROW2_CY),
    ] {
        label_node(ctx, label);
        painter.text(
            Pos2::new(geo.accent.min.x + x, top + cy),
            Align2::LEFT_CENTER,
            label,
            theme::exo(theme::TAG_SIZE),
            theme::INK_SUB,
        );
    }
    let Some(draft) = state.rules_editor.draft.as_ref() else {
        return;
    };
    // The metric selector's value + the dropdown-affordance caret.
    let value = draft.metric.display_name();
    let font = theme::exo(VALUE_SIZE);
    label_node(ctx, value);
    painter.text(
        Pos2::new(geo.metric_box.min.x + 8.0, top + ROW1_CY),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &font, value, geo.metric_box.width() - 30.0),
        font,
        theme::INK_PRIMARY,
    );
    let c = Pos2::new(geo.metric_box.max.x - 14.0, top + ROW1_CY);
    let d = 4.0;
    let caret = Stroke::new(1.5, theme::SECONDARY);
    painter.line_segment(
        [c + Vec2::new(-d, -2.0), c + Vec2::new(d + 2.0, -2.0)],
        caret,
    );
    painter.line_segment(
        [c + Vec2::new(d + 2.0, -2.0), c + Vec2::new(d - 2.0, 3.0)],
        caret,
    );
    // The quiet `S` suffixes (the `MS` suffix grammar, right edge).
    for box_rect in [geo.for_box, geo.cooldown_box] {
        label_node(ctx, "S");
        painter.text(
            Pos2::new(box_rect.max.x - 6.0, top + ROW1_CY),
            Align2::RIGHT_CENTER,
            "S",
            theme::exo(theme::MICRO_SIZE),
            UNIT_INK,
        );
    }
}

/// The draft band's interactive controls: the `WARN | CRIT` segmented
/// toggle + the notify toggle (the segmented house grammar couples hit +
/// paint + dispatch in one call, so both ride here — the caller skips them
/// while the metric dropdown owns the editor).
pub(super) fn paint_draft_controls(ui: &mut egui::Ui, geo: &DraftGeo, state: &mut SettingsState) {
    let Some(draft) = state.rules_editor.draft.as_ref() else {
        return;
    };
    // The draft's read values copy out before the mutable dispatch below.
    let (sev_crit, notify_on) = (draft.severity.is_crit(), draft.desktop_notify);
    let resp = segmented_toggle(ui, geo.sev_rect, &SEV_OPTS, usize::from(sev_crit));
    if let Some(index) = resp.clicked {
        state.rules_editor.set_severity(if index == 0 {
            Severity::Warn
        } else {
            Severity::Crit
        });
    }
    if clicked(ui, geo.notify_rect, true) {
        state.rules_editor.toggle_notify();
    }
    let painter = ui.painter();
    paint_toggle(painter, geo.notify_rect, notify_on);
}

/// One frame's `TextEdit` responses (the commit + border pass consumes
/// them — the draft borrow must die before the commits).
struct TextEdits {
    threshold: egui::Response,
    hold: egui::Response,
    cooldown: egui::Response,
    label: egui::Response,
    id: Option<egui::Response>,
}

/// The draft band's real `egui::TextEdit`s (the typed buffers + the label +
/// the new rule's ID) — allocated last so their focus/click senses sit
/// above every painted rect. A changed buffer commits immediately (a bad
/// buffer keeps the last-good slot); the border pass then flags it `#c40606`.
pub(super) fn paint_draft_text_fields(
    ui: &mut egui::Ui,
    geo: &DraftGeo,
    state: &mut SettingsState,
) {
    let edits = match state.rules_editor.draft.as_mut() {
        Some(draft) => TextEdits {
            threshold: add_text_box(
                ui,
                "rules_threshold",
                geo.threshold_box,
                &mut draft.threshold_text,
            ),
            hold: add_text_box(ui, "rules_for", geo.for_box, &mut draft.for_text),
            cooldown: add_text_box(
                ui,
                "rules_cooldown",
                geo.cooldown_box,
                &mut draft.cooldown_text,
            ),
            label: add_text_box(ui, "rules_label", geo.label_box, &mut draft.label),
            id: geo
                .id_box
                .map(|rect| add_text_box(ui, "rules_id", rect, &mut draft.id)),
        },
        None => return,
    };
    // The changed buffers commit (the slots mirror; the bad ones keep their
    // last-good value — the border flags them below).
    if edits.threshold.changed() {
        state.rules_editor.commit_threshold();
    }
    if edits.hold.changed() {
        state.rules_editor.commit_for();
    }
    if edits.cooldown.changed() {
        state.rules_editor.commit_cooldown();
    }
    let painter = ui.painter();
    paint_text_box_border(
        painter,
        geo.threshold_box,
        edits.threshold.has_focus(),
        !state.rules_editor.threshold_ok(),
    );
    paint_text_box_border(
        painter,
        geo.for_box,
        edits.hold.has_focus(),
        !state.rules_editor.for_ok(),
    );
    paint_text_box_border(
        painter,
        geo.cooldown_box,
        edits.cooldown.has_focus(),
        !state.rules_editor.cooldown_ok(),
    );
    paint_text_box_border(painter, geo.label_box, edits.label.has_focus(), false);
    if let (Some(rect), Some(resp)) = (geo.id_box, edits.id) {
        paint_text_box_border(painter, rect, resp.has_focus(), false);
    }
}

/// The readout's scope word (the fixed scope's ALL-CAPS spelling).
fn scope_word(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "GLOBAL",
        Scope::Disk => "DISK",
        Scope::Host => "HOST",
    }
}
