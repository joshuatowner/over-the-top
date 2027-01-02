//! S2: the v4 control grammar — the sharp control painters the ledger and
//! the footer share: plain 0px text boxes (`#2B2B2B` fill, `#4D4D4D` idle /
//! `#FFFFFF` focused / `#c40606` invalid border), the equal-weight footer
//! buttons (RESET stroke + SAVE white-filled), the 4×4 dirty square and the
//! segmented-toggle option sets.
//!
//! Strict OTT monochrome discipline: `#c40606` appears ONLY as a validation
//! border (and, in the rules view, on CRIT dots); every corner stays
//! [`theme::RADIUS_SHARP`]; every face is Exo.

use eframe::egui::{self, Color32, Rect};

use ott_core::DetailWindowMode;

use crate::theme;

/// Input fill `#2B2B2B` (v4: every plain text box / control bed).
pub(super) const INPUT_FILL: Color32 = theme::GUIDE_TERTIARY;
/// Section-title ink `#E8E8E8` (v4: bold titles over the hairline).
pub(super) const TITLE_INK: Color32 = Color32::from_rgb(0xE8, 0xE8, 0xE8);
/// Input value size 11.5px (v4: crisp white values — one step above labels).
pub(super) const VALUE_SIZE: f32 = 11.5;
/// The `MS` unit suffix ink `#5C5C5C` (quiet, right edge of ms fields).
pub(super) const UNIT_INK: Color32 = theme::INK_DIM;

/// WINDOW MODE segments (v4 blueprint: `AUTO | INLINE | WINDOW` — the two
/// inline variants share the middle cell; clicking it toggles between them).
pub const MODE_OPTS: [&str; 3] = ["AUTO", "INLINE", "WINDOW"];
/// CLOCK FORMAT segments (v4 blueprint: `12H | 24H`).
pub const CLOCK_OPTS: [&str; 2] = ["12H", "24H"];

/// The active WINDOW MODE segment: Auto → 0, either inline variant → 1,
/// the native window → 2.
pub fn mode_segment(mode: DetailWindowMode) -> usize {
    match mode {
        DetailWindowMode::Auto => 0,
        DetailWindowMode::InlineModal | DetailWindowMode::InlineFull => 1,
        DetailWindowMode::NativeWindow => 2,
    }
}

/// S2: the frameless single-line `TextEdit` grammar — `.frame(false)` inside
/// the caller's own sharp box, Exo at [`VALUE_SIZE`], vertically centered.
/// Returns the widget's focus + change flags (the caller commits the typed
/// buffer and paints the focus/invalid border afterwards).
///
/// `id` must be a content-unique string (the config key / row label): the
/// child `Ui`'s id salts off it, and two DIFFERENT enums can hash the same
/// value for equal discriminants (`Field::Memory` ≡ `RowKind::Ping`) — an
/// enum-salted id would collide and egui would share the focus/cursor state
/// between the two text boxes.
pub(super) fn add_text_box(
    ui: &mut egui::Ui,
    id: &'static str,
    rect: Rect,
    value: &mut String,
) -> egui::Response {
    const INSET: f32 = 8.0;
    let inner = Rect::from_min_size(
        rect.min + egui::Vec2::new(INSET, 0.0),
        egui::Vec2::new((rect.width() - 2.0 * INSET).max(0.0), rect.height()),
    );
    let mut child = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique(("settings_text_box", id)),
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    // S2/Q5: inherit the host's viewport clip — egui clips interaction to
    // a `Ui`'s clip_rect, but a bare `Ui::new` defaults its clip to its own
    // max_rect. A row partially scrolled out under the pinned footer must
    // not claim hover/clicks outside the scroll viewport (the hidden row's
    // TextEdit would otherwise hijack the footer buttons' cursor).
    child.set_clip_rect(ui.clip_rect().intersect(inner));
    child.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE)
            .font(theme::exo(VALUE_SIZE))
            .align(egui::Align2::LEFT_CENTER)
            .min_size(inner.size())
            .desired_width(inner.width()),
    )
}

/// S2: the text box's crisp 1px border over the fill — `#FFFFFF` focused,
/// `#c40606` invalid (the only red in the form), `#4D4D4D` idle.
pub(super) fn paint_text_box_border(
    painter: &egui::Painter,
    rect: Rect,
    focused: bool,
    invalid: bool,
) {
    let border = if invalid {
        theme::ERROR
    } else if focused {
        theme::PRIMARY
    } else {
        theme::GUIDE_PRIMARY
    };
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Middle,
    );
}

/// S2: the input bed — the `#2B2B2B` fill painted UNDER the `TextEdit`'s
/// text (the caller paints it before adding the widget).
pub(super) fn paint_input_fill(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, theme::RADIUS_SHARP, INPUT_FILL);
}

/// S2: the 4×4 white dirty square left of a modified row's label.
pub(super) fn paint_dirty_square(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, theme::RADIUS_SHARP, theme::PRIMARY);
}

/// S2: the equal-weight footer button — SAVE white-filled with the dark
/// bold label (valid), RESET the `#4D4D4D` stroke with the white label; a
/// disabled SAVE dims to the stroke grammar (no fill, dim ink).
pub(super) fn paint_sharp_button(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    style: ButtonStyle,
    enabled: bool,
) {
    let (fill, stroke, ink, font) = match (style, enabled) {
        (ButtonStyle::Filled, true) => (
            Some(theme::PRIMARY),
            None,
            theme::BG,
            theme::exo_bold(theme::TAG_SIZE),
        ),
        (ButtonStyle::Filled, false) => (
            None,
            Some(theme::GUIDE_PRIMARY),
            theme::INK_DIM,
            theme::exo(theme::TAG_SIZE),
        ),
        (ButtonStyle::Stroke, _) => (
            None,
            Some(theme::GUIDE_PRIMARY),
            theme::PRIMARY,
            theme::exo(theme::TAG_SIZE),
        ),
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, theme::RADIUS_SHARP, fill);
    }
    if let Some(stroke) = stroke {
        painter.rect_stroke(
            rect,
            theme::RADIUS_SHARP,
            egui::Stroke::new(1.0, stroke),
            egui::StrokeKind::Middle,
        );
    }
    super::render::label_node(painter.ctx(), label);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
}

/// The footer button's two visual styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonStyle {
    /// White-filled (SAVE): the primary action.
    Filled,
    /// `#4D4D4D` stroke (RESET): the secondary action.
    Stroke,
}
