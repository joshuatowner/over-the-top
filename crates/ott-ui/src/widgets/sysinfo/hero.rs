//! W3 SysInfo **Var 1** (locked Item B) — the clean hairline hero card,
//! per `refactor/research/v0134_ux/sysinfo_opt2_riffs/var_1_right_aligned_keys`
//! and the user's lock: *"I definitely prefer 1 over 2 … let's be careful on
//! spacing and black space to make sure it looks consistent padding."*
//!
//! The top of the unified scroll: a content-fit card (`#2B2B2B` raised fill
//! closed by an ultra-subtle `1 px #363636` hairline perimeter — **zero**
//! corner brackets, crosshairs or internal dividers) holding the left
//! identity column (the monochrome OS crest, ~90 px, with the wide-tracked
//! machine hostname centered cleanly below it) and the right spec column
//! (**bold ALL-CAPS keys right-aligned** to a crisp `18 px` gutter next to
//! crisp white left-aligned values). The width is measured around the real
//! content (symmetric outer padding, balanced crest↔key breathing room —
//! zero lopsided dead black space), clamped to ~500 px and to narrow
//! viewports. Pure painter code — no interactivity.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke};
use ott_core::SystemInfoSnapshot;

use crate::{theme, widgets::processes};

use super::label_node;
use super::os_icons::OsIcon;

/// The Var 1 raised fill `#2B2B2B` — the hairline plaque's slightly-lighter
/// monochrome surface over the `#242424` canvas.
const CARD_FILL: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
/// The ultra-subtle `#363636` hairline perimeter (1px, zero brackets).
const CARD_HAIRLINE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);

/// Hero card maximum width (the Var 1 plaque band: ~464–500px, clamped on
/// narrow viewports).
pub const HERO_CARD_MAX_W: f32 = 500.0;
/// Symmetric card inner padding — equal on all four sides (the Var 1
/// consistent-padding rule).
pub const HERO_PAD: f32 = 20.0;
/// OS crest size inside the card (the Var 1 88–92px band).
pub const HERO_CREST: f32 = 90.0;
/// Gap between the crest's bottom edge and the hostname line.
pub const HERO_HOST_GAP: f32 = 12.0;
/// Line box of the hostname caps (12px bold).
pub const HERO_HOST_LINE: f32 = 14.0;
/// Extra tracking between hostname characters (the wide-tracked caps).
pub const HERO_HOST_TRACK: f32 = 2.0;
/// Breathing gutter between the crest block and the right-aligned key column.
pub const HERO_COL_GAP: f32 = 28.0;
/// Vertical pitch of the spec rows.
pub const HERO_ROW_PITCH: f32 = 22.0;
/// The crisp gutter between the right-aligned keys and the left-aligned values.
pub const HERO_VALUE_GAP: f32 = 18.0;

/// The Var 1 columns measured from the real content (fonts included).
#[derive(Debug, Clone, PartialEq)]
pub struct HeroColumns {
    /// Crest column: max(crest, tracked hostname width).
    pub crest_col: f32,
    /// Key column: the widest bold key.
    pub key_col: f32,
    /// Value column: the widest value.
    pub value_col: f32,
}

/// Measure the three hero columns from the actual rows + hostname with
/// `ctx`'s fonts — the content-fit width source.
pub fn hero_columns(ctx: &egui::Context, rows: &[(String, String)], hostname: &str) -> HeroColumns {
    let key_font = theme::exo_bold(theme::LABEL_SIZE);
    let value_font = theme::exo(theme::LABEL_SIZE);
    let key_col = rows
        .iter()
        .map(|(key, _)| processes::measure(ctx, key_font.clone(), key))
        .fold(0.0, f32::max);
    let value_col = rows
        .iter()
        .map(|(_, value)| processes::measure(ctx, value_font.clone(), value))
        .fold(0.0, f32::max);
    let crest_col = HERO_CREST.max(tracked_width(
        ctx,
        &theme::exo_bold(theme::LABEL_SIZE),
        hostname,
    ));
    HeroColumns {
        crest_col,
        key_col,
        value_col,
    }
}

