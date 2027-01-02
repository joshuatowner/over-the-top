//! P0.1 sharp HUD style primitives — the rectilinear building blocks every
//! v3 surface reuses: the `[A │ B]` segmented toggle (mode switcher), the
//! annunciator chip (status/readout frame), and the shared header-band slot
//! resolver so every modal's title/meta/actions line up pixel-for-pixel.
//!
//! Corner discipline ([`crate::theme::RADIUS_SHARP`] / [`crate::theme::RADIUS_MAX`]):
//! nothing here rounds past the 2px cap; toggles and panels stay dead sharp.
//! The rounded pill/card grammar from early v3 explorations (rx 3–13) is
//! retired — [`segmented_toggle`] is its sharp replacement.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::{theme, widgets::processes};

/// Annunciator chip height (R05/R08 reference grammar: 17–22px pills).
const CHIP_H: f32 = 18.0;
/// Chip side padding.
const CHIP_PAD_X: f32 = 8.0;
/// Sharp 4px LED square side — status indicators are drawn as vectors, never
/// font glyphs (Exo lacks `●○▲`, per the R08 findings).
const LED: f32 = 4.0;
/// Gap between the LED and the label.
const LED_GAP: f32 = 6.0;

// ── Segmented toggle `[A │ B]` ────────────────────────────────────────────

/// One frame of a [`segmented_toggle`]: which cell the pointer is over and
/// (if any) which cell was clicked. Callers own the selection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToggleResponse {
    /// Cell under the pointer this frame, if any.
    pub hovered: Option<usize>,
    /// Cell clicked this frame, if any.
    pub clicked: Option<usize>,
}

/// Pure hit-test: the cell index under `x` within `rect` split into `n`
/// equal-width cells. Out-of-range pointers saturate into the edge cells and
/// `n == 0` degenerates to cell 0 (defensive, never panics).
fn cell_index_at(rect: Rect, x: f32, n: usize) -> usize {
    let n = n.max(1);
    let cell_w = rect.width() / n as f32;
    // Float→int `as` saturates: negative offsets clamp to cell 0.
    let idx = ((x - rect.min.x) / cell_w).floor() as usize;
    idx.min(n - 1)
}

/// Paints the rectilinear `[A │ B]` segmented toggle (the v3 mode switcher,
/// R05 grammar) in `rect`: 1px `#5C5C5C` frame, dead-sharp corners, the
/// active cell inverted to white with a `#242424` bold label, inactive
/// labels in `#9A9A9A`, and a quiet hover wash on inactive cells.
///
/// One click-sense region covers the whole toggle; the cell under the
/// pointer is resolved by x position ([`cell_index_at`]), so hit-testing
/// stays exact where cells butt against each other. `options` are the cell
/// labels (callers pass upper-case micro-caps); `active` selects the
/// inverted cell (out-of-range paints no active cell).
pub fn segmented_toggle(
    ui: &mut egui::Ui,
    rect: Rect,
    options: &[&str],
    active: usize,
) -> ToggleResponse {
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let mut out = ToggleResponse::default();
    if options.is_empty() {
        return out;
    }
    // Hit area and paint share the allocated (pixel-rounded) rect. The
    // pointer position during interaction: egui reports it while the widget
    // is pressed/clicked (`interact_pointer_pos`); plain hover resolves
    // through `hover_pos` (with egui's documented one-frame lag).
    let area = resp.rect;
    let pointer = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
    if let Some(pointer) = pointer {
        out.hovered = Some(cell_index_at(area, pointer.x, options.len()));
        if resp.clicked() {
            out.clicked = out.hovered;
        }
    }
    paint_toggle(ui.painter(), area, options, active, out.hovered);
    out
}

