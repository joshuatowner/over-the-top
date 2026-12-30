//! P0.1 unit tests: the segmented toggle's click hit-testing + pointing-hand
//! cursor, the annunciator chip geometry, the header-band slot resolver, and
//! the NC10 shared ✕/⛶ button grammar (FUP4 expand-icon + ✕ close parity).

use super::super::{CLOSE, CLOSE_GAP, HEADER_H, PAD, TEXT_H};
use super::*;

fn rect_at(min: Pos2, size: Vec2) -> Rect {
    Rect::from_min_size(min, size)
}

fn pointer_button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Runs one frame of `segmented_toggle` against `rect`/`options` with the
/// given raw events and returns the observed [`ToggleResponse`]. Mirrors the
/// `egui::Context` + `RawInput` probe pattern of `widgets::testutil`.
fn toggle_frame(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    rect: Rect,
    options: &[&str],
    active: usize,
) -> ToggleResponse {
    let screen = rect.expand(40.0);
    let seen = std::cell::Cell::new(ToggleResponse::default());
    let input = || egui::RawInput {
        screen_rect: Some(screen),
        events: events.clone(),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input(), |ui| {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("toggle_probe"),
            egui::UiBuilder::new().max_rect(screen),
        );
        seen.set(segmented_toggle(&mut child, rect, options, active));
    });
    // Headless: no backend applies the font-atlas delta (testutil contract).
    output.textures_delta.clear();
    seen.get()
}

/// Pure hit-test: the rect partitions into equal cells, boundary points fall
/// into the right-hand cell, and out-of-range pointers/degenerate counts
/// saturate instead of panicking.
#[test]
fn cell_index_partitions_the_rect() {
    let rect = rect_at(Pos2::ZERO, Vec2::new(200.0, 20.0));
    assert_eq!(cell_index_at(rect, 0.0, 2), 0);
    assert_eq!(cell_index_at(rect, 99.0, 2), 0);
    assert_eq!(cell_index_at(rect, 100.0, 2), 1);
    assert_eq!(cell_index_at(rect, 199.0, 2), 1);
    // Out-of-range pointers saturate into the edge cells.
    assert_eq!(cell_index_at(rect, -50.0, 2), 0);
    assert_eq!(cell_index_at(rect, 500.0, 2), 1);
    // Degenerate guards: one cell, zero cells, offset rects.
    assert_eq!(cell_index_at(rect, 150.0, 1), 0);
    assert_eq!(cell_index_at(rect, 150.0, 0), 0);
    let offset = rect_at(Pos2::new(300.0, 0.0), Vec2::new(90.0, 20.0));
    assert_eq!(cell_index_at(offset, 300.0, 3), 0);
    assert_eq!(cell_index_at(offset, 330.0, 3), 1);
    assert_eq!(cell_index_at(offset, 360.0, 3), 2);
    assert_eq!(cell_index_at(offset, 389.0, 3), 2);
}

/// P0.1 contract: a primary click (hover → press → release, one frame per
/// event — the `ui_snapshots::click_at` sequence) resolves to the exact cell
/// under the pointer; a press alone never clicks.
#[test]
fn toggle_click_hit_tests_each_cell() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = rect_at(Pos2::ZERO, Vec2::new(200.0, 24.0));
    let options = ["SUNBURST", "TREEMAP"];
    let at = |x: f32| Pos2::new(x, rect.center().y);

    for (x, cell) in [(40.0, 0), (160.0, 1)] {
        // Pass 1 registers the widget rects; pass 2 resolves the hover
        // (egui's documented one-frame lag — the `testutil` contract).
        let first = toggle_frame(
            &ctx,
            vec![egui::Event::PointerMoved(at(x))],
            rect,
            &options,
            0,
        );
        assert_eq!(first.clicked, None);
        let hover = toggle_frame(
            &ctx,
            vec![egui::Event::PointerMoved(at(x))],
            rect,
            &options,
            0,
        );
        assert_eq!(hover.hovered, Some(cell), "hover at x={x}");
        assert_eq!(hover.clicked, None);
        // Pass 3: press — still not a click.
        let press = toggle_frame(&ctx, vec![pointer_button(at(x), true)], rect, &options, 0);
        assert_eq!(press.clicked, None, "press alone must not click");
        // Pass 4: release over the same cell — the click lands there.
        let release = toggle_frame(&ctx, vec![pointer_button(at(x), false)], rect, &options, 0);
        assert_eq!(release.hovered, Some(cell));
        assert_eq!(
            release.clicked,
            Some(cell),
            "release at x={x} must click cell {cell}"
        );
    }
}

