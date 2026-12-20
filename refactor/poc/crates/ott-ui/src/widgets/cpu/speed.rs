//! 270° speed arc (SPEC §5.1 / v1 `CpuSpeedGraph` + `SpeedBar`) and the
//! curved bottom GHz label (v1 `SpeedLabel`): 76 radial tick lines on the
//! `0.65r → 0.75r` band — white up to the lagged interpolated avg/max
//! frequency fraction, gray beyond — with the `"{cur:.2} GHz / {max:.2} GHz"`
//! run per-glyph rotated along the `0.7r` bottom arc inside the arc's
//! 6-o'clock gap.

use eframe::egui::epaint::TextShape;
use eframe::egui::{self, accesskit, FontId, Painter, Pos2, Stroke, Vec2};

use crate::theme;

use super::{radial, VIEWBOX_RADIUS};

/// Speed-arc band as fractions of the dial radius (`0.65r → 0.75r`, §5.1).
pub const SPEED_INNER_FRACTION: f32 = 0.65;
pub const SPEED_OUTER_FRACTION: f32 = 0.75;
/// Radial tick lines of the speed arc: 75 segments → 76 ticks (§5.1).
pub const SPEED_SEGMENTS: usize = 75;
pub const SPEED_TICKS: usize = SPEED_SEGMENTS + 1;
/// Speed-arc sweep: 270° from `0.75π` to `2.25π` (v1 `CpuSpeedGraph`); the
/// remaining 90° gap sits at 6 o'clock, where the curved GHz label lands.
pub const SPEED_START_ANGLE: f32 = 0.75 * std::f32::consts::PI;
pub const SPEED_END_ANGLE: f32 = 2.25 * std::f32::consts::PI;
/// Speed-label arc radius as a fraction of `r`: the speed band midpoint
/// `(0.65r + 0.75r) / 2 = 0.7r` (SPEC §5.1 / v1 `SpeedLabel` path radius).
pub const SPEED_LABEL_FRACTION: f32 = 0.7;
/// v1 `.cpu-speed-label`: 12px Exo regular (weight normal) in the 300-unit
/// viewBox, scaled with the dial like the other readout runs.
const SPEED_LABEL_SIZE_VIEWBOX: f32 = 12.0;
/// 6 o'clock (screen-down) in the y-down angle convention: the midpoint of
/// the speed arc's 90° gap, where the curved label is centered.
const LABEL_BOTTOM_ANGLE: f32 = 0.5 * std::f32::consts::PI;

/// One radial tick line of the speed-arc band (SPEC §5.1 / v1 `SpeedBar`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedTick {
    /// Tick angle (radians; 0 = 3 o'clock, clockwise on screen).
    pub angle: f32,
    /// Inner/outer ends of the 1px tick line (`0.65r` / `0.75r`).
    pub inner: f32,
    pub outer: f32,
    /// Position along the 270° sweep (`i / 75`).
    pub percent: f32,
    /// White when `percent` is at or below the speed fraction, gray beyond.
    pub active: bool,
}

/// The 76 radial ticks of the speed arc (SPEC §5.1 / v1 `CpuSpeedGraph`):
/// 75 segments evenly spaced over the 270° sweep from `0.75π` to `2.25π`,
/// leaving the 90° gap centered at 6 o'clock. A tick is active (white) when
/// its `percent` is at or below `fraction` (v1 `percent <= speed/maxSpeed`).
pub fn speed_ticks(r: f32, fraction: f32) -> Vec<SpeedTick> {
    let inner = SPEED_INNER_FRACTION * r;
    let outer = SPEED_OUTER_FRACTION * r;
    let sweep = SPEED_END_ANGLE - SPEED_START_ANGLE;
    let fraction = fraction.clamp(0.0, 1.0);
    (0..=SPEED_SEGMENTS)
        .map(|i| {
            let percent = i as f32 / SPEED_SEGMENTS as f32;
            SpeedTick {
                angle: SPEED_START_ANGLE + percent * sweep,
                inner,
                outer,
                percent,
                active: percent <= fraction,
            }
        })
        .collect()
}

