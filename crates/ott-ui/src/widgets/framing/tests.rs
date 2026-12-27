//! Unit tests for [`super::framing`] — the corner-bracket grammar, the
//! top tag-rule layout (including the M3 non-overlap guard) and the
//! masked painters.

use super::*;

#[test]
fn bracket_polylines_form_continuous_flush_14px_corners() {
    let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(300.0, 200.0));
    let polys = corner_bracket_polylines(rect);
    // Each bracket is ONE continuous polyline — tip → corner → tip — with
    // the join vertex exactly on the rect corner, so the single stroke
    // miters through it flush instead of stepping between two butt caps.
    assert_eq!(
        polys,
        [
            [
                Pos2::new(114.0, 50.0),
                Pos2::new(100.0, 50.0),
                Pos2::new(100.0, 64.0)
            ],
            [
                Pos2::new(386.0, 50.0),
                Pos2::new(400.0, 50.0),
                Pos2::new(400.0, 64.0)
            ],
            [
                Pos2::new(114.0, 250.0),
                Pos2::new(100.0, 250.0),
                Pos2::new(100.0, 236.0)
            ],
            [
                Pos2::new(386.0, 250.0),
                Pos2::new(400.0, 250.0),
                Pos2::new(400.0, 236.0)
            ],
        ]
    );
    for poly in polys {
        for p in poly {
            assert!(
                (p.x - rect.min.x).abs() < f32::EPSILON
                    || (p.x - rect.max.x).abs() < f32::EPSILON
                    || (p.y - rect.min.y).abs() < f32::EPSILON
                    || (p.y - rect.max.y).abs() < f32::EPSILON,
                "bracket vertex escaped the rect border: {p:?}"
            );
        }
    }
    assert_eq!(BRACKET_WIDTH, 2.0);
}

/// C2 grammar 02: edge stubs plus a middle span knocked clear of both
/// texts on a pixel-snapped hairline; narrow rects degrade to the stubs.
#[test]
fn tag_rule_layout_keeps_stubs_and_clear_gaps() {
    let rect = Rect::from_min_size(Pos2::new(0.0, 25.0), Vec2::new(1000.0, 300.0));
    let geo = tag_rule_layout(rect, 60.0, 100.0);
    assert_eq!(geo.rule_y, 25.5);
    assert_eq!(geo.title, Pos2::new(10.0, 25.5));
    assert_eq!(geo.stat, Pos2::new(990.0, 25.5));
    // Stubs 0..6 and 994..1000; middle 78..882 (8px clear of both texts).
    assert_eq!(
        geo.segments,
        vec![(0.0, 6.0), (78.0, 882.0), (994.0, 1000.0)]
    );

    // Narrow rect: no room for the middle span, stubs clamp to the edges.
    let tight = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(40.0, 50.0));
    let geo = tag_rule_layout(tight, 60.0, 100.0);
    assert_eq!(geo.segments, vec![(0.0, 6.0), (34.0, 40.0)]);

    // Fractional rect tops still snap to a crisp half-pixel rule.
    let frac = Rect::from_min_size(Pos2::new(0.0, 25.4), Vec2::new(500.0, 100.0));
    assert_eq!(tag_rule_layout(frac, 10.0, 10.0).rule_y, 25.5);
}

/// M3: strict non-overlap guard sweep — across every rect width the
/// painted title (ellipsized to `title_max_w`) and the painted stat are
/// pairwise disjoint with the clear `TAG_GAP` between them, or the stat
/// drops cleanly and the title owns the full inner width. Rule segments
/// stay inside the rect.
#[test]
fn tag_rule_layout_never_overlaps_title_and_stat() {
    let title_w = 55.0; // "MEMORY" micro-caps bold
    let stat_w = 110.0; // "9.01 / 16.0 GiB"
    for width in (20..=400).step_by(4) {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(width as f32, 60.0));
        let geo = tag_rule_layout(rect, title_w, stat_w);
        let inner = (width as f32 - 2.0 * TAG_MARGIN).max(0.0);
        assert!(
            (0.0..=inner + f32::EPSILON).contains(&geo.title_max_w),
            "width {width}: title_max_w {} escaped the inner width {inner}",
            geo.title_max_w
        );
        let title_end = geo.title.x + title_w.min(geo.title_max_w);
        if geo.stat_visible {
            let stat_start = geo.stat.x - stat_w;
            assert!(
                title_end + TAG_GAP <= stat_start + f32::EPSILON,
                "width {width}: title/stat collide ({title_end} vs {stat_start})"
            );
        } else {
            // Stat dropped: the title owns the full inner width.
            assert_eq!(geo.title_max_w, inner);
        }
        for (x0, x1) in &geo.segments {
            assert!(
                *x0 >= rect.min.x - f32::EPSILON && *x1 <= rect.max.x + f32::EPSILON,
                "width {width}: segment ({x0}, {x1}) escaped the rect"
            );
            assert!(*x0 <= *x1);
        }
    }
}