/// P0.1 contract: every cell of the toggle reports the pointing-hand cursor
/// on hover; off-toggle pointer positions keep the default cursor.
#[test]
fn toggle_reports_pointing_hand_per_cell() {
    use crate::widgets::testutil::cursor_icon_at;

    let rect = rect_at(Pos2::ZERO, Vec2::new(200.0, 24.0));
    let screen = rect.expand(60.0);
    let paint = |ui: &mut egui::Ui| {
        segmented_toggle(ui, rect, &["A", "B"], 1);
    };

    for x in [4.0, 100.0, 196.0] {
        assert_eq!(
            cursor_icon_at(screen, Pos2::new(x, rect.center().y), &paint),
            egui::CursorIcon::PointingHand,
            "x={x} lost the pointing-hand cursor"
        );
    }
    // Off the toggle entirely (but on screen): no clickable claimed it.
    assert_eq!(
        cursor_icon_at(screen, Pos2::new(250.0, rect.center().y), &paint),
        egui::CursorIcon::Default
    );
}

/// The chip anchors at `top_left`, keeps the fixed chip height, and widens
/// with the label and the LED (measure-then-paint contract for chip rows).
#[test]
fn chip_rect_measures_and_anchors() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let anchor = Pos2::new(12.0, 30.0);
    let short = chip_rect(&ctx, anchor, "OK", true);
    let long = chip_rect(&ctx, anchor, "MOUNT-BOUNDARY", false);
    let no_led = chip_rect(&ctx, anchor, "OK", false);

    assert_eq!(short.min, anchor, "chip anchors at top_left");
    assert_eq!(short.height(), CHIP_H);
    assert_eq!(long.height(), CHIP_H);
    assert!(long.width() > short.width(), "longer labels widen the chip");
    assert!(
        chip_rect(&ctx, anchor, "OK", true).width() > no_led.width(),
        "the LED adds its square + gap"
    );
    assert!(
        no_led.width() >= 2.0 * CHIP_PAD_X,
        "side padding is reserved"
    );
}

/// The pure painter seam paints the documented tone contract: `Critical`
/// carries red on BOTH the frame stroke and the LED square (the firing /
/// low-battery convention), while `Live` carries no red at all.
#[test]
fn critical_chip_led_and_frame_are_red() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = rect_at(Pos2::new(12.0, 30.0), Vec2::new(80.0, CHIP_H));
    let colors = |tone: ChipTone| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect.expand(20.0)),
                ..Default::default()
            },
            |ui| {
                paint_annunciator_chip(ui.painter(), rect, "LOW", tone, true);
            },
        );
        output.textures_delta.clear();
        let mut colors = Vec::new();
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::epaint::Shape::Path(p) => {
                    if let egui::epaint::ColorMode::Solid(c) = &p.stroke.color {
                        colors.push(*c);
                    }
                }
                egui::epaint::Shape::Rect(r) => {
                    colors.push(r.fill);
                }
                _ => {}
            }
        }
        colors
    };
    let critical = colors(ChipTone::Critical);
    assert!(
        critical.contains(&theme::ERROR),
        "Critical chip must carry #c40606 (frame + LED): {critical:?}"
    );
    let live = colors(ChipTone::Live);
    assert!(
        !live.contains(&theme::ERROR),
        "Live chip must never carry red: {live:?}"
    );
}