/// Paints the toggle frame, cell fills/dividers and labels (R05 grammar).
fn paint_toggle(
    painter: &egui::Painter,
    rect: Rect,
    options: &[&str],
    active: usize,
    hovered: Option<usize>,
) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::INK_DIM),
        StrokeKind::Middle,
    );
    let n = options.len();
    let cell_w = rect.width() / n as f32;
    let label_font = theme::exo(theme::TAG_SIZE);
    let active_font = theme::exo_bold(theme::TAG_SIZE);
    for (i, label) in options.iter().copied().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(rect.min.x + i as f32 * cell_w, rect.min.y),
            Vec2::new(cell_w, rect.height()),
        );
        if i == active {
            painter.rect_filled(cell, theme::RADIUS_SHARP, theme::PRIMARY);
        } else if hovered == Some(i) {
            // Quiet hover wash on the inactive cell — the only affordance.
            painter.rect_filled(cell, theme::RADIUS_SHARP, processes::over(theme::BG, 0.1));
        }
        if i > 0 {
            // The `│` divider between cells.
            painter.vline(
                cell.min.x,
                cell.min.y..=cell.max.y,
                Stroke::new(1.0, theme::INK_DIM),
            );
        }
        let (font, ink) = if i == active {
            (active_font.clone(), theme::BG)
        } else {
            (label_font.clone(), theme::INK_SUB)
        };
        // T4: the painter-only cell labels reach the semantic tree so the
        // snapshot grammar can assert them (id salted by the cell's own
        // rect so two toggles never collide).
        // (f32 is not `Hash`; the bit patterns keep the id stable.)
        let cell_id = egui::Id::unique((
            "segmented_cell",
            cell.min.x.to_bits(),
            cell.min.y.to_bits(),
            i,
        ));
        painter.ctx().accesskit_node_builder(cell_id, |node| {
            node.set_role(egui::accesskit::Role::Label);
            node.set_label(label);
        });
        painter.text(cell.center(), Align2::CENTER_CENTER, label, font, ink);
    }
}

// ── Annunciator chip ──────────────────────────────────────────────────────

/// Ink treatment for an [`annunciator_chip`]: the three annunciator states
/// the v3 grammar allows. `#c40606` fires *only* on [`ChipTone::Critical`]
/// (firing / ≥90% / low-battery) — never as decoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChipTone {
    /// Dim chrome (`#4D4D4D` frame, `#5C5C5C` ink): dormant/off states,
    /// mode captions, footnotes.
    #[default]
    Quiet,
    /// Live/OK (`#5C5C5C` frame, white ink + white LED): completed,
    /// connected, counted states.
    Live,
    /// Critical (`#c40606` frame + LED, white ink): the only red.
    Critical,
}

impl ChipTone {
    /// Frame stroke color.
    fn frame(self) -> Color32 {
        match self {
            ChipTone::Quiet => theme::GUIDE_PRIMARY,
            ChipTone::Live => theme::INK_DIM,
            ChipTone::Critical => theme::ERROR,
        }
    }
    /// Label ink color.
    fn ink(self) -> Color32 {
        match self {
            ChipTone::Quiet => theme::INK_DIM,
            ChipTone::Live | ChipTone::Critical => theme::INK_PRIMARY,
        }
    }
    /// LED square ink: the label ink, except [`ChipTone::Critical`] — its
    /// LED is red like the frame (the firing / low-battery annunciator
    /// convention; the r2 `12% LOW` chip carries the red dot).
    fn led(self) -> Color32 {
        match self {
            ChipTone::Critical => theme::ERROR,
            other => other.ink(),
        }
    }
}

/// Pure chip layout: the rect an [`annunciator_chip`] occupies for `label`
/// anchored at `top_left`. Shared by the painter and callers laying out
/// chip rows (measure-then-paint).
pub fn chip_rect(ctx: &egui::Context, top_left: Pos2, label: &str, led: bool) -> Rect {
    let text_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), label);
    let led_w = if led { LED + LED_GAP } else { 0.0 };
    let w = CHIP_PAD_X * 2.0 + led_w + text_w;
    Rect::from_min_size(top_left, Vec2::new(w, CHIP_H))
}

