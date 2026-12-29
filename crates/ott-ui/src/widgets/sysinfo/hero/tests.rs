//! W3 hero-card unit tests: the sleek Badge 5 width clamp, the neofetch
//! side-by-side geometry and the headless paint guard.

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::*;
use crate::theme;

/// The width clamp: wide viewports keep the sleek ~500px Badge 5 plaque,
/// narrow ones shrink the card cleanly (never wider than the available
/// width).
#[test]
fn hero_card_width_clamps_to_the_plaque() {
    assert_eq!(hero_card_width(1280.0), HERO_CARD_MAX_W);
    assert_eq!(hero_card_width(640.0), HERO_CARD_MAX_W);
    assert_eq!(hero_card_width(500.0), 500.0);
    assert_eq!(hero_card_width(0.0), 0.0);
}

/// The neofetch side-by-side geometry: the crest column sits left of the
/// divider, the right column right of it, the value column right of the key
/// column, and the crest is vertically centered in the card.
#[test]
fn hero_layout_is_side_by_side_with_centered_crest() {
    let layout = hero_layout(HERO_CARD_MAX_W, 6);
    // Left column: pad → divider; crest centered inside it.
    assert!(layout.divider_x > HERO_PAD);
    assert!(layout.crest_center.x < layout.divider_x);
    assert!(layout.header.x > layout.divider_x);
    // The value column aligns right of the key column (neofetch rows).
    assert!(layout.value_x > layout.key_x);
    assert!(layout.value_x < HERO_CARD_MAX_W - HERO_PAD);
    // Crest vertically centered; the card is never shorter than the crest.
    assert!((layout.crest_center.y - layout.card_h / 2.0).abs() < 1e-6);
    assert!(layout.card_h >= HERO_CREST + 2.0 * HERO_PAD);
    // Rows sit below the rule with the pinned pitch.
    assert!(layout.first_row_cy > layout.rule_y);
    let last_cy = layout.first_row_cy + 5.0 * HERO_ROW_PITCH;
    assert!(last_cy + HERO_ROW_PITCH / 2.0 <= layout.card_h - HERO_PAD + 1e-6);
}

/// A degenerate narrow card still lays out without inverted geometry: the
/// column order (divider → key → value) holds and the card stays positive —
/// the painter truncates row text into whatever value width remains.
#[test]
fn hero_layout_survives_narrow_cards() {
    let layout = hero_layout(240.0, 6);
    assert!(layout.divider_x < layout.key_x);
    assert!(layout.key_x < layout.value_x);
    assert!(layout.card_h > 0.0);
    // A sane narrow viewport (600px content → 600px card) keeps every
    // column inside the card's right pad.
    let narrow = hero_layout(600.0, 6);
    assert!(narrow.value_x < 600.0 - HERO_PAD);
}

/// Headless paint guard: the card paints on a bare egui context at the
/// plaque width and a narrow width without panicking (no wgpu, no widgets).
#[test]
fn paint_hero_is_panic_free_headless() {
    let ctx = egui::Context::default();
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let rows = super::super::sections::hero_rows(&snap);
    for width in [HERO_CARD_MAX_W, 320.0] {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 400.0));
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("hero_render"),
            egui::UiBuilder::new().max_rect(rect),
        );
        paint_hero(&mut ui, rect, &snap, &rows);
    }
}

/// The crest size stays inside the slightly-increased Badge 5 crest band
/// (92–96px, the user's "increase OS icon slightly").
#[test]
fn crest_size_is_in_the_badge5_band() {
    assert!((92.0..=96.0).contains(&HERO_CREST));
    assert_eq!(theme::VALUE_SIZE, 15.0);
}