/// The header band partitions into title → meta → actions left-to-right, all
/// inside the panel's PAD insets, at the shared 48px band height, the ✕-row
/// centerline, and clearing the reserved expand/✕ cluster.
#[test]
fn header_slots_partition_the_band() {
    let panel = rect_at(Pos2::new(290.0, 140.0), Vec2::new(860.0, 620.0));
    let slots = header_slots(panel, 236.0);

    for slot in [slots.title, slots.meta, slots.actions] {
        assert_eq!(slot.min.y, panel.min.y);
        assert_eq!(slot.max.y, panel.min.y + HEADER_H);
        assert!(slot.min.x >= panel.min.x + PAD);
        assert!(slot.max.x <= panel.max.x - PAD);
    }
    // Left-to-right order without overlap; the actions width is honoured.
    assert!(slots.title.max.x <= slots.meta.min.x);
    assert!(slots.meta.max.x <= slots.actions.min.x);
    assert!(slots.actions.width() >= 236.0 - 1.0);
    // The centerline matches the shell's ✕/title row, and the actions slot
    // clears the reserved expand + ✕ cluster.
    assert_eq!(slots.cy, panel.min.y + PAD + TEXT_H / 2.0);
    assert!(slots.actions.max.x <= panel.max.x - PAD - CLOSE - CLOSE_GAP);
}

/// FUP4/NC10: the expand glyph matches the ✕ close grammar — 8 bracket
/// segments (4 corners × 2 arms) at the shared 1.5px stroke weight, spanning
/// 12.0px about the rect centre; idle ink `INK_SUB` lifting to `PRIMARY` on
/// hover. Collapsed brackets hug the square boundary (outward corners);
/// expanded elbows pull inward toward the centre while the arms still reach
/// corners.
#[test]
fn expand_icon_matches_the_close_grammar() {
    let ctx = egui::Context::default();
    let rect = rect_at(Pos2::new(100.0, 100.0), Vec2::splat(24.0));
    let (idle_strokes, idle_pts) = probe_glyph(&ctx, rect, false, false);
    let (hover_strokes, hover_pts) = probe_glyph(&ctx, rect, true, true);

    // The shared stroke weight + the documented idle/hover ink tier.
    for (strokes, want, label) in [
        (&idle_strokes, theme::INK_SUB, "idle"),
        (&hover_strokes, theme::PRIMARY, "hover"),
    ] {
        assert_eq!(strokes.len(), 8, "{label}: 4 brackets × 2 arms");
        assert!(
            strokes.iter().all(|s| s.width == BTN_STROKE_W),
            "{label}: the shared 1.5px stroke weight"
        );
        assert!(
            strokes.iter().all(|s| s.color == want),
            "{label}: ink must be {want:?}"
        );
    }

    let c = rect.center();
    let span = |p: &Pos2| (*p - c).abs().max_elem();
    // Collapsed: every vertex hugs the 12px square boundary (outward corners).
    assert_eq!(idle_pts.len(), 16, "8 segments × 2 endpoints");
    assert!(idle_pts.iter().all(|p| (span(p) - BTN_SPAN).abs() < 0.01));
    // Expanded: 8 elbow entries pulled inward to ±2.0 (4 distinct elbows),
    // 8 arm endpoints still reaching the ±6.0 corners.
    let elbow = BTN_SPAN - EXPAND_ARM;
    assert_eq!(hover_pts.len(), 16);
    assert_eq!(
        hover_pts
            .iter()
            .filter(|p| (span(p) - elbow).abs() < 0.01)
            .count(),
        8,
        "the 4 elbows pull inward"
    );
    assert!(hover_pts
        .iter()
        .all(|p| (span(p) - elbow).abs() < 0.01 || (span(p) - BTN_SPAN).abs() < 0.01));
}