/// M3: the two real-world collisions (`PROCESS` + `512 PROCESSES` on a
/// 150px sliver, `MEMORY` + `9.01 / 16.0 GiB`) drop the stat cleanly
/// instead of colliding; below the title's own floor it ellipsizes into
/// the remaining width; wide rects keep the legacy both-texts geometry.
#[test]
fn tag_rule_layout_drops_stat_then_ellipsizes_title_when_narrow() {
    // 150px PROCESS panel (the M1 floor): "PROCESS" + "512 PROCESSES"
    // cannot both fit — the stat drops, the title stays whole.
    let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(150.0, 60.0));
    let geo = tag_rule_layout(rect, 62.0, 96.0);
    assert!(!geo.stat_visible);
    assert_eq!(geo.title_max_w, 130.0); // full inner width
                                        // 32px MEMORY sliver: the title alone cannot fit either — the
                                        // ellipsis floor takes over (truncate to 12px paints "…").
    let sliver = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(32.0, 109.0));
    let geo = tag_rule_layout(sliver, 55.0, 110.0);
    assert!(!geo.stat_visible);
    assert_eq!(geo.title_max_w, 12.0);
    // Wide rect: both fit with the clear gap — unchanged legacy geometry.
    let wide = Rect::from_min_size(Pos2::new(0.0, 25.0), Vec2::new(1000.0, 300.0));
    let geo = tag_rule_layout(wide, 60.0, 100.0);
    assert!(geo.stat_visible);
    assert_eq!(geo.title_max_w, 872.0);
    assert_eq!(
        geo.segments,
        vec![(0.0, 6.0), (78.0, 882.0), (994.0, 1000.0)]
    );
}

/// QW2a: the explicit-rule-y core (`tag_rule_layout_at`) must reproduce the
/// rect-top layout exactly — `paint_top_tag_rule` is now a thin shorthand
/// over it, and the memory `SWAP` sub-header calls it directly with the rule
/// at the header band's centre. Same stubs, same clear gaps, same M3 guard.
#[test]
fn tag_rule_layout_at_matches_the_rect_top_shorthand() {
    let rect = Rect::from_min_size(Pos2::new(0.0, 25.0), Vec2::new(1000.0, 300.0));
    let from_rect = tag_rule_layout(rect, 60.0, 100.0);
    let from_y = tag_rule_layout_at(
        rect.min.y.round() + 0.5,
        rect.min.x,
        rect.max.x,
        60.0,
        100.0,
    );
    assert_eq!(from_rect, from_y);
    // A mid-band rule (the SWAP sub-header case) keeps the identical
    // knock-out grammar around the texts at its own y.
    let mid = tag_rule_layout_at(132.5, 10.0, 990.0, 60.0, 100.0);
    assert_eq!(mid.rule_y, 132.5);
    assert_eq!(
        mid.segments,
        vec![(10.0, 16.0), (88.0, 872.0), (984.0, 990.0)]
    );
    // The narrow-rect M3 drop behaves identically on both entry points.
    let narrow_rect = tag_rule_layout(
        Rect::from_min_size(Pos2::ZERO, Vec2::new(150.0, 60.0)),
        62.0,
        96.0,
    );
    let narrow_y = tag_rule_layout_at(0.5, 0.0, 150.0, 62.0, 96.0);
    assert_eq!(narrow_rect, narrow_y);
    assert!(!narrow_y.stat_visible);
}

/// M3: paint-level guard — on a rect too narrow for both texts the stat
/// drops from the canvas entirely and the title ellipsizes; a wide rect
/// keeps painting both strings.
#[test]
fn paint_top_tag_rule_drops_stat_on_narrow_rects() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let count_texts = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::epaint::Shape::Text(_)))
            .count()
    };
    // 32px MEMORY sliver: only the ellipsized title survives.
    let sliver = Rect::from_min_size(Pos2::ZERO, Vec2::new(32.0, 109.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(sliver),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(sliver);
            paint_top_tag_rule(ui.ctx(), &painter, sliver, "MEMORY", "9.01 / 16.0 GiB");
        },
    );
    output.textures_delta.clear();
    assert_eq!(
        count_texts(&output),
        1,
        "narrow rect must paint the title alone (stat dropped)"
    );
    // Wide rect: both the title and the stat paint.
    let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(wide),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(wide);
            paint_top_tag_rule(ui.ctx(), &painter, wide, "MEMORY", "9.01 / 16.0 GiB");
        },
    );
    output.textures_delta.clear();
    assert_eq!(count_texts(&output), 2, "wide rect must paint title + stat");
}

