//! W3 hero-card unit tests: the Var 1 content-fit width (measured columns +
//! symmetric pads, clamped), the side-by-side geometry (crest block left,
//! right-aligned keys + left-aligned values right, both columns vertically
//! centered), the wide tracking and the headless paint guard.

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::*;
use crate::theme;

/// A context carrying the real bundled Exo fonts, so the column measurements
/// match the production surface exactly.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

/// The mock machine's six hero rows (`OS` … `MEMORY`).
fn mock_rows() -> Vec<(String, String)> {
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    super::super::sections::hero_rows(&snap)
}

/// The Var 1 width clamp: the ideal width is exactly the measured columns +
/// gutters + the symmetric pads; wide viewports keep the content-fit plaque,
/// narrow ones shrink it cleanly (never wider than the available width).
#[test]
fn hero_card_width_fits_the_content_and_clamps() {
    let ctx = ctx();
    let rows = mock_rows();
    let cols = hero_columns(&ctx, &rows, "OTT-DEMO");
    let ideal = hero_card_width(&cols, 1280.0);
    let sum = 2.0 * HERO_PAD
        + cols.crest_col
        + HERO_COL_GAP
        + cols.key_col
        + HERO_VALUE_GAP
        + cols.value_col;
    assert!(
        (ideal - sum).abs() < 1e-3,
        "the plaque fits its content exactly: {ideal} vs {sum}"
    );
    assert!(ideal <= HERO_CARD_MAX_W, "the plaque stays sleek: {ideal}");
    assert!(
        ideal > 300.0,
        "the mock content fits a real plaque: {ideal}"
    );
    // Narrow viewports clamp cleanly; degenerate widths stay positive-safe.
    assert_eq!(hero_card_width(&cols, 300.0), 300.0);
    assert_eq!(hero_card_width(&cols, 0.0), 0.0);
}

/// The Var 1 side-by-side geometry: the crest block sits left of the key
/// gutter, the keys right-align to it, the values start one hard edge right
/// of the crisp 18px gutter, and both columns center vertically (the crest
/// above the card midline, its hostname below).
#[test]
fn hero_layout_is_var1_side_by_side() {
    let ctx = ctx();
    let rows = mock_rows();
    let cols = hero_columns(&ctx, &rows, "OTT-DEMO");
    let layout = hero_layout(hero_card_width(&cols, 1280.0), &cols, 6);
    // Column order: crest block → right-aligned keys → values.
    assert!(layout.crest_center.x < layout.key_right_x);
    assert!(layout.key_right_x < layout.value_x);
    assert!(layout.value_x < layout.card_w - HERO_PAD);
    // The crisp 18px gutter between the key edge and the value edge.
    assert!((layout.value_x - layout.key_right_x - HERO_VALUE_GAP).abs() < 1e-6);
    // Symmetric padding: the crest never crosses the left pad, and the value
    // column never crosses the right pad.
    assert!(layout.crest_center.x - layout.crest_size / 2.0 >= HERO_PAD - 1e-6);
    assert!(layout.hostname_center.x >= HERO_PAD);
    // Both columns vertically centered: the crest sits above the midline and
    // the hostname below it; the rows fit between the pads.
    assert!(layout.crest_center.y < layout.card_h / 2.0);
    assert!(layout.hostname_center.y > layout.crest_center.y);
    let last_cy = layout.first_row_cy + 5.0 * HERO_ROW_PITCH;
    assert!(last_cy + HERO_ROW_PITCH / 2.0 <= layout.card_h - HERO_PAD + 1e-6);
}

/// A degenerate narrow card still lays out without inverted geometry: the
/// column order (crest → keys → values) holds, the card stays positive and
/// the value column never starts past the right pad — the painter truncates
/// row text into whatever value width remains.
#[test]
fn hero_layout_survives_narrow_cards() {
    let ctx = ctx();
    let rows = mock_rows();
    let cols = hero_columns(&ctx, &rows, "OTT-DEMO");
    let layout = hero_layout(240.0, &cols, 6);
    assert!(layout.crest_center.x < layout.key_right_x);
    assert!(layout.key_right_x < layout.value_x);
    assert!(layout.value_x <= 240.0 - HERO_PAD + 1e-6);
    assert!(layout.card_h > 0.0);
    // A sane narrow viewport (600px content) keeps every column inside the
    // card's right pad.
    let narrow = hero_layout(600.0, &cols, 6);
    assert!(narrow.value_x < 600.0 - HERO_PAD);
}

/// The card height centers the taller column: six rows (132px) out-tall the
/// identity block (crest + gap + hostname line), while a single row leaves
/// the block in charge.
#[test]
fn card_height_centers_the_taller_column() {
    assert_eq!(
        hero_card_height(6),
        6.0 * HERO_ROW_PITCH + 2.0 * HERO_PAD,
        "the spec rows out-tall the identity block at six rows"
    );
    assert_eq!(
        hero_card_height(1),
        HERO_CREST + HERO_HOST_GAP + HERO_HOST_LINE + 2.0 * HERO_PAD,
        "one row: the identity block keeps the card tall"
    );
}

/// The hostname's wide tracking: every character pair gains
/// [`HERO_HOST_TRACK`] px over the plain run, so the tracked caps read
/// airy — the Var 1 identity grammar.
#[test]
fn tracked_hostname_widens_every_character_pair() {
    let ctx = ctx();
    let font = theme::exo_bold(theme::LABEL_SIZE);
    let plain = processes::measure(&ctx, font.clone(), "OTT-DEMO");
    let tracked = tracked_width(&ctx, &font, "OTT-DEMO");
    assert!(
        tracked > plain,
        "the tracking must breathe: {tracked} vs {plain}"
    );
    // The tracked run gains at least every one of the 7 character-pair gaps;
    // full-run kerning (sub-pixel on Exo caps) stays under the 2px slack.
    let diff = tracked - plain;
    assert!(
        (HERO_HOST_TRACK * 7.0..HERO_HOST_TRACK * 7.0 + 2.0).contains(&diff),
        "tracking + kerning delta out of band: {diff}"
    );
    // An empty run tracks to nothing.
    assert_eq!(tracked_width(&ctx, &font, ""), 0.0);
}

/// Headless paint guard: the card paints on the real-font context at the
/// plaque width and a narrow width without panicking (no wgpu, no widgets).
#[test]
fn paint_hero_is_panic_free_headless() {
    let ctx = ctx();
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

/// The Var 1 chrome pins: the crest stays in the 88–92px band and the key
/// gutter is the crisp 18px the lock names.
#[test]
fn var1_chrome_pins() {
    assert!((88.0..=92.0).contains(&HERO_CREST));
    assert_eq!(HERO_VALUE_GAP, 18.0);
    assert_eq!(theme::VALUE_SIZE, 15.0);
}