/// Speed fraction of the 270° sweep: `avg_freq_ghz / max_freq_ghz` clamped
/// to 0.0..=1.0. Unknown or nonsensical frequency pairs light nothing rather
/// than panicking (v1 renders no bars until both values exist).
pub fn speed_fraction(avg_freq_ghz: Option<f32>, max_freq_ghz: Option<f32>) -> f32 {
    match (avg_freq_ghz, max_freq_ghz) {
        (Some(avg), Some(max)) if avg.is_finite() && max.is_finite() && max > 0.0 => {
            (avg / max).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// The v1 `.cpu-speed-label` string: `"{cur:.2} GHz / {max:.2} GHz"`
/// (SPEC §3.2, e.g. `2.40 GHz / 3.60 GHz`).
pub fn speed_label_text(current_ghz: f32, max_ghz: f32) -> String {
    format!("{current_ghz:.2} GHz / {max_ghz:.2} GHz")
}

/// One glyph placed on the curved bottom speed-label arc.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedGlyph {
    /// The character this shape renders. Whitespace occupies arc length but
    /// paints no ink (the paint loop skips it).
    pub chr: char,
    /// Arc angle of the glyph's baseline center (radians; 0 = 3 o'clock,
    /// clockwise on screen). 6 o'clock (the bottom) is `π/2`.
    pub angle: f32,
    /// `TextShape` rotation in clockwise radians: the arc tangent direction
    /// at [`Self::angle`] (zero at 6 o'clock, so the bottom glyph is upright
    /// and the run reads right-side-up around the bottom, like v1).
    pub rotation: f32,
    /// The arc point the glyph's baseline center lands on (`0.7r` from the
    /// dial center, on the speed band's mid-radius).
    pub anchor: Pos2,
    /// `TextShape` pivot (the rotation origin): placing the glyph's
    /// galley-local baseline center here and rotating by [`Self::rotation`]
    /// lands it exactly on [`Self::anchor`].
    pub pos: Pos2,
}

/// Place `text` along the bottom arc of radius [`SPEED_LABEL_FRACTION`]·`radius`
/// centered at `center`, centered on 6 o'clock (SPEC §5.1 / v1 `SpeedLabel`:
/// a `textPath` on the bottom half-circle with `startOffset: 50%`).
///
/// Each glyph rides the arc at the angle its advance midpoint maps to
/// (`arc_length = radius · angle`, reading left→right along the bottom), and
/// rotates to the arc tangent so the text stays right-side-up around 6
/// o'clock — v1's bottom-half path `M cx-ρ cy A ρ ρ 0 0 0 cx+ρ cy` drawn
/// per-glyph with `TextShape::angle`. Advances come from the laid-out galley,
/// so the run is optically centered on 6 o'clock at any dial size (font size
/// and `ρ` scale together with `r`).
pub fn speed_label_glyphs(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    text: &str,
    font: FontId,
) -> Vec<SpeedGlyph> {
    let rho = SPEED_LABEL_FRACTION * radius;
    if rho <= 0.0 || text.is_empty() {
        return Vec::new();
    }
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), theme::PRIMARY);
    let Some(row) = full.rows.first() else {
        return Vec::new();
    };
    let advances: Vec<f32> = row.row.glyphs.iter().map(|g| g.advance_width).collect();
    let total: f32 = advances.iter().sum();

    // Walking the string left→right walks the bottom arc counter-clockwise
    // from the viewer's left (screen-right is counter-clockwise from 6
    // o'clock in the y-down convention), so offsets subtract from π/2.
    let mut cursor = -total * 0.5;
    text.chars()
        .zip(&advances)
        .map(|(chr, &advance)| {
            let offset = cursor + advance * 0.5; // glyph center from text center
            cursor += advance;
            let angle = LABEL_BOTTOM_ANGLE - offset / rho;
            let rotation = angle - LABEL_BOTTOM_ANGLE;
            let anchor = radial(center, angle, rho);
            // This character's baseline center in its own single-glyph galley.
            let galley = painter.layout_no_wrap(chr.to_string(), font.clone(), theme::PRIMARY);
            let local = galley
                .rows
                .first()
                .and_then(|row| row.row.glyphs.first())
                .map(|g| Vec2::new(g.pos.x + g.advance_width * 0.5, g.pos.y))
                .unwrap_or(Vec2::ZERO);
            SpeedGlyph {
                chr,
                angle,
                rotation,
                anchor,
                // Rotate the galley-local baseline center onto the arc point.
                pos: anchor - rotate_cw(rotation, local),
            }
        })
        .collect()
}

/// Clockwise rotation of `v` by `angle` radians in the y-down screen
/// convention — the same matrix epaint applies to galley vertices around the
/// [`TextShape`] pivot (`emath::Rot2::from_angle`).
fn rotate_cw(angle: f32, v: Vec2) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(c * v.x - s * v.y, s * v.x + c * v.y)
}

