//! W3 SysInfo Var C refined — the centered neofetch-style hero card, in
//! the v0134 Badge 5 ("mirror print") grammar with the user's refinement:
//! *"05 with icon left and text arranged not centered. put it on a slightly
//! lighter bkg card & increase OS icon slightly"*.
//!
//! The top of the unified scroll: a sleek limited-width (~500px, clamped
//! cleanly on narrow viewports) card — a slightly lighter `#2C2C2C` monochrome
//! fill over the `#242424` canvas pinned by the C2 framing grammar's corner
//! brackets, **zero harsh outline** — holding the authentic monochrome OS
//! crest (~96px, vertically centered) in the left column, a clean vertical
//! hairline divider, and the right column's left-aligned neofetch stack:
//! bold `user@hostname`-style header over a hairline rule, then crisp
//! `KEY   VALUE` rows (keys and values both left-aligned on their columns —
//! never centered). Pure painter code — no interactivity.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke};
use ott_core::SystemInfoSnapshot;

use crate::{theme, widgets::framing, widgets::processes};

use super::label_node;
use super::os_icons::OsIcon;

/// Hero card maximum width (Badge 5's sleek plaque: ~480–510px band).
pub const HERO_CARD_MAX_W: f32 = 500.0;
/// Card inner padding (all four sides).
pub const HERO_PAD: f32 = 20.0;
/// OS crest size inside the card (the slightly-increased Badge 5 crest).
pub const HERO_CREST: f32 = 96.0;
/// Horizontal padding around the crest column.
pub const HERO_CREST_PAD: f32 = 16.0;
/// Gutter between the vertical divider and the right column.
pub const HERO_COL_GAP: f32 = 16.0;
/// Vertical pitch of the neofetch key/value rows.
pub const HERO_ROW_PITCH: f32 = 22.0;
/// Fixed key-column width — the neofetch alignment anchor.
pub const HERO_KEY_COL: f32 = 92.0;
/// Gutter between the key column and the value column.
pub const HERO_VALUE_GAP: f32 = 12.0;
/// Gap between the header text and its hairline rule.
pub const HERO_RULE_GAP: f32 = 6.0;
/// Gap between the rule and the first row's top edge.
pub const HERO_ROWS_LEAD: f32 = 8.0;

/// The card width for `available` px of content width: clamped to
/// [`HERO_CARD_MAX_W`] so narrow viewports shrink the card cleanly while
/// wide ones keep the sleek plaque's limited width.
pub fn hero_card_width(available: f32) -> f32 {
    available.clamp(0.0, HERO_CARD_MAX_W)
}

/// Pure side-by-side geometry of the hero card at `card_w` for `row_count`
/// neofetch rows, relative to the card's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroLayout {
    /// Card width / height.
    pub card_w: f32,
    pub card_h: f32,
    /// Crest center (vertically centered in the card) + the crest size.
    pub crest_center: Pos2,
    pub crest_size: f32,
    /// x of the vertical hairline divider between the two columns.
    pub divider_x: f32,
    /// `LEFT_CENTER` anchor of the bold header.
    pub header: Pos2,
    /// Pixel y of the header's hairline rule.
    pub rule_y: f32,
    /// `LEFT_CENTER` x of the neofetch key column.
    pub key_x: f32,
    /// `LEFT_CENTER` x of the value column (aligned, à la neofetch).
    pub value_x: f32,
    /// `LEFT_CENTER` y of the first row.
    pub first_row_cy: f32,
}

/// The layout math of [`paint_hero`] (pure, unit-tested).
pub fn hero_layout(card_w: f32, row_count: usize) -> HeroLayout {
    let crest_col = HERO_CREST + 2.0 * HERO_CREST_PAD;
    let right_x = HERO_PAD + crest_col + HERO_COL_GAP;
    let header_cy = HERO_PAD + theme::VALUE_SIZE / 2.0;
    let rule_y = HERO_PAD + theme::VALUE_SIZE + HERO_RULE_GAP;
    let first_cy = rule_y + 1.0 + HERO_ROWS_LEAD + HERO_ROW_PITCH / 2.0;
    let right_h = rule_y + 1.0 + HERO_ROWS_LEAD + row_count as f32 * HERO_ROW_PITCH;
    // The card is at least as tall as the crest column plus the padding.
    let card_h = (right_h + HERO_PAD).max(HERO_CREST + 2.0 * HERO_PAD);
    HeroLayout {
        card_w,
        card_h,
        crest_center: Pos2::new(HERO_PAD + crest_col / 2.0, card_h / 2.0),
        crest_size: HERO_CREST,
        divider_x: HERO_PAD + crest_col,
        header: Pos2::new(right_x, header_cy),
        rule_y,
        key_x: right_x,
        value_x: right_x + HERO_KEY_COL + HERO_VALUE_GAP,
        first_row_cy: first_cy,
    }
}

/// Paints the hero card filling `card`: the slightly lighter Badge 5 fill
/// pinned by the corner brackets (zero outline), the left-column OS crest,
/// the vertical hairline divider and the right-column neofetch stack
/// (header + rule + left-aligned key/value rows). Long strings ellipsize
/// into their column; every text reaches the semantic tree as a
/// `Role::Label` node.
pub fn paint_hero(
    ui: &mut egui::Ui,
    card: Rect,
    snap: &SystemInfoSnapshot,
    rows: &[(String, String)],
) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let layout = hero_layout(card.width(), rows.len());
    // Badge 5 framing: the raised `#2C2C2C` fill over the `#242424` canvas
    // pinned by the C2 corner brackets — no continuous border, no harsh
    // outline.
    painter.rect_filled(card, theme::RADIUS_SHARP, theme::CARD_RAISED);
    framing::paint_corner_brackets(painter, card);
    // Left column: the authentic monochrome crest, vertically centered.
    OsIcon::from_os_name(snap.os_name.as_deref().unwrap_or_default()).paint(
        painter,
        card.min + layout.crest_center.to_vec2(),
        layout.crest_size,
    );
    // Clean vertical hairline divider between the columns.
    painter.vline(
        card.min.x + layout.divider_x,
        (card.min.y + HERO_PAD)..=(card.max.y - HERO_PAD),
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    // Right column: bold header, hairline rule, aligned neofetch rows.
    let right_w = (card.max.x - HERO_PAD - layout.key_x).max(0.0);
    let header_font = theme::exo_bold(theme::VALUE_SIZE);
    let header = super::identity_title(snap);
    let header_shown = processes::truncate(ctx, &header_font, &header, right_w);
    label_node(ctx, &header_shown);
    painter.text(
        card.min + layout.header.to_vec2(),
        Align2::LEFT_CENTER,
        &header_shown,
        header_font,
        theme::PRIMARY,
    );
    painter.hline(
        (card.min.x + layout.key_x)..=(card.max.x - HERO_PAD),
        card.min.y + layout.rule_y,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    let key_font = theme::exo(theme::LABEL_SIZE);
    let value_font = theme::exo(theme::LABEL_SIZE);
    let value_w = (card.max.x - HERO_PAD - layout.value_x).max(0.0);
    for (i, (key, value)) in rows.iter().enumerate() {
        let cy = card.min.y + layout.first_row_cy + i as f32 * HERO_ROW_PITCH;
        label_node(ctx, key);
        painter.text(
            Pos2::new(card.min.x + layout.key_x, cy),
            Align2::LEFT_CENTER,
            key,
            key_font.clone(),
            theme::INK_SUB,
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