/// The content-fit card width for `available` px: symmetric [`HERO_PAD`]
/// around the measured columns + gutters, clamped to [`HERO_CARD_MAX_W`] so
/// narrow viewports shrink the card cleanly while wide ones keep the sleek
/// plaque's limited width around its actual content.
pub fn hero_card_width(cols: &HeroColumns, available: f32) -> f32 {
    let ideal = 2.0 * HERO_PAD
        + cols.crest_col
        + HERO_COL_GAP
        + cols.key_col
        + HERO_VALUE_GAP
        + cols.value_col;
    ideal.min(available).clamp(0.0, HERO_CARD_MAX_W)
}

/// The card height for `row_count` spec rows — width-independent (the two
/// columns sit side by side; narrow viewports truncate, never wrap), so the
/// modal's content fit never needs the measured width.
pub fn hero_card_height(row_count: usize) -> f32 {
    let rows_h = row_count as f32 * HERO_ROW_PITCH;
    let block_h = HERO_CREST + HERO_HOST_GAP + HERO_HOST_LINE;
    rows_h.max(block_h) + 2.0 * HERO_PAD
}

/// Pure side-by-side geometry of the hero card at `card_w` for the measured
/// `cols` and `row_count` rows, relative to the card's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroLayout {
    /// Card width / height.
    pub card_w: f32,
    pub card_h: f32,
    /// Crest center (the identity block's top element) + the crest size.
    pub crest_center: Pos2,
    pub crest_size: f32,
    /// `CENTER_CENTER` of the wide-tracked hostname below the crest.
    pub hostname_center: Pos2,
    /// x the bold keys RIGHT-align to (the crisp gutter edge).
    pub key_right_x: f32,
    /// `LEFT_CENTER` x of the value column (one hard left edge).
    pub value_x: f32,
    /// Row centers y: the first row, then [`HERO_ROW_PITCH`] apart.
    pub first_row_cy: f32,
}

/// The layout math of [`paint_hero`] (pure, unit-tested): the identity block
/// (crest + hostname) and the spec rows each center vertically in the card,
/// the value column starts one hard left edge right of the 18px gutter, and
/// the crest block centers inside its measured column — every pad symmetric.
pub fn hero_layout(card_w: f32, cols: &HeroColumns, row_count: usize) -> HeroLayout {
    let card_h = hero_card_height(row_count);
    // The value column's hard left edge; on a clamped narrow card it stops
    // at the right pad and the painter truncates the values into what's left.
    let value_x = (HERO_PAD + cols.crest_col + HERO_COL_GAP + cols.key_col + HERO_VALUE_GAP)
        .min(card_w - HERO_PAD);
    let rows_h = row_count as f32 * HERO_ROW_PITCH;
    let block_h = HERO_CREST + HERO_HOST_GAP + HERO_HOST_LINE;
    let block_top = (card_h - block_h) / 2.0;
    HeroLayout {
        card_w,
        card_h,
        crest_center: Pos2::new(
            HERO_PAD + cols.crest_col / 2.0,
            block_top + HERO_CREST / 2.0,
        ),
        crest_size: HERO_CREST,
        hostname_center: Pos2::new(
            HERO_PAD + cols.crest_col / 2.0,
            block_top + HERO_CREST + HERO_HOST_GAP + HERO_HOST_LINE / 2.0,
        ),
        key_right_x: value_x - HERO_VALUE_GAP,
        value_x,
        first_row_cy: (card_h - rows_h) / 2.0 + HERO_ROW_PITCH / 2.0,
    }
}

/// Width of `text` drawn with [`HERO_HOST_TRACK`] px of extra tracking
/// between every character pair (the wide-tracked hostname caps).
fn tracked_width(ctx: &egui::Context, font: &FontId, text: &str) -> f32 {
    let count = text.chars().count();
    if count == 0 {
        return 0.0;
    }
    let advances: f32 = text
        .chars()
        .map(|c| processes::measure(ctx, font.clone(), &c.to_string()))
        .sum();
    advances + HERO_HOST_TRACK * (count as f32 - 1.0)
}