/// Speed arc (SPEC §5.1 / v1 `CpuSpeedGraph` + `SpeedBar`): 76 radial 1px
/// tick lines on the `0.65r → 0.75r` band spanning 270° (`0.75π → 2.25π`,
/// gap at 6 o'clock). Ticks at or below `fraction` (the lagged interpolated
/// avg/max frequency, T20) are `PRIMARY` white; the rest stay `GUIDE_PRIMARY`
/// gray (v1 `.cpu-speed-bar` inactive). The band sits strictly inside the
/// history ring (0.8r) with no overlap.
pub(super) fn paint_speed_arc(painter: &Painter, center: Pos2, radius: f32, fraction: f32) {
    for tick in speed_ticks(radius, fraction) {
        let color = if tick.active {
            theme::PRIMARY
        } else {
            theme::GUIDE_PRIMARY
        };
        painter.line_segment(
            [
                radial(center, tick.angle, tick.inner),
                radial(center, tick.angle, tick.outer),
            ],
            Stroke::new(1.0, color),
        );
    }
}

/// Curved bottom GHz label (SPEC §5.1 / v1 `SpeedLabel`): the
/// `"{cur:.2} GHz / {max:.2} GHz"` run in 12px Exo regular, curved along the
/// `0.7r` bottom arc with per-glyph [`TextShape`] rotation, filling the
/// speed arc's reserved 6-o'clock gap. v1 renders no label until both speeds
/// exist (`CpuSpeedGraph` returns null without them), so missing or
/// non-finite frequencies draw nothing. The run is also registered as an
/// `accesskit::Role::Label` node (painter text never reaches the widget tree
/// on its own — T4 API note).
pub(super) fn paint_speed_label(
    ctx: &egui::Context,
    painter: &Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let (Some(cur), Some(max)) = (snapshot.avg_freq_ghz, snapshot.max_freq_ghz) else {
        return; // v1: no label until both speeds exist.
    };
    if !cur.is_finite() || !max.is_finite() {
        return;
    }
    let text = speed_label_text(cur, max);
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * radius / VIEWBOX_RADIUS);

    ctx.accesskit_node_builder(egui::Id::unique(("cpu_speed_label", &text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&text);
    });

    for glyph in speed_label_glyphs(painter, center, radius, &text, font.clone()) {
        if glyph.chr.is_whitespace() {
            continue; // Occupies arc length; paints no ink.
        }
        let galley = painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
        let mut shape = TextShape::new(glyph.pos, galley, theme::PRIMARY);
        shape.angle = glyph.rotation;
        painter.add(shape);
    }
}

#[cfg(test)]
mod tests {
    use crate::widgets::cpu::cores::CORE_OUTER_FRACTION;
    use crate::widgets::cpu::history::HISTORY_INNER_FRACTION;

    use super::*;

    #[test]
    fn speed_ticks_are_seventy_six_lines_over_the_exact_270_degree_sweep() {
        let r = 100.0;
        let ticks = speed_ticks(r, 0.5);
        assert_eq!(SPEED_TICKS, 76);
        assert_eq!(ticks.len(), SPEED_TICKS);

        // Exact 270° sweep from 0.75π to 2.25π (v1 CpuSpeedGraph constants).
        let sweep = SPEED_END_ANGLE - SPEED_START_ANGLE;
        assert!((sweep - 1.5 * std::f32::consts::PI).abs() < 1e-6);
        assert!((SPEED_START_ANGLE - 0.75 * std::f32::consts::PI).abs() < 1e-6);
        assert!((SPEED_END_ANGLE - 2.25 * std::f32::consts::PI).abs() < 1e-6);

        let step = sweep / SPEED_SEGMENTS as f32;
        for (i, tick) in ticks.iter().enumerate() {
            // Exact 0.65r → 0.75r band radii.
            assert!((tick.inner - 0.65 * r).abs() < 1e-4);
            assert!((tick.outer - 0.75 * r).abs() < 1e-4);
            // Even 1/75 spacing: angle = 0.75π + (i/75)·1.5π.
            let expected = SPEED_START_ANGLE + (i as f32 / SPEED_SEGMENTS as f32) * sweep;
            assert!((tick.angle - expected).abs() < 1e-4);
            assert!((tick.percent - i as f32 / SPEED_SEGMENTS as f32).abs() < 1e-6);
        }
        assert!((step - 0.02 * std::f32::consts::PI).abs() < 1e-6); // 3.6° per tick
    }

