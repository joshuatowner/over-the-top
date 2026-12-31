//! Speed arc and curved bottom GHz label (SPEC §5.1 / v1 `CpuSpeedGraph`,
//! `SpeedBar`, `SpeedLabel`): 76 radial ticks on the `0.65r → 0.75r` band,
//! white up to the lagged interpolated avg/max frequency fraction, with the
//! `"{cur:.2} GHz / {max:.2} GHz"` run curved along the `0.7r` bottom arc.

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
/// Speed-label arc radius: the speed band midpoint `(0.65r + 0.75r) / 2`
/// (v1 `SpeedLabel` path radius).
pub const SPEED_LABEL_FRACTION: f32 = 0.7;
/// v1 `.cpu-speed-label`: 12px Exo regular in the 300-unit viewBox, scaled
/// with the dial like the other readout runs.
pub(super) const SPEED_LABEL_SIZE_VIEWBOX: f32 = 12.0;
/// 6 o'clock (screen-down) in the y-down angle convention: the midpoint of
/// the speed arc's 90° gap, where the curved label is centered.
pub(super) const LABEL_BOTTOM_ANGLE: f32 = 0.5 * std::f32::consts::PI;

/// One radial tick line of the speed-arc band (v1 `SpeedBar`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedTick {
    /// Tick angle (radians; 0 = 3 o'clock, clockwise on screen).
    pub angle: f32,
    /// Inner/outer ends of the 1px tick line (`0.65r` / `0.75r`).
    pub inner: f32,
    pub outer: f32,
    /// Position along the 270° sweep (`i / 75`).
    pub percent: f32,
    /// White when `percent` is at or below the speed fraction AND the
    /// fraction is positive; a zero fraction (no live clock — the macOS
    /// static-clock degrade) keeps every tick gray (F2).
    pub active: bool,
}

/// The 76 speed-arc ticks: 75 segments evenly spaced over the 270° sweep,
/// each active (white) when its `percent` is at or below `fraction` (v1
/// `percent <= speed/maxSpeed`) — except a zero `fraction`, which keeps the
/// ENTIRE arc dark (F2: `0.0 <= 0.0` used to light a lone tick 0, implying
/// a measured 0% speed where the live clock is merely unknown).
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
                // F2: a zero fraction (unknown live clock, e.g. the macOS
                // static-clock degrade) keeps the whole arc dark — `0.0 <=
                // 0.0` must not light a lone tick 0.
                active: fraction > 0.0 && percent <= fraction,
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

/// DF7: the bare rated-max run for hosts that expose no live clock (the
/// macOS static-clock degrade): `"{max:.2} GHz"` — the honest ceiling
/// alone in the v1 label grammar, never a fabricated pair.
pub fn speed_label_max_text(max_ghz: f32) -> String {
    format!("{max_ghz:.2} GHz")
}

/// DF7: the curved-label run for a CPU sample, as a pure decision:
/// * a live `avg` + finite `max` → the full `"{cur} GHz / {max} GHz"`
///   pair (SPEC §3.2, unchanged);
/// * no `avg` (the macOS static-clock degrade: sysinfo's Apple path
///   freezes one rated-max scalar, never a live clock) + a finite `max`
///   → the bare `"{max} GHz"` rated-max run — the restored static max
///   displayed cleanly beside the dark arc (the avg stays `None`, so
///   the arc fraction is 0.0 and the `avg == max` 100% peg can never
///   come back);
/// * everything else (no max, non-finite values, a *broken* avg) →
///   `None`, the existing unknown-frequency dead label.
pub fn speed_label_run(avg_freq_ghz: Option<f32>, max_freq_ghz: Option<f32>) -> Option<String> {
    match (avg_freq_ghz, max_freq_ghz) {
        (Some(cur), Some(max)) if cur.is_finite() && max.is_finite() => {
            Some(speed_label_text(cur, max))
        }
        (None, Some(max)) if max.is_finite() => Some(speed_label_max_text(max)),
        _ => None,
    }
}

/// One glyph placed on the curved bottom speed-label arc.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedGlyph {
    /// The character this shape renders; whitespace occupies arc length but
    /// paints no ink.
    pub chr: char,
    /// Arc angle of the glyph's advance midpoint (radians; 0 = 3 o'clock,
    /// clockwise on screen). 6 o'clock (the bottom) is `π/2`.
    pub angle: f32,
    /// Arc tangent direction at [`Self::angle`] (zero at 6 o'clock, so the
    /// bottom glyph is upright and the run reads right-side-up).
    pub rotation: f32,
    /// Arc point (`0.7r` from center) the glyph's placement reference — its
    /// own ink-box center x paired with the WHOLE run's ink-box center y —
    /// lands on.
    pub anchor: Pos2,
    /// `TextShape` pivot (rotation origin) that lands the glyph's galley-local
    /// placement reference exactly on [`Self::anchor`].
    pub pos: Pos2,
}