/// QW8a-H1: the corner keep-out clamps the tag rule's right edge left of
/// the floating reopen chip (clear `TAG_GAP`) so the right-aligned stat
/// never prints under it; a keep-out vertically clear of the tag band, left
/// of the rect, or absent is the identity. The clamped span keeps the M3
/// grammar (the stat anchor lands clear of the chip).
#[test]
fn tag_rule_right_limit_dodges_the_corner_chip() {
    // The standard-layout GPU strip at 1440×900 with the bar OFF: its top
    // row sits at y=25 and the chip floats over the corner at y∈[6,24].
    let rect = Rect::from_min_size(Pos2::new(1100.0, 25.0), Vec2::new(295.0, 100.0));
    let chip = Rect::from_min_size(Pos2::new(1310.0, 6.0), Vec2::new(116.0, 18.0));
    let limit = tag_rule_right_limit(rect, Some(chip));
    assert_eq!(limit, chip.min.x - TAG_GAP);
    let geo = tag_rule_layout_at(rect.min.y.round() + 0.5, rect.min.x, limit, 30.0, 100.0);
    assert!(geo.stat_visible, "the clamped span still fits the stat");
    assert!(
        geo.stat.x <= limit,
        "the stat anchor stays left of the limit"
    );
    // Bar ON (band reserved, chip absent) and clear keep-outs: identity.
    assert_eq!(tag_rule_right_limit(rect, None), rect.max.x);
    let clear = Rect::from_min_size(Pos2::new(1310.0, 60.0), Vec2::new(116.0, 18.0));
    assert_eq!(tag_rule_right_limit(rect, Some(clear)), rect.max.x);
    let left = Rect::from_min_size(Pos2::new(900.0, 6.0), Vec2::new(40.0, 18.0));
    assert_eq!(tag_rule_right_limit(rect, Some(left)), rect.max.x);
}

/// V-8: horizontally-adjacent framed siblings suppress only the facing
/// corner pairs whose edges collide; stacked zones, partial alignments
/// and lone zones keep their brackets.
#[test]
fn framed_corner_mask_suppresses_only_colliding_facing_corners() {
    // Portrait top band: CPU left, PING/WEB right, one shared band —
    // both facing corner pairs collide and drop.
    let cpu = Rect::from_min_size(Pos2::new(25.0, 25.0), Vec2::new(300.0, 300.0));
    let ping = Rect::from_min_size(Pos2::new(375.0, 25.0), Vec2::new(500.0, 300.0));
    assert_eq!(framed_corner_mask(cpu, &[ping]), [true, false, true, false]);
    assert_eq!(framed_corner_mask(ping, &[cpu]), [false, true, false, true]);
    // Stacked zones (standard: dial over PING/WEB) are not adjacent.
    let below = Rect::from_min_size(Pos2::new(25.0, 375.0), Vec2::new(300.0, 200.0));
    assert_eq!(framed_corner_mask(cpu, &[below]), [true; 4]);
    // A sibling whose top edge aligns but bottom does not keeps its
    // bottom-right corner.
    let short = Rect::from_min_size(Pos2::new(375.0, 25.0), Vec2::new(500.0, 100.0));
    assert_eq!(framed_corner_mask(cpu, &[short]), [true, false, true, true]);
    // No siblings: the full frame.
    assert_eq!(framed_corner_mask(cpu, &[]), [true; 4]);
}

/// V-8: the masked painter emits exactly the kept corner polylines.
#[test]
fn masked_painter_draws_only_kept_corners() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(rect);
            paint_corner_brackets_masked(&painter, rect, [true, false, true, false]);
        },
    );
    output.textures_delta.clear();
    // Two of the four corner polylines survive the mask.
    let lines = output
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::epaint::Shape::Path(_)))
        .count();
    assert_eq!(lines, 2, "masked painter must draw 2 corner brackets");
}

/// Both painters run headless without panicking (accesskit label path
/// included) and emit chrome shapes.
#[test]
fn framing_painters_emit_chrome_shapes() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(rect);
            paint_corner_brackets(&painter, rect);
            paint_top_tag_rule(ui.ctx(), &painter, rect, "MEMORY", "9.01 / 16.0 GiB");
        },
    );
    output.textures_delta.clear();
    assert!(
        !output.shapes.is_empty(),
        "framing must paint chrome shapes"
    );
}

/// T4: the shared title-bar rhythm — [`content_top`] sits exactly
/// [`TITLE_CONTENT_GAP`] below the pixel-snapped rect top (the tag rule's
/// anchor) on lattice-aligned and fractional rects alike, and always clears
/// the tag glyph band ([`TAG_TEXT_HALF`]).
#[test]
fn content_top_honors_the_title_gap() {
    for y in [0.0, 25.0, 25.4, 713.0] {
        let rect = Rect::from_min_size(Pos2::new(45.0, y), Vec2::new(550.0, 300.0));
        assert_eq!(content_top(rect), y.round() + TITLE_CONTENT_GAP);
        let rule_y = rect.min.y.round() + 0.5;
        assert!(
            content_top(rect) - rule_y > TAG_TEXT_HALF,
            "content must clear the tag glyph band"
        );
    }
}