    #[test]
    fn speed_tick_sweep_bounded_by_the_v1_end_angles_with_a_clear_6_oclock_gap() {
        let ticks = speed_ticks(100.0, 0.5);
        // The 90° gap is centered at 6 o'clock (screen-down, π/2 in the
        // y-down SVG convention): no tick may fall strictly inside the gap.
        for tick in &ticks {
            let a = tick.angle.rem_euclid(std::f32::consts::TAU);
            let inside_gap = a > 0.25 * std::f32::consts::PI && a < 0.75 * std::f32::consts::PI;
            assert!(!inside_gap, "tick at {a} rad falls in the 6-o'clock gap");
        }
        // First/last ticks bound the sweep exactly.
        assert!((ticks[0].angle - SPEED_START_ANGLE).abs() < 1e-6);
        let last = *ticks.last().unwrap();
        assert!((last.angle - SPEED_END_ANGLE).abs() < 1e-4);
    }

    #[test]
    fn speed_ticks_light_white_up_to_the_speed_fraction() {
        // v1 SpeedBar: active when percent <= speed/maxSpeed.
        let ticks = speed_ticks(100.0, 0.5);
        // i/75 <= 0.5 → i ≤ 37.5 → 38 white ticks, the rest gray.
        assert_eq!(ticks.iter().filter(|t| t.active).count(), 38);
        assert!(!ticks.last().unwrap().active);

        // Full speed lights every tick; zero (and clamped-negative) speed
        // lights only the start tick; over-range clamps to all-active.
        assert!(speed_ticks(100.0, 1.0).iter().all(|t| t.active));
        assert_eq!(
            speed_ticks(100.0, 0.0).iter().filter(|t| t.active).count(),
            1
        );
        assert!(speed_ticks(100.0, 2.0).iter().all(|t| t.active));
        assert_eq!(
            speed_ticks(100.0, -1.0).iter().filter(|t| t.active).count(),
            1
        );
    }

    #[test]
    fn speed_fraction_maps_avg_over_max_and_degrades_gracefully() {
        // SPEC §6.2: 2.2 GHz against a 3.6 GHz max → ~61% of the arc active.
        let f = speed_fraction(Some(2.2), Some(3.6));
        assert!((f - 2.2 / 3.6).abs() < 1e-6);
        assert!((f - 0.611).abs() < 1e-2);
        // Out-of-range ratios clamp into 0.0..=1.0.
        assert_eq!(speed_fraction(Some(5.0), Some(3.6)), 1.0);
        assert_eq!(speed_fraction(Some(0.0), Some(3.6)), 0.0);
        // Unknown or nonsensical pairs light nothing instead of panicking.
        assert_eq!(speed_fraction(None, Some(3.6)), 0.0);
        assert_eq!(speed_fraction(Some(2.2), None), 0.0);
        assert_eq!(speed_fraction(Some(2.2), Some(0.0)), 0.0);
        assert_eq!(speed_fraction(Some(f32::NAN), Some(3.6)), 0.0);
        assert_eq!(speed_fraction(Some(2.2), Some(f32::INFINITY)), 0.0);
    }

    #[test]
    fn speed_band_stays_clear_of_the_history_ring() {
        // The speed arc outer edge (0.75r) must never reach the history
        // ring inner edge (0.8r) — zero overlap between the two bands.
        let r = 133.4;
        let ticks = speed_ticks(r, 0.5);
        for tick in &ticks {
            assert!(tick.outer < HISTORY_INNER_FRACTION * r);
            assert!(tick.inner > 0.0);
        }
    }

