//! W3 hero-card unit tests: the Var 1 content-fit width (measured columns +
//! symmetric pads, clamped), the side-by-side geometry (crest block left,
//! right-aligned keys + left-aligned values right, both columns vertically
//! centered), the wide tracking and the headless paint guard. M6 adds the
//! Fastfetch `USER@HOSTNAME` identity line (hero_identity ladder + the
//! crest-column measurement) and the uniform 1.0px inside-border pin (the
//! pixel-snapped rect + `StrokeKind::Inside` / `#4D4D4D` headless capture).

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

/// The Var 1 chrome pins: the crest stays in the 88–92px band, the key
/// gutter is the crisp 18px the lock names, and the M6 perimeter is the
/// uniform 1.0px stroke.
#[test]
fn var1_chrome_pins() {
    assert!((88.0..=92.0).contains(&HERO_CREST));
    assert_eq!(HERO_VALUE_GAP, 18.0);
    assert_eq!(theme::VALUE_SIZE, 15.0);
    assert_eq!(HERO_BORDER, 1.0, "the uniform perimeter stays 1.0px");
}

/// M6: the Fastfetch identity line — `USER@HOSTNAME` in HUD caps when both
/// reads exist; the hostname alone when the user name is `None` (the task's
/// fallback); the user alone when the hostname is unreadable; `UNAVAILABLE`
/// when neither is. Blank/whitespace rungs degrade like missing ones and
/// values are trimmed — never a fabricated half.
#[test]
fn hero_identity_is_fastfetch_user_at_host() {
    let mut snap = ott_core::MockTelemetryProvider::new().system_info();
    // The mock: `ott` + `ott-demo` → the Fastfetch pair in HUD caps.
    assert_eq!(hero_identity(&snap), "OTT@OTT-DEMO");

    snap.username = Some("joshua".into());
    snap.hostname = Some("macbook".into());
    assert_eq!(hero_identity(&snap), "JOSHUA@MACBOOK");

    // Username `None` → the hostname fallback (the pre-M6 line).
    snap.username = None;
    assert_eq!(hero_identity(&snap), "MACBOOK");

    // Hostname unreadable + user readable → the user alone (honest read).
    snap.hostname = None;
    snap.username = Some("joshua".into());
    assert_eq!(hero_identity(&snap), "JOSHUA");

    // Neither read → the honest UNAVAILABLE (identity_title's fallback).
    snap.username = None;
    assert_eq!(hero_identity(&snap), "UNAVAILABLE");

    // Blank rungs degrade like missing ones; surrounding space is trimmed.
    snap.username = Some("  joshua ".into());
    snap.hostname = Some(" ".into());
    assert_eq!(hero_identity(&snap), "JOSHUA");
    snap.username = Some("".into());
    assert_eq!(hero_identity(&snap), "UNAVAILABLE");
}

/// M6: the crest column measures the full identity line — a `USER@HOSTNAME`
/// wider than the 90px crest widens `crest_col` to the tracked run, so the
/// content-fit card never clips or overflows the Fastfetch line; the mock's
/// real pair lands inside the plaque's inner width.
#[test]
fn identity_line_widens_the_crest_column_never_clipping() {
    let ctx = ctx();
    let rows = mock_rows();
    let font = theme::exo_bold(theme::LABEL_SIZE);
    let identity = "JOSHUA@MACBOOK-AIR.LOCAL";
    let cols = hero_columns(&ctx, &rows, identity);
    let tracked = tracked_width(&ctx, &font, identity);
    assert!(
        tracked > HERO_CREST,
        "the fixture identity must out-crest the emblem: {tracked}"
    );
    assert!(
        (cols.crest_col - tracked).abs() < 1e-3,
        "crest_col measures the identity line: {} vs {tracked}",
        cols.crest_col
    );
    // The mock's real identity: measured, and inside the plaque's inner width.
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let mock_identity = hero_identity(&snap);
    assert_eq!(mock_identity, "OTT@OTT-DEMO");
    let mock_cols = hero_columns(&ctx, &rows, &mock_identity);
    let card_w = hero_card_width(&mock_cols, 1280.0);
    assert!(
        HERO_PAD + mock_cols.crest_col <= card_w - HERO_PAD + 1e-3,
        "the identity column fits the plaque: {} vs {card_w}",
        mock_cols.crest_col
    );
}

/// M6: the pixel-snapped card rect — every edge rounds to a whole point (the
/// uniform-border contract), and snapping is idempotent.
#[test]
fn hero_card_rect_snaps_every_edge_to_whole_points() {
    let card = Rect::from_min_max(Pos2::new(10.3, 20.7), Pos2::new(509.6, 192.2));
    let snapped = hero_card_rect(card);
    assert_eq!(snapped.min, Pos2::new(10.0, 21.0));
    assert_eq!(snapped.max, Pos2::new(510.0, 192.0));
    assert_eq!(hero_card_rect(snapped), snapped, "snapping is idempotent");
}

/// M6 border pin: the headless frame carries the card fill + exactly one
/// perimeter stroke — 1.0px `theme::GUIDE_PRIMARY` (`#4D4D4D`) with
/// `StrokeKind::Inside` on the pixel-snapped rect (the uniform-border
/// contract: the old `StrokeKind::Middle` straddle read 1px on top and 2px
/// on the sides/bottom at fractional DPI).
#[test]
fn paint_hero_strokes_a_uniform_inside_border() {
    let ctx = ctx();
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let rows = super::super::sections::hero_rows(&snap);
    let card = Rect::from_min_size(Pos2::new(10.3, 20.7), Vec2::new(HERO_CARD_MAX_W, 172.0));
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| paint_hero(ui, card, &snap, &rows),
    );
    output.textures_delta.clear();

    let rects: Vec<&egui::epaint::RectShape> = output
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::epaint::Shape::Rect(r) => Some(r),
            _ => None,
        })
        .collect();
    // The fill: the raised #2B2B2B on the pixel-snapped rect.
    let snapped = hero_card_rect(card);
    let fill = rects
        .iter()
        .find(|r| r.fill == CARD_FILL)
        .expect("the card fill rect");
    assert_eq!(fill.rect, snapped, "the fill rides the snapped rect");
    // The border: exactly one 1.0px GUIDE_PRIMARY Inside stroke, same rect.
    let borders: Vec<&&egui::epaint::RectShape> = rects
        .iter()
        .filter(|r| {
            r.stroke.color == theme::GUIDE_PRIMARY
                && r.stroke.width == HERO_BORDER
                && r.stroke_kind == StrokeKind::Inside
        })
        .collect();
    assert_eq!(borders.len(), 1, "exactly one perimeter border");
    assert_eq!(
        borders[0].rect, snapped,
        "the border rides the snapped rect"
    );
    assert_eq!(
        borders[0].fill,
        Color32::TRANSPARENT,
        "the border is a stroke-only rect"
    );
}