/// Paints `text` centered on `center` with [`HERO_HOST_TRACK`] px of wide
/// tracking between characters.
fn paint_tracked(painter: &egui::Painter, center: Pos2, text: &str, font: &FontId, color: Color32) {
    let ctx = painter.ctx();
    let mut x = center.x - tracked_width(ctx, font, text) / 2.0;
    for c in text.chars() {
        let glyph = c.to_string();
        painter.text(
            Pos2::new(x, center.y),
            Align2::LEFT_CENTER,
            &glyph,
            font.clone(),
            color,
        );
        x += processes::measure(ctx, font.clone(), &glyph) + HERO_HOST_TRACK;
    }
}

/// Paints the hero card filling `card`: the `#2B2B2B` raised fill closed by
/// the ultra-subtle `#363636` hairline perimeter (zero brackets, zero
/// dividers), the left-column crest over its wide-tracked hostname, and the
/// right column's right-aligned bold keys / left-aligned white values. Long
/// strings ellipsize into their column; every text reaches the semantic tree
/// as a `Role::Label` node.
pub fn paint_hero(
    ui: &mut egui::Ui,
    card: Rect,
    snap: &SystemInfoSnapshot,
    rows: &[(String, String)],
) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let hostname = super::identity_title(snap);
    let cols = hero_columns(ctx, rows, &hostname);
    let layout = hero_layout(card.width(), &cols, rows.len());
    // Var 1 framing: the raised `#2B2B2B` fill over the `#242424` canvas
    // closed by the ultra-subtle 1px `#363636` hairline perimeter — no
    // corner brackets, no crosshairs, no internal dividers.
    painter.rect_filled(card, theme::RADIUS_SHARP, CARD_FILL);
    painter.rect_stroke(
        card,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, CARD_HAIRLINE),
        egui::StrokeKind::Middle,
    );
    // Left identity column: the authentic monochrome crest centered over
    // the wide-tracked hostname caps, the block vertically centered.
    OsIcon::from_os_name(snap.os_name.as_deref().unwrap_or_default()).paint(
        painter,
        card.min + layout.crest_center.to_vec2(),
        layout.crest_size,
    );
    let host_font = theme::exo_bold(theme::LABEL_SIZE);
    label_node(ctx, &hostname);
    paint_tracked(
        painter,
        card.min + layout.hostname_center.to_vec2(),
        &hostname,
        &host_font,
        theme::PRIMARY,
    );
    // Right spec column: bold ALL-CAPS keys right-aligned to the crisp
    // 18px gutter, crisp white values left-aligned on their hard edge.
    let key_font = theme::exo_bold(theme::LABEL_SIZE);
    let value_font = theme::exo(theme::LABEL_SIZE);
    let key_w = (layout.key_right_x - HERO_PAD - cols.crest_col - HERO_COL_GAP).max(0.0);
    let value_w = (layout.card_w - HERO_PAD - layout.value_x).max(0.0);
    for (i, (key, value)) in rows.iter().enumerate() {
        let cy = card.min.y + layout.first_row_cy + i as f32 * HERO_ROW_PITCH;
        let key_shown = processes::truncate(ctx, &key_font, key, key_w);
        label_node(ctx, &key_shown);
        painter.text(
            Pos2::new(card.min.x + layout.key_right_x, cy),
            Align2::RIGHT_CENTER,
            &key_shown,
            key_font.clone(),
            theme::PRIMARY,
        );
        let value_shown = processes::truncate(ctx, &value_font, value, value_w);
        label_node(ctx, &value_shown);
        painter.text(
            Pos2::new(card.min.x + layout.value_x, cy),
            Align2::LEFT_CENTER,
            &value_shown,
            value_font.clone(),
            theme::PRIMARY,
        );
    }
}

#[cfg(test)]
#[path = "hero/tests.rs"]
mod tests;