/// Pure painter seam of [`annunciator_chip`]: paints the chip body (1px
/// frame at [`theme::RADIUS_MAX`], optional sharp 4px LED square,
/// upper-case micro-caps label) into an already-resolved `rect` with no
/// interactivity — for painter-only surfaces (the BA3 battery header,
/// dashboard chips) that share the P0.1 chip grammar without a click sense.
pub fn paint_annunciator_chip(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    tone: ChipTone,
    led: bool,
) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_MAX,
        Stroke::new(1.0, tone.frame()),
        StrokeKind::Middle,
    );
    let ink = tone.ink();
    let mut text_x = rect.min.x + CHIP_PAD_X;
    if led {
        let cy = rect.center().y;
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.min.x + CHIP_PAD_X, cy - LED / 2.0),
                Vec2::splat(LED),
            ),
            theme::RADIUS_SHARP,
            tone.led(),
        );
        text_x += LED + LED_GAP;
    }
    painter.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::exo(theme::MICRO_SIZE),
        ink,
    );
}

/// Paints a sharp annunciator chip anchored at `top_left` (its top-left
/// corner): 1px frame at [`theme::RADIUS_MAX`], an optional sharp 4px LED
/// square, and an upper-case micro-caps label. Returns the chip's response
/// (rect = the painted chip) so callers can wire clicks (filter pills, rule
/// toggles) and add their own hover cursor.
pub fn annunciator_chip(
    ui: &mut egui::Ui,
    top_left: Pos2,
    label: &str,
    tone: ChipTone,
    led: bool,
) -> egui::Response {
    let rect = chip_rect(ui.ctx(), top_left, label, led);
    let resp = ui.allocate_rect(rect, Sense::click());
    paint_annunciator_chip(ui.painter(), rect, label, tone, led);
    resp
}

// ── Header-band slots ─────────────────────────────────────────────────────

/// The three chrome slots of the shared detail-shell header band, resolved
/// for one frame: every v3 surface (file-usage mode toggle, disk hero,
/// network pop-out, sysinfo split-header extras) lines its title, meta and
/// right-side actions up through these rects so modals stack consistently.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderSlots {
    /// Y of the shared header centerline — the ✕/title row (the shell
    /// header's text baseline).
    pub cy: f32,
    /// Bold title slot (left): from the panel's PAD inset to the meta slot.
    pub title: Rect,
    /// Secondary meta slot: right-aligned text between title and actions.
    pub meta: Rect,
    /// Actions slot: right-anchored zone for toggles/chips, immediately
    /// left of the F1 expand button + ✕ cluster.
    pub actions: Rect,
}

/// Resolve the header band slots for `panel` (the painted surface rect),
/// reserving `actions_width` for right-side chrome. Band height is the
/// shared [`super::HEADER_H`] (PAD + title line + pad); the actions slot
/// sits left of the F1 expand/restore button and the ✕ button (S1 chrome —
/// NC10 retired the header's `ESC` hint, so the right cluster is just
/// ✕ + gap + expand). Degenerate panels clamp instead of inverting.
pub fn header_slots(panel: Rect, actions_width: f32) -> HeaderSlots {
    let left = panel.min.x + super::PAD;
    // ✕ + gap + expand button + gap (F1 right cluster).
    let right = (panel.max.x
        - super::PAD
        - super::CLOSE
        - super::CLOSE_GAP
        - super::EXPAND
        - super::CLOSE_GAP)
        .max(left);
    let actions_left = (right - actions_width.max(0.0)).max(left);
    let meta_right = (actions_left - super::CLOSE_GAP).max(left);
    let band = Rect::from_min_max(
        Pos2::new(panel.min.x, panel.min.y),
        Pos2::new(panel.max.x, panel.min.y + super::HEADER_H),
    );
    let title = Rect::from_min_max(
        Pos2::new(left, band.min.y),
        Pos2::new(meta_right, band.max.y),
    );
    let meta = Rect::from_min_max(
        Pos2::new(meta_right, band.min.y),
        Pos2::new(actions_left, band.max.y),
    );
    let actions = Rect::from_min_max(
        Pos2::new(actions_left, band.min.y),
        Pos2::new(right, band.max.y),
    );
    HeaderSlots {
        cy: panel.min.y + super::PAD + super::TEXT_H / 2.0,
        title,
        meta,
        actions,
    }
}