/// NC10: the ✕ close and ⛶ expand glyphs are ONE grammar — painted into the
/// same rect they agree vertex-for-vertex on the 12.0px visual span (every
/// vertex within ±`BTN_SPAN` of the centre, both glyphs reaching the corner
/// band), the 1.5px stroke weight, and the idle/hover ink tier; both derive
/// their hit rect from the shared 24×24 [`BTN_HIT`].
#[test]
fn close_icon_matches_the_expand_grammar() {
    let ctx = egui::Context::default();
    let rect = rect_at(Pos2::new(100.0, 100.0), Vec2::splat(BTN_HIT));
    assert_eq!(BTN_HIT, 24.0, "the shared hit rect is 24×24");

    let c = rect.center();
    let span = |p: &Pos2| (*p - c).abs().max_elem();
    for hovered in [false, true] {
        let want = btn_ink(hovered);
        // The ✕: two crossing strokes spanning the full 12.0px band.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect.expand(20.0)),
                ..Default::default()
            },
            |ui| {
                paint_close_icon(ui.painter(), rect, hovered);
            },
        );
        output.textures_delta.clear();
        let mut strokes = Vec::new();
        let mut pts = Vec::new();
        for clipped in &output.shapes {
            if let egui::epaint::Shape::LineSegment { points, stroke } = &clipped.shape {
                strokes.push(*stroke);
                pts.extend(points.iter().copied());
            }
        }
        assert_eq!(strokes.len(), 2, "the ✕ is two crossing strokes");
        assert!(
            strokes.iter().all(|s| s.width == BTN_STROKE_W),
            "the shared 1.5px stroke weight"
        );
        assert!(
            strokes.iter().all(|s| s.color == want),
            "the shared ink tier ({want:?} at hovered={hovered})"
        );
        assert_eq!(pts.len(), 4, "2 segments × 2 endpoints");
        assert!(
            pts.iter().all(|p| (span(p) - BTN_SPAN).abs() < 0.01),
            "the ✕ spans the shared 12.0px band"
        );
        // The ⛶ collapsed: same band, same stroke, same ink.
        let (expand_strokes, expand_pts) = probe_glyph(&ctx, rect, false, hovered);
        assert!(
            expand_strokes
                .iter()
                .all(|s| s.width == BTN_STROKE_W && s.color == want),
            "the ⛶ rides the same stroke weight + ink tier"
        );
        assert!(
            expand_pts.iter().all(|p| (span(p) - BTN_SPAN).abs() < 0.01),
            "the ⛶ spans the same 12.0px band as the ✕"
        );
    }
}

/// Paints one glyph variant and collects its `(stroke, points)` shapes.
fn probe_glyph(
    ctx: &egui::Context,
    rect: Rect,
    expanded: bool,
    hovered: bool,
) -> (Vec<egui::Stroke>, Vec<Pos2>) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect.expand(20.0)),
            ..Default::default()
        },
        |ui| {
            paint_expand_icon(ui.painter(), rect, expanded, hovered);
        },
    );
    output.textures_delta.clear();
    let mut strokes = Vec::new();
    let mut pts = Vec::new();
    for clipped in &output.shapes {
        if let egui::epaint::Shape::LineSegment { points, stroke } = &clipped.shape {
            strokes.push(*stroke);
            pts.extend(points.iter().copied());
        }
    }
    (strokes, pts)
}

/// Zero-width actions: the meta slot absorbs the slack; the title stays
/// valid. Degenerate narrow panels clamp every slot instead of inverting.
#[test]
fn header_slots_degenerate_cases_clamp() {
    let panel = rect_at(Pos2::new(290.0, 140.0), Vec2::new(860.0, 620.0));
    let bare = header_slots(panel, 0.0);
    assert_eq!(bare.actions.width(), 0.0);
    assert!(bare.title.max.x <= bare.meta.min.x);
    assert!(bare.title.width() > 0.0);

    let tiny = rect_at(Pos2::ZERO, Vec2::new(80.0, 60.0));
    let t = header_slots(tiny, 200.0);
    for slot in [t.title, t.meta, t.actions] {
        assert!(slot.min.x <= slot.max.x, "degenerate slot inverted");
        assert!(slot.min.y <= slot.max.y);
    }
}