    /// Headless painter (no GPU): galley layout is CPU-only, so glyph
    /// geometry is unit-testable without the kittest harness.
    fn label_painter() -> Painter {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::font_definitions());
        Painter::new(ctx, egui::LayerId::background(), egui::Rect::EVERYTHING)
    }

    #[test]
    fn speed_label_text_matches_v1_format() {
        // SPEC §3.2: `"{cur:.2} GHz / {max:.2} GHz"` (e.g. 2.40 GHz / 3.60 GHz).
        assert_eq!(speed_label_text(2.4, 3.6), "2.40 GHz / 3.60 GHz");
        assert_eq!(speed_label_text(11.256, 16.0), "11.26 GHz / 16.00 GHz");
        assert_eq!(speed_label_text(0.0, 0.0), "0.00 GHz / 0.00 GHz");
    }

    #[test]
    fn speed_label_glyphs_ride_symmetrically_on_the_seventy_percent_arc() {
        let r = 133.4;
        let center = egui::pos2(195.0, 175.0);
        let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
        let text = speed_label_text(2.0, 3.6);
        let glyphs = speed_label_glyphs(&label_painter(), center, r, &text, font.clone());
        assert_eq!(glyphs.len(), text.chars().count());
        let rho = SPEED_LABEL_FRACTION * r;

        for glyph in &glyphs {
            // Every baseline center rides the 0.7r mid-band arc exactly.
            let d = glyph.anchor - center;
            assert!((d.length() - rho).abs() < 1e-3);
            // Rotation follows the arc tangent: zero at 6 o'clock.
            assert!((glyph.rotation - (glyph.angle - LABEL_BOTTOM_ANGLE)).abs() < 1e-6);
            // Inside the speed arc's 90° 6-o'clock gap (±45°), so no tick is
            // overdrawn by the label.
            assert!((glyph.angle - LABEL_BOTTOM_ANGLE).abs() < 0.25 * std::f32::consts::PI);
            // Pivot math: rotating the galley-local baseline center around the
            // pivot lands the ink exactly on the arc anchor.
            let galley =
                label_painter().layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
            let local = Vec2::new(
                galley.rows[0].row.glyphs[0].pos.x
                    + galley.rows[0].row.glyphs[0].advance_width * 0.5,
                galley.rows[0].row.glyphs[0].pos.y,
            );
            let landed = glyph.pos + rotate_cw(glyph.rotation, local);
            assert!((landed - glyph.anchor).length() < 1e-3);
        }

        // Reading order: angles strictly decrease left→right along the bottom.
        for pair in glyphs.windows(2) {
            assert!(pair[0].angle > pair[1].angle);
        }
        // The run is centered on 6 o'clock: the span midpoint mirrors around
        // π/2 (slack = half the end-advance difference over 2ρ, « 1°).
        let mid = (glyphs[0].angle + glyphs[glyphs.len() - 1].angle) * 0.5;
        assert!((mid - LABEL_BOTTOM_ANGLE).abs() < 0.05);
        // The glyph nearest 6 o'clock is upright (v1 bottom-half textPath).
        let upright = glyphs
            .iter()
            .min_by(|a, b| {
                (a.angle - LABEL_BOTTOM_ANGLE)
                    .abs()
                    .total_cmp(&(b.angle - LABEL_BOTTOM_ANGLE).abs())
            })
            .unwrap();
        assert!(upright.rotation.abs() < 0.05);
    }

    #[test]
    fn speed_label_stays_clear_of_adjacent_rings() {
        // Standard (r≈133.4) and ultrawide (r≈254) dials: the label ink must
        // sit between the per-core annulus outer edge (0.6r) and the history
        // ring inner edge (0.8r), and its angular run must fit the speed
        // arc's 90° gap — at every dial size (font and ρ scale with r).
        for r in [133.4f32, 254.0] {
            let rho = SPEED_LABEL_FRACTION * r;
            let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
            let painter = label_painter();
            let text = speed_label_text(2.0, 3.6);
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
            let row = &galley.rows[0].row;
            let glyph = &row.glyphs[0];
            let ascent = glyph.font_ascent;
            // Line height bounds the descent (leading only grows the bound).
            let descent = glyph.font_height - glyph.font_ascent;

            // Radial: ink stays inside the 0.6r → 0.8r clearance band.
            assert!(rho - ascent > CORE_OUTER_FRACTION * r + 1.0);
            assert!(rho + descent < HISTORY_INNER_FRACTION * r - 1.0);

            // Angular: the full run (all advances) fits the 90° gap.
            let total: f32 = row.glyphs.iter().map(|g| g.advance_width).sum();
            assert!(total / rho < 0.45 * std::f32::consts::PI);
        }
    }

    #[test]
    fn speed_label_glyphs_degrade_gracefully() {
        let painter = label_painter();
        let font = theme::exo(11.0);
        // Empty text or a degenerate radius place nothing (no panics).
        assert!(
            speed_label_glyphs(&painter, egui::pos2(0.0, 0.0), 133.4, "", font.clone()).is_empty()
        );
        assert!(speed_label_glyphs(
            &painter,
            egui::pos2(0.0, 0.0),
            0.0,
            "2.00 GHz / 3.60 GHz",
            font
        )
        .is_empty());
    }
}