/// Place `text` along the bottom arc of radius [`SPEED_LABEL_FRACTION`]·`radius`,
/// centered on 6 o'clock (v1 `SpeedLabel`: bottom-half `textPath`,
/// `startOffset: 50%`). Each glyph rides the arc at its advance-midpoint angle
/// and rotates to the arc tangent, so the run stays right-side-up; advances
/// come from the laid-out galley. Vertically every glyph adopts the **whole
/// run's** ink-box center y while keeping its own ink center x
/// ([`galley_ink_anchor`]): the run's ink stays optically centered on the arc
/// (PA8 — pivoting on the logical baseline parks it a cap-height low in the
/// 6-o'clock gap) **and** every glyph seats on one shared baseline instead of
/// each being individually ink-centered (PA12 — that floated the `.` of
/// `2.40` ~4px above the digits' baseline).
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
    // PA12: the shared vertical reference — the WHOLE run's ink-box center y.
    // An all-whitespace run tessellates no mesh; its glyphs paint nothing, so
    // the galley origin stands in.
    let run_ink = row.row.visuals.mesh_bounds;
    let run_ink_cy = if run_ink.is_finite() {
        run_ink.center().y
    } else {
        0.0
    };

    // Walking the string left→right walks the bottom arc counter-clockwise
    // from the viewer's left (y-down convention), so offsets subtract from π/2.
    let mut cursor = -total * 0.5;
    text.chars()
        .zip(&advances)
        .map(|(chr, &advance)| {
            let offset = cursor + advance * 0.5; // glyph center from text center
            cursor += advance;
            let angle = LABEL_BOTTOM_ANGLE - offset / rho;
            let rotation = angle - LABEL_BOTTOM_ANGLE;
            let anchor = radial(center, angle, rho);
            // This character's angular-slot x (its own ink center) paired with
            // the run's shared baseline reference y.
            let galley = painter.layout_no_wrap(chr.to_string(), font.clone(), theme::PRIMARY);
            let local = galley_ink_anchor(&galley, run_ink_cy);
            SpeedGlyph {
                chr,
                angle,
                rotation,
                anchor,
                // Rotate the galley-local reference onto the arc point.
                pos: anchor - rotate_cw(rotation, local),
            }
        })
        .collect()
}

/// Clockwise rotation of `v` by `angle` radians in the y-down screen
/// convention — the same matrix epaint applies to galley vertices around the
/// [`TextShape`] pivot (`emath::Rot2::from_angle`).
pub(super) fn rotate_cw(angle: f32, v: Vec2) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(c * v.x - s * v.y, s * v.x + c * v.y)
}

/// The galley-local placement reference for one glyph on the shared-baseline
/// arc: its own ink-box center **x** (the angular slot) paired with the WHOLE
/// run's ink-box center **y**. Sharing one y is what seats every glyph — the
/// decimal point included — on a single baseline: per-glyph ink centering
/// (PA8) centered the `.`'s tiny ink box on the arc, floating it a cap-height
/// above the digits' baseline (PA12). Whitespace tessellates no mesh; its x
/// falls back to the galley origin (it paints nothing).
fn galley_ink_anchor(galley: &egui::Galley, run_ink_cy: f32) -> Vec2 {
    let ink_cx = galley
        .rows
        .first()
        .map(|row| row.row.visuals.mesh_bounds.center().x)
        .filter(|x| x.is_finite())
        .unwrap_or(0.0);
    Vec2::new(ink_cx, run_ink_cy)
}

/// Speed arc: ticks at or below the lagged interpolated avg/max `fraction`
/// (T20) are `PRIMARY` white; the rest stay `GUIDE_PRIMARY` gray (v1
/// `.cpu-speed-bar` inactive).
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

/// Curved bottom GHz label in the speed arc's 6-o'clock gap; draws nothing
/// until an honest run exists (v1 `CpuSpeedGraph` returns null without
/// them) — the [`speed_label_run`] decision: the full pair with a live
/// avg, the bare rated max alone in the DF7 macOS static-clock state.
/// The run registers an `accesskit::Role::Label` node (painter text alone
/// never reaches the widget tree — T4 API note).
pub(super) fn paint_speed_label(
    ctx: &egui::Context,
    painter: &Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let Some(text) = speed_label_run(snapshot.avg_freq_ghz, snapshot.max_freq_ghz) else {
        return;
    };
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * radius / VIEWBOX_RADIUS);

    ctx.accesskit_node_builder(egui::Id::unique(("cpu_speed_label", &text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&text);
    });

    for glyph in speed_label_glyphs(painter, center, radius, &text, font.clone()) {
        if glyph.chr.is_whitespace() {
            continue;
        }
        let galley = painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
        let mut shape = TextShape::new(glyph.pos, galley, theme::PRIMARY);
        shape.angle = glyph.rotation;
        painter.add(shape);
    }
}