// ── Shared ✕/⛶ chrome-button grammar (NC10) ────────────────────────────────
// The detail surfaces' close (✕) and expand/restore (⛶) buttons are ONE
// grammar: identical visual span, stroke weight, ink tier, hit rect and
// hover wash. Every constant below is the single source of truth — the two
// glyph painters and both `paint_close` call sites derive from it, so the
// buttons cannot drift apart.

/// NC10: side of the shared close/expand button hit rect — both glyphs
/// reserve the identical 24×24 square in every detail surface.
pub const BTN_HIT: f32 = 24.0;
/// NC10: half-span of the shared glyph band — the ✕'s crossing strokes and
/// the ⛶'s corner brackets both occupy the identical 12.0 px square about
/// the button centre (FUP4: the brackets straddle the ✕'s stroke band).
pub(super) const BTN_SPAN: f32 = 6.0;
/// NC10: stroke weight shared by both glyphs.
pub(super) const BTN_STROKE_W: f32 = 1.5;
/// FUP4: arm length of each corner bracket — crisp, uncramped corners.
const EXPAND_ARM: f32 = 4.0;

/// NC10: the shared ink tier — [`theme::INK_SUB`] at rest, lifting to
/// [`theme::PRIMARY`] on hover. The ✕ close and the ⛶ expand never diverge.
fn btn_ink(hovered: bool) -> Color32 {
    if hovered {
        theme::PRIMARY
    } else {
        theme::INK_SUB
    }
}

/// NC10: the ✕ close glyph — two crossing strokes (font-glyph independent)
/// at the shared grammar: 12.0 px span, 1.5 px stroke, [`theme::INK_SUB`]
/// idle / [`theme::PRIMARY`] hover. Painted unframed inside the button's
/// hit rect; the hover wash is the caller's (identical to the expand
/// button's).
pub fn paint_close_icon(painter: &egui::Painter, rect: Rect, hovered: bool) {
    let c = rect.center();
    let stroke = Stroke::new(BTN_STROKE_W, btn_ink(hovered));
    let d = BTN_SPAN;
    painter.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    painter.line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
}

/// FUP4: the expand/restore glyph matched to the ✕ close grammar — clean
/// 4-corner brackets at the shared 1.5px stroke weight spanning 12.0 px:
/// OUTWARD corner brackets when collapsed (the maximize ⛶ corners), elbows
/// pulled INWARD toward the centre when expanded (compress/restore). Idle
/// ink is [`theme::INK_SUB`], lifting to [`theme::PRIMARY`] on hover — the
/// ✕'s ink tier. Monochrome chrome, never an accent. Painted unframed
/// inside an already-resolved hit rect (the hover wash is the caller's).
pub fn paint_expand_icon(painter: &egui::Painter, rect: Rect, expanded: bool, hovered: bool) {
    let c = rect.center();
    let stroke = Stroke::new(BTN_STROKE_W, btn_ink(hovered));
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            // Collapsed: the elbow sits on the outer corner and the arms run
            // inward along the square's edges. Expanded: the elbow pulls one
            // arm-length inward toward the centre and the arms reach back out
            // to the corners.
            let (elbow, ax, ay) = if expanded {
                (
                    c + Vec2::new(sx * (BTN_SPAN - EXPAND_ARM), sy * (BTN_SPAN - EXPAND_ARM)),
                    sx * EXPAND_ARM,
                    sy * EXPAND_ARM,
                )
            } else {
                (
                    c + Vec2::new(sx * BTN_SPAN, sy * BTN_SPAN),
                    -sx * EXPAND_ARM,
                    -sy * EXPAND_ARM,
                )
            };
            painter.line_segment([elbow, elbow + Vec2::new(ax, 0.0)], stroke);
            painter.line_segment([elbow, elbow + Vec2::new(0.0, ay)], stroke);
        }
    }
}

#[cfg(test)]
mod tests;
