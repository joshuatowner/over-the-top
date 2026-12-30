//! W3 hero-card unit tests: the Var 1 content-fit width (measured columns +
//! symmetric pads, clamped), the side-by-side geometry (crest block left,
//! right-aligned keys + left-aligned values right), and the headless paint
//! guard. DF11/OPT 1 replaces the under-crest identity line with the
//! Fastfetch top banner: the crest column is the crest alone, the right
//! column leads with the inked `user@host` banner over its 1px hairline, and
//! the banner run widens the card when the row pair is narrower than it.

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
/// gutters + the symmetric pads — the right column carries the WIDER of the
/// banner run and the key↔value pair (DF11/OPT 1); wide viewports keep the
/// content-fit plaque, narrow ones shrink it cleanly.
#[test]
fn hero_card_width_fits_the_content_and_clamps() {
    let ctx = ctx();
    let rows = mock_rows();
    let banner = super::hero_banner(&ott_core::MockTelemetryProvider::new().system_info());
    let cols = hero_columns(&ctx, &rows, &banner);
    let ideal = hero_card_width(&cols, 1280.0);
    let sum = 2.0 * HERO_PAD
        + cols.crest_col
        + HERO_COL_GAP
        + (cols.key_col + HERO_VALUE_GAP + cols.value_col).max(cols.banner_col);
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

/// DF11/OPT 1: the banner run widens the right column when it out-measures
/// the key↔value pair, and the crest column stays the crest alone (the
/// identity line no longer widens it).
#[test]
fn the_banner_run_widens_the_card_the_crest_stays_alone() {
    let wide = HeroColumns {
        crest_col: HERO_CREST,
        key_col: 50.0,
        value_col: 100.0,
        banner_col: 300.0,
    };
    assert_eq!(
        hero_card_width(&wide, 1280.0),
        2.0 * HERO_PAD + HERO_CREST + HERO_COL_GAP + 300.0,
        "the banner run owns the right column when wider"
    );
    let narrow = HeroColumns {
        crest_col: HERO_CREST,
        key_col: 50.0,
        value_col: 100.0,
        banner_col: 100.0,
    };
    assert_eq!(
        hero_card_width(&narrow, 1280.0),
        2.0 * HERO_PAD + HERO_CREST + HERO_COL_GAP + 50.0 + HERO_VALUE_GAP + 100.0,
        "the key↔value pair owns it when the banner is shorter"
    );
    // Measured: the crest column is the crest alone, whatever the banner.
    let ctx = ctx();
    let rows = mock_rows();
    let banner = super::hero_banner(&ott_core::MockTelemetryProvider::new().system_info());
    let cols = hero_columns(&ctx, &rows, &banner);
    assert_eq!(cols.crest_col, HERO_CREST);
    let expected: f32 = banner
        .iter()
        .map(|s| {
            let font = if s.dim {
                theme::exo(theme::VALUE_SIZE)
            } else {
                theme::exo_medium(theme::VALUE_SIZE)
            };
            processes::measure(&ctx, font, &s.text)
        })
        .sum();
    assert!(
        (cols.banner_col - expected).abs() < 1e-3,
        "the banner column measures the run: {} vs {expected}",
        cols.banner_col
    );
}

/// The Var 1 side-by-side geometry: the crest centers in the card, the right
/// column runs banner → hairline → rows top-down, the keys right-align to the
/// crisp gutter, the values start one hard edge right of it, and the rows fit
/// between the pads.
#[test]
fn hero_layout_is_var1_side_by_side() {
    let ctx = ctx();
    let rows = mock_rows();
    let cols = hero_columns(&ctx, &rows, &[]);
    let layout = hero_layout(hero_card_width(&cols, 1280.0), &cols, 6);
    // Column order: crest block → keys → values, all inside the pads.
    assert!(layout.crest_center.x < layout.key_right_x);
    assert!(layout.key_right_x < layout.value_x);
    assert!(layout.value_x < layout.card_w - HERO_PAD);
    // The crisp 18px gutter between the key edge and the value edge.
    assert!((layout.value_x - layout.key_right_x - HERO_VALUE_GAP).abs() < 1e-6);
    // Symmetric padding: the crest never crosses the left pad, and the value
    // column never crosses the right pad.
    assert!(layout.crest_center.x - layout.crest_size / 2.0 >= HERO_PAD - 1e-6);
    assert!(layout.col_x >= HERO_PAD);
    // DF11/OPT 1: the crest centers in the card; the banner → hairline →
    // first-row order holds top-down, and the six rows out-tall the crest so
    // the right column's block sits at the top pad.
    assert!((layout.crest_center.y - layout.card_h / 2.0).abs() < 1e-6);
    assert!((layout.banner_cy - (HERO_PAD + HERO_BANNER_LINE / 2.0)).abs() < 1e-6);
    assert!(layout.banner_cy < layout.hair_y);
    assert!(layout.hair_y < layout.first_row_cy);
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
    let cols = hero_columns(&ctx, &rows, &[]);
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

/// The card height carries the banner band on top of the rows (DF11/OPT 1):
/// six rows out-tall the crest, while a single row leaves the crest in
/// charge.
#[test]
fn card_height_centers_the_taller_column() {
    assert_eq!(
        hero_card_height(6),
        HERO_BANNER_BAND + 6.0 * HERO_ROW_PITCH + 2.0 * HERO_PAD,
        "the banner + spec rows out-tall the crest at six rows"
    );
    assert_eq!(
        hero_card_height(1),
        HERO_CREST + 2.0 * HERO_PAD,
        "one row: the crest alone keeps the card tall"
    );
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

/// DF11/OPT 1: the Fastfetch banner ladder — original-case `user@host` in
/// three inked segments (dim `@`) when both reads exist; the bare user, or
/// the bare **hostname** (the task's fallback), when one is missing; the
/// honest `UNAVAILABLE` when neither is. Blank/whitespace rungs degrade like
/// missing ones and values are trimmed — never a fabricated half.
#[test]
fn hero_banner_ladder_is_fastfetch_user_at_host() {
    let run = |user: Option<&str>, host: Option<&str>| {
        let mut snap = ott_core::MockTelemetryProvider::new().system_info();
        snap.username = user.map(Into::into);
        snap.hostname = host.map(Into::into);
        hero_banner(&snap)
    };
    // The mock: `ott` + `ott-demo` → the Fastfetch pair, original case.
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let banner = hero_banner(&snap);
    assert_eq!(hero_banner_text(&banner), "ott@ott-demo");
    assert!(!banner[0].dim && banner[1].dim && !banner[2].dim);
    assert_eq!(banner[1].text, "@");

    // Both reads → user @ host, original case (never uppercased).
    let both = run(Some("joshua"), Some("macbook"));
    assert_eq!(hero_banner_text(&both), "joshua@macbook");
    // Username `None` → the bare hostname (the task's fallback).
    assert_eq!(hero_banner_text(&run(None, Some("macbook"))), "macbook");
    // Hostname unreadable + user readable → the user alone.
    assert_eq!(hero_banner_text(&run(Some("joshua"), None)), "joshua");
    // Neither read → the honest UNAVAILABLE (identity_title's fallback).
    assert_eq!(hero_banner_text(&run(None, None)), "UNAVAILABLE");
    // Blank rungs degrade like missing ones; surrounding space is trimmed.
    assert_eq!(
        hero_banner_text(&run(Some("  joshua "), Some(" "))),
        "joshua"
    );
    assert_eq!(hero_banner_text(&run(Some(""), Some(""))), "UNAVAILABLE");
}

/// DF11/OPT 1: the pixel-snapped card rect — every edge rounds to a whole
/// point (the uniform-border contract), and snapping is idempotent.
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

/// DF11/OPT 1 paint pin: the headless frame carries the inked banner (dim
/// `@`, primary halves on the banner line), exactly one `#333` hairline
/// spanning the right column under it, the first spec row below the hairline,
/// and **no** under-crest uppercase identity line anymore.
#[test]
fn paint_hero_paints_the_banner_hairline_and_centered_crest() {
    let ctx = ctx();
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let rows = super::super::sections::hero_rows(&snap);
    let banner = hero_banner(&snap);
    let cols = hero_columns(&ctx, &rows, &banner);
    let layout = hero_layout(hero_card_width(&cols, 1280.0), &cols, rows.len());
    let card = Rect::from_min_size(
        Pos2::new(10.0, 10.0),
        Vec2::new(layout.card_w, layout.card_h),
    );
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| paint_hero(ui, card, &snap, &rows),
    );
    output.textures_delta.clear();

    // The banner hairline: exactly one 1px HAIRLINE segment spanning the
    // right column at `hair_y - 0.5` (the crisp half-pixel seat).
    let hairs: Vec<&egui::epaint::ClippedShape> = output
        .shapes
        .iter()
        .filter(|s| {
            matches!(
                &s.shape,
                egui::epaint::Shape::LineSegment { stroke, .. }
                    if stroke.color == theme::HAIRLINE && stroke.width == 1.0
            )
        })
        .collect();
    assert_eq!(hairs.len(), 1, "exactly one banner hairline");
    let egui::epaint::Shape::LineSegment { points, .. } = &hairs[0].shape else {
        unreachable!()
    };
    assert!((points[0].x - (card.min.x + layout.col_x)).abs() < 0.5);
    assert!((points[1].x - (card.min.x + layout.col_right_x)).abs() < 0.5);
    assert!((points[0].y - (card.min.y + layout.hair_y - 0.5)).abs() < 0.5);

    // The painted texts: the dim `@` exactly once on the banner line, the
    // two identity halves primary on the same line, the first row key below
    // the hairline, and no leftover uppercase identity run. `TextShape.pos`
    // is the galley's top-left (the align anchor), so the ink center is
    // `pos.y + galley height / 2`.
    let texts: Vec<(String, Color32, f32)> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) => Some((
                t.galley.text().to_owned(),
                t.galley.job.sections[0].format.color,
                t.pos.y + t.galley.rect.height() / 2.0,
            )),
            _ => None,
        })
        .collect();
    let at = texts
        .iter()
        .filter(|(t, ink, _)| t == "@" && *ink == theme::INK_DIM)
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 1, "exactly one dim @");
    assert!((at[0].2 - (card.min.y + layout.banner_cy)).abs() < 0.5);
    for half in ["ott", "ott-demo"] {
        let runs = texts
            .iter()
            .filter(|(t, ink, cy)| {
                t == half
                    && *ink == theme::PRIMARY
                    && (cy - (card.min.y + layout.banner_cy)).abs() < 0.5
            })
            .count();
        assert_eq!(runs, 1, "the {half} half inks primary on the banner line");
    }
    assert!(
        !texts.iter().any(|(t, ..)| t == "OTT@OTT-DEMO"),
        "the under-crest uppercase identity line is retired"
    );
    let first_key = texts
        .iter()
        .find(|(t, ink, _)| t == "OS" && *ink == theme::PRIMARY)
        .expect("the first row key");
    assert!(
        first_key.2 > card.min.y + layout.hair_y,
        "the first spec row sits below the hairline"
    );
}
