//! CPU widget: the v1 concentric precision-instrument dial (`SPEC.md` §5.1).
//!
//! T9 landed the outer history ring: 60 usage-scaled radial bars on the
//! `0.8r → r` band over a 72-tick compass backdrop with concentric guide
//! circles. T10 lands the 270° speed arc: 76 radial tick lines on the
//! `0.65r → 0.75r` band, white up to the avg/max frequency fraction and
//! gray beyond. The inner rings (per-core annulus, temp orbit, center
//! readout) remain placeholders pending T11–T14, drawn at their final SPEC
//! band fractions so nothing overlaps the landed bands.
//!
//! Monochrome only (T7): foregrounds are `PRIMARY` white or gray guide
//! tiers on the `#242424` canvas.

use eframe::egui::accesskit;
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use ott_core::{RingBuffer, TempReading};

use crate::{format, theme};

/// Number of samples retained in the history ring (and history bars, §5.1).
pub const HISTORY_SAMPLES: usize = 60;
/// Dots in the temp orbit (one per sample; the oldest is replaced).
pub const TEMP_SLOTS: usize = 12;
/// Radial graduation ticks behind the history ring (every 5°, §5.1).
pub const COMPASS_TICKS: usize = 72;
/// History samples kept at full opacity; older bars fade out (§5.1: bars
/// older than the most recent 45 samples fade to transparent).
pub const FADE_KEEP: usize = 45;
/// History-ring band as fractions of the dial radius (`0.8r → r`, §5.1).
pub const HISTORY_INNER_FRACTION: f32 = 0.8;
pub const HISTORY_OUTER_FRACTION: f32 = 1.0;
/// Speed-arc band as fractions of the dial radius (`0.65r → 0.75r`, §5.1).
pub const SPEED_INNER_FRACTION: f32 = 0.65;
pub const SPEED_OUTER_FRACTION: f32 = 0.75;
/// Radial tick lines of the speed arc: 75 segments → 76 ticks (§5.1).
pub const SPEED_SEGMENTS: usize = 75;
pub const SPEED_TICKS: usize = SPEED_SEGMENTS + 1;
/// Speed-arc sweep: 270° from `0.75π` to `2.25π` (v1 `CpuSpeedGraph`); the
/// remaining 90° gap sits at 6 o'clock, where the curved GHz label lands (T14).
pub const SPEED_START_ANGLE: f32 = 0.75 * std::f32::consts::PI;
pub const SPEED_END_ANGLE: f32 = 2.25 * std::f32::consts::PI;
/// Placeholder temperature-arc mapping floor/ceiling (°C).
const TEMP_MIN_C: f32 = 30.0;
const TEMP_MAX_C: f32 = 100.0;
/// Muted dash color for the `TempReading::Unavailable` state.
const TEMP_MUTED: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
/// v1 `anglePadding`: angular inset on each side of every history bar.
const BAR_ANGLE_PADDING: f32 = 0.005;
/// Arc samples per history-bar edge (keeps chord sagitta sub-pixel).
const BAR_ARC_STEPS: usize = 4;
/// v1 dial canvas: `viewBox 0 0 300 300` with `r = 145` (`cpu/graph/index.tsx`).
const VIEWBOX: f32 = 300.0;
const VIEWBOX_RADIUS: f32 = 145.0;
/// v1 `Widget.getContentSize` inset (§4.2): the content box is the pixel
/// rect minus 20px width / 24px height; the dial draws inside it, centered.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
/// Placeholder inner-ring radii as fractions of `r` — the final SPEC §5.1
/// band midpoints (contents land in T11–T14; fractions keep the placeholders
/// clear of the landed T9/T10 bands).
const CORE_RING_FRACTION: f32 = 0.5;
const TEMP_RING_FRACTION: f32 = 0.3;

/// Rolling CPU usage + temperature history for the dial widget.
///
/// Kept outside the widget draw function so history persists across frames.
/// The **app** pushes a sample only when a new telemetry snapshot arrives
/// (never on plain repaints); painting is read-only.
#[derive(Debug, Clone)]
pub struct CpuHistory {
    samples: RingBuffer<f32>,
    /// Per-sample temps for the orbit (newest replaces the oldest).
    temps: RingBuffer<Option<f32>>,
}

impl Default for CpuHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuHistory {
    /// Create an empty history.
    pub fn new() -> Self {
        Self {
            samples: RingBuffer::with_capacity(HISTORY_SAMPLES),
            temps: RingBuffer::with_capacity(TEMP_SLOTS),
        }
    }

    /// Push a new 0.0..=1.0 CPU sample and its temp reading.
    pub fn push(&mut self, overall: f32, temp: TempReading) {
        self.samples.push(overall.clamp(0.0, 1.0));
        self.temps.push(temp.celsius().filter(|c| c.is_finite()));
    }

    /// Number of CPU samples currently buffered.
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Chronological samples (oldest → newest). Copies out; cheap (≤60 f32).
    pub fn samples(&self) -> Vec<f32> {
        self.samples.iter().copied().collect()
    }

    /// Chronological temps (oldest → newest); `None` where unavailable.
    pub fn temps(&self) -> Vec<Option<f32>> {
        self.temps.iter().copied().collect()
    }
}

/// Paint the CPU annulus into `rect` (read-only w.r.t. history: the caller
/// pushes new samples when fresh telemetry arrives, not on repaints).
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &ott_core::CpuSnapshot,
    history: &CpuHistory,
) {
    let dial = dial_geometry(rect);
    let center = dial.center;
    let radius = dial.radius;

    // T9: outer history ring — 60 usage-scaled bars over the compass backdrop.
    paint_history_ring(painter, center, radius, &history.samples());
    // T10: speed arc — 76 radial ticks on the 0.65r → 0.75r band over the
    // 270° sweep, white up to avg/max frequency.
    paint_speed_arc(painter, center, radius, snapshot);
    // Placeholder inner rings at their final §5.1 band midpoints (T11–T14
    // refine the contents).
    paint_core_arcs(
        painter,
        center,
        radius * CORE_RING_FRACTION,
        &snapshot.per_core,
    );
    paint_temp_ring(painter, center, radius * TEMP_RING_FRACTION, snapshot.temp);
    paint_readout(ctx, painter, center, snapshot);
}

// ---------------------------------------------------------------------------
// Dial geometry (pure, unit-testable — SPEC §4.2 / §5.1)
// ---------------------------------------------------------------------------

/// The dial canvas inside a widget rect: center and instrument radius `r`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DialGeometry {
    /// Dial center (the rect center — the §4.2 content inset is symmetric).
    pub center: Pos2,
    /// Instrument radius `r` in points (v1 `r = 145` in the 300px viewBox).
    pub radius: f32,
}

/// Dial canvas geometry for a widget rect: the dial draws inside the §4.2
/// content box (pixel rect − 20px width / −24px height), centered, scaled by
/// the v1 `r = 145 / viewBox 300` ratio.
fn dial_geometry(rect: Rect) -> DialGeometry {
    let content = Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    );
    let side = content.width().min(content.height());
    DialGeometry {
        center: rect.center(),
        radius: (side * VIEWBOX_RADIUS / VIEWBOX).max(12.0),
    }
}

/// One history-bar sector: pure geometry so the ring is unit-testable
/// without a GPU (SPEC §6.3 dial assertions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryBar {
    /// Sector angles (radians; 0 = 3 o'clock, clockwise on screen).
    pub start: f32,
    pub end: f32,
    /// Band inner radius (`0.8r`) and the usage-scaled fill outer radius.
    pub inner: f32,
    pub fill_outer: f32,
    /// Sample usage (0.0..=1.0) and fade alpha (1.0 while young).
    pub usage: f32,
    pub alpha: f32,
}

/// The history-bar sectors for `samples` (oldest → newest), one per sample.
///
/// Placement is deterministic for headless snapshots: the newest sample sits
/// at 12 o'clock (`-π/2`) and older samples trail counter-clockwise — the v1
/// write head advances clockwise, so the bar body trails behind it.
pub fn history_bars(r: f32, samples: &[f32]) -> Vec<HistoryBar> {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = (HISTORY_OUTER_FRACTION - HISTORY_INNER_FRACTION) * r;
    let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
    let n = samples.len();
    (0..n)
        .map(|i| {
            let age = n - 1 - i;
            let mid = -std::f32::consts::FRAC_PI_2 - age as f32 * seg;
            let usage = samples[i].clamp(0.0, 1.0);
            HistoryBar {
                start: mid - seg * 0.5 + BAR_ANGLE_PADDING,
                end: mid + seg * 0.5 - BAR_ANGLE_PADDING,
                inner,
                fill_outer: inner + band * usage,
                usage,
                alpha: fade_alpha(age),
            }
        })
        .collect()
}

/// Fade alpha for a bar of `age` samples (0 = newest).
///
/// The most recent [`FADE_KEEP`] samples stay opaque; older bars ramp
/// linearly to transparent across the remaining slots. v1 uses a 5s CSS
/// `cpu-fade-out` transition; the age ramp keeps headless snapshots
/// deterministic without a wall clock.
pub fn fade_alpha(age: usize) -> f32 {
    let keep = FADE_KEEP.min(HISTORY_SAMPLES);
    if age < keep {
        1.0
    } else {
        let span = HISTORY_SAMPLES.saturating_sub(keep).max(1) as f32;
        ((HISTORY_SAMPLES.saturating_sub(age)) as f32 / span).clamp(0.0, 1.0)
    }
}

/// One radial graduation tick of the compass backdrop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompassTick {
    /// Tick angle (radians; 0 = 3 o'clock, clockwise on screen).
    pub angle: f32,
    /// Inner/outer ends of the tick line (outer is always the band edge `r`).
    pub inner: f32,
    pub outer: f32,
    /// Every 3rd tick is a longer, brighter major graduation.
    pub major: bool,
}

/// The 72-tick compass backdrop (SPEC §5.1 / v1 `CpuHistoryGraphBackground`):
/// a tick every 5°, every 3rd one a longer major tick starting at ¾ of the
/// band (minor ticks at ⅞).
pub fn compass_ticks(r: f32) -> Vec<CompassTick> {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = r - inner;
    let step = std::f32::consts::TAU / COMPASS_TICKS as f32;
    (0..COMPASS_TICKS)
        .map(|i| {
            let major = i % 3 == 0;
            let from_inner = if major { 0.75 } else { 0.875 };
            CompassTick {
                angle: step * i as f32,
                inner: inner + band * from_inner,
                outer: r,
                major,
            }
        })
        .collect()
}

/// Concentric guide circles of the history ring (SPEC §5.1): inner boundary,
/// quarter- and half-band guides, outer boundary.
pub fn history_guide_circles(r: f32) -> [(f32, Color32); 4] {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = r - inner;
    [
        (inner, theme::CPU_DIVIDER),
        (inner + band * 0.25, theme::GUIDE_SECONDARY),
        (inner + band * 0.5, theme::GUIDE_SECONDARY),
        (r, theme::GUIDE_PRIMARY),
    ]
}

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

/// Point at `angle` (0 = 3 o'clock, clockwise on screen) and `radius` from
/// `center`.
fn radial(center: Pos2, angle: f32, radius: f32) -> Pos2 {
    center + Vec2::new(angle.cos(), angle.sin()) * radius
}

/// Sample color: the v1 monochrome HUD paints every usage stroke in
/// `PRIMARY` white (pastel accents removed in T7).
fn usage_color(_fraction: f32) -> Color32 {
    theme::PRIMARY
}

/// Outer history ring (SPEC §5.1): the 72-tick compass backdrop with its
/// concentric guide circles first, then the 60 usage-scaled annulus-sector
/// bars on top — v1 draws `CpuHistoryGraphBackground` before
/// `CpuHistoryGraphBars`, so the backdrop sits behind the bars.
fn paint_history_ring(painter: &egui::Painter, center: Pos2, radius: f32, samples: &[f32]) {
    // Compass backdrop: a radial graduation every 5°, every 3rd one a longer
    // major tick (1px SVG-default strokes, v1 SCSS).
    for tick in compass_ticks(radius) {
        let color = if tick.major {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        painter.line_segment(
            [
                radial(center, tick.angle, tick.inner),
                radial(center, tick.angle, tick.outer),
            ],
            Stroke::new(1.0, color),
        );
    }

    // Concentric guides: inner/outer boundary circles plus the quarter- and
    // half-band guides of the ring.
    for (guide_radius, color) in history_guide_circles(radius) {
        painter.circle_stroke(center, guide_radius, Stroke::new(1.0, color));
    }

    // History bars: one annulus sector per sample, filled outward by usage,
    // white with older samples faded (v1 `.cpu-history-bar` + `cpu-fade-out`).
    for bar in history_bars(radius, samples) {
        if bar.fill_outer <= bar.inner {
            continue; // Zero-usage sample: nothing to paint.
        }
        let color = theme::PRIMARY.gamma_multiply(bar.alpha);
        painter.add(PathShape::convex_polygon(
            annulus_sector_points(center, &bar),
            color,
            PathStroke::NONE,
        ));
    }
}

/// Closed polygon of one history-bar annulus sector: the inner arc
/// (`start → end`), a radial jump, then the outer arc (`end → start`); the
/// starting radial edge closes it. The arcs make the polygon very slightly
/// concave, but the deviation is sub-pixel at bar scale (~0.01px at r=145),
/// so epaint's convex fan tessellation is visually exact.
fn annulus_sector_points(center: Pos2, bar: &HistoryBar) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(2 * (BAR_ARC_STEPS + 1));
    for i in 0..=BAR_ARC_STEPS {
        let angle = bar.start + (bar.end - bar.start) * (i as f32 / BAR_ARC_STEPS as f32);
        points.push(radial(center, angle, bar.inner));
    }
    for i in (0..=BAR_ARC_STEPS).rev() {
        let angle = bar.start + (bar.end - bar.start) * (i as f32 / BAR_ARC_STEPS as f32);
        points.push(radial(center, angle, bar.fill_outer));
    }
    points
}

/// Speed arc (SPEC §5.1 / v1 `CpuSpeedGraph` + `SpeedBar`): 76 radial 1px
/// tick lines on the `0.65r → 0.75r` band spanning 270° (`0.75π → 2.25π`,
/// gap at 6 o'clock). Ticks at or below the avg/max frequency fraction are
/// `PRIMARY` white; the rest stay `GUIDE_PRIMARY` gray (v1 `.cpu-speed-bar`
/// inactive). The band sits strictly inside the T9 history ring (0.8r) with
/// no overlap.
fn paint_speed_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let fraction = speed_fraction(snapshot.avg_freq_ghz, snapshot.max_freq_ghz);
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

/// Inner per-core radial arcs: one segment per core around a ring.
fn paint_core_arcs(painter: &egui::Painter, center: Pos2, radius: f32, per_core: &[f32]) {
    if per_core.is_empty() {
        return;
    }
    let n = per_core.len() as f32;
    let seg = std::f32::consts::TAU / n;
    let gap = seg * 0.3;
    for (i, core) in per_core.iter().enumerate() {
        let mid = -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) * seg;
        let a0 = mid - seg * 0.5 + gap * 0.5;
        // The arc sweeps only the used fraction of its segment slot.
        let sweep = seg * core.clamp(0.0, 1.0);
        if sweep > 0.0 {
            painter.add(PathShape::line(
                arc_points(center, radius, a0, a0 + sweep),
                PathStroke::new(6.0, usage_color(*core)),
            ));
        }
    }
}

/// Inner temperature ring; muted when the reading is unavailable.
fn paint_temp_ring(painter: &egui::Painter, center: Pos2, radius: f32, temp: TempReading) {
    match temp.celsius().filter(|c| c.is_finite()) {
        Some(c) => {
            let t = ((c - TEMP_MIN_C) / (TEMP_MAX_C - TEMP_MIN_C)).clamp(0.0, 1.0);
            painter.add(PathShape::line(
                arc_points(
                    center,
                    radius,
                    -std::f32::consts::FRAC_PI_2,
                    3.0 * std::f32::consts::FRAC_PI_2,
                ),
                PathStroke::new(2.0, Color32::from_rgb(0x33, 0x33, 0x33)),
            ));
            painter.add(PathShape::line(
                arc_points(
                    center,
                    radius,
                    -std::f32::consts::FRAC_PI_2,
                    -std::f32::consts::FRAC_PI_2 + t * 2.0 * std::f32::consts::PI,
                ),
                PathStroke::new(2.0, theme::PRIMARY),
            ));
        }
        None => {
            // Dashed muted ring: 24 short segments with gaps.
            painter.add(PathShape::line(
                arc_points(
                    center,
                    radius,
                    -std::f32::consts::FRAC_PI_2,
                    3.0 * std::f32::consts::FRAC_PI_2,
                ),
                PathStroke::new(2.0, Color32::from_rgb(0x33, 0x33, 0x33)),
            ));
            let dashes = 24;
            for i in 0..dashes {
                let a0 = -std::f32::consts::FRAC_PI_2
                    + (i as f32 / dashes as f32) * std::f32::consts::TAU;
                let a1 = a0 + 0.5 * std::f32::consts::TAU / dashes as f32;
                painter.add(PathShape::line(
                    arc_points(center, radius, a0, a1),
                    PathStroke::new(2.0, TEMP_MUTED),
                ));
            }
        }
    }
}

/// Center readout: big `%`, then `GHz` and `°C`/`—` lines.
fn paint_readout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    center: Pos2,
    snapshot: &ott_core::CpuSnapshot,
) {
    let percent = format::format_percent(snapshot.overall);
    let ghz = format::format_ghz(snapshot.avg_freq_ghz);
    let temp = format::format_temp_celsius(snapshot.temp);

    readout_line(
        ctx,
        painter,
        center + Vec2::new(0.0, -16.0),
        percent.clone(),
        FontId::proportional(28.0),
        theme::PRIMARY,
    );
    readout_line(
        ctx,
        painter,
        center + Vec2::new(0.0, 8.0),
        ghz.clone(),
        FontId::proportional(13.0),
        theme::PRIMARY,
    );
    readout_line(
        ctx,
        painter,
        center + Vec2::new(0.0, 24.0),
        temp.clone(),
        FontId::proportional(13.0),
        theme::PRIMARY,
    );

    // A single labeled node describing the whole readout keeps the widget
    // self-describing for assistive tech and headless semantic assertions.
    ctx.accesskit_node_builder(egui::Id::unique("cpu_annulus_readout"), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(format!("CPU {percent} {ghz} {temp}"));
    });
}

/// Paint one readout line and register it as an accessibility label node.
fn readout_line(
    ctx: &egui::Context,
    painter: &egui::Painter,
    pos: Pos2,
    text: String,
    font: FontId,
    color: Color32,
) {
    let id = egui::Id::unique(("cpu_readout_line", text.clone()));
    ctx.accesskit_node_builder(id, |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&text);
    });
    painter.text(pos, egui::Align2::CENTER_CENTER, text, font, color);
}

/// Approximate a circular arc from angle `a0` to `a1` (radians, clockwise in
/// screen space) with line segments.
fn arc_points(center: Pos2, radius: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let span = (a1 - a0).abs();
    let steps = ((span / 0.05).ceil() as usize).clamp(2, 256);
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            center + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_pushes_and_keeps_order() {
        let mut h = CpuHistory::new();
        h.push(0.1, TempReading::Celsius(55.0));
        h.push(0.9, TempReading::Unavailable);
        assert_eq!(h.samples().len(), 2);
        assert!((h.samples()[0] - 0.1).abs() < f32::EPSILON);
        assert!((h.samples()[1] - 0.9).abs() < f32::EPSILON);
        // Per-sample temps ride along for the T12 temp orbit.
        assert_eq!(h.temps(), vec![Some(55.0), None]);
    }

    #[test]
    fn history_clamps_values() {
        let mut h = CpuHistory::new();
        h.push(1.5, TempReading::Unavailable);
        h.push(-0.2, TempReading::Unavailable);
        assert!((h.samples()[0] - 1.0).abs() < f32::EPSILON);
        assert!((h.samples()[1] - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn history_caps_at_sixty_samples() {
        let mut h = CpuHistory::new();
        for i in 0..100 {
            h.push(i as f32 / 100.0, TempReading::Unavailable);
        }
        assert_eq!(h.samples().len(), HISTORY_SAMPLES);
        // Oldest retained sample is the 41st push.
        assert!((h.samples()[0] - 0.40).abs() < f32::EPSILON);
    }

    #[test]
    fn usage_color_is_monochrome_white() {
        // T7: pastel accent + alert hues are gone — every usage tier is white.
        assert_eq!(usage_color(0.5), theme::PRIMARY);
        assert_eq!(usage_color(0.90), theme::PRIMARY);
        assert_eq!(usage_color(0.95), theme::PRIMARY);
    }

    #[test]
    fn arc_points_endpoints_match_angles() {
        let c = egui::pos2(0.0, 0.0);
        let pts = arc_points(c, 10.0, 0.0, std::f32::consts::FRAC_PI_2);
        assert!((pts[0].x - 10.0).abs() < 1e-3);
        assert!(pts[0].y.abs() < 1e-3);
        assert!(pts.last().unwrap().x.abs() < 1e-3);
        assert!((pts.last().unwrap().y - 10.0).abs() < 1e-3);
    }

    // -- T9: outer history ring geometry (SPEC §5.1) -------------------------

    #[test]
    fn history_bars_are_sixty_sectors_on_the_eighty_percent_band() {
        let r = 100.0;
        let samples = vec![0.5; HISTORY_SAMPLES];
        let bars = history_bars(r, &samples);
        assert_eq!(bars.len(), HISTORY_SAMPLES);

        let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
        for bar in &bars {
            // Exact 0.8r → r band: inner edge at 0.8r, fill never exceeds r.
            assert!((bar.inner - 0.8 * r).abs() < 1e-4);
            assert!(bar.fill_outer >= bar.inner - 1e-4);
            assert!(bar.fill_outer <= r + 1e-4);
            // 50% usage fills half the band outward from the inner edge.
            assert!((bar.fill_outer - (0.8 * r + 0.2 * r * 0.5)).abs() < 1e-4);
            // Each sector spans 2π/60 minus the 0.005 rad padding per side.
            let span = bar.end - bar.start;
            assert!((span - (seg - 2.0 * BAR_ANGLE_PADDING)).abs() < 1e-4);
        }

        // Newest sample sits at 12 o'clock; older bars trail counter-clockwise.
        let newest = bars.last().unwrap();
        let mid = (newest.start + newest.end) * 0.5;
        assert!((mid - -std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        let oldest = &bars[0];
        let oldest_mid = (oldest.start + oldest.end) * 0.5;
        let expected_oldest = -std::f32::consts::FRAC_PI_2 - (HISTORY_SAMPLES as f32 - 1.0) * seg;
        // Compare modulo 2π (the ring wraps).
        let diff = (oldest_mid - expected_oldest).rem_euclid(std::f32::consts::TAU);
        assert!(diff.min(std::f32::consts::TAU - diff) < 1e-3);
    }

    #[test]
    fn compass_backdrop_has_seventy_two_ticks_with_major_graduations() {
        let r = 100.0;
        let ticks = compass_ticks(r);
        assert_eq!(ticks.len(), COMPASS_TICKS);
        assert_eq!(ticks.iter().filter(|t| t.major).count(), 24);

        let inner = HISTORY_INNER_FRACTION * r;
        let band = r - inner;
        let step = std::f32::consts::TAU / COMPASS_TICKS as f32;
        for (i, tick) in ticks.iter().enumerate() {
            assert_eq!(tick.major, i % 3 == 0);
            // Ticks run from their inner end out to the band edge r.
            assert!((tick.outer - r).abs() < 1e-4);
            // Majors start at ¾ of the band, minors at ⅞ (v1 background.tsx).
            let expected_inner = inner + band * if i % 3 == 0 { 0.75 } else { 0.875 };
            assert!((tick.inner - expected_inner).abs() < 1e-4);
            // One tick every 5°, starting at 3 o'clock.
            assert!((tick.angle - step * i as f32).abs() < 1e-4);
        }
    }

    #[test]
    fn history_guide_circles_match_spec_radii_and_colors() {
        let r = 100.0;
        let inner = HISTORY_INNER_FRACTION * r;
        let band = r - inner;
        let expected = [
            (inner, theme::CPU_DIVIDER),
            (inner + band * 0.25, theme::GUIDE_SECONDARY),
            (inner + band * 0.5, theme::GUIDE_SECONDARY),
            (r, theme::GUIDE_PRIMARY),
        ];
        let circles = history_guide_circles(r);
        assert_eq!(circles.len(), expected.len());
        for (got, want) in circles.iter().zip(expected) {
            assert!((got.0 - want.0).abs() < 1e-4);
            assert_eq!(got.1, want.1);
        }
    }

    #[test]
    fn fade_alpha_keeps_recent_samples_opaque_and_fades_older_ones() {
        assert_eq!(fade_alpha(0), 1.0);
        assert_eq!(fade_alpha(FADE_KEEP - 1), 1.0);
        // The fade starts exactly at the first over-age sample and ramps to
        // (nearly) transparent at the oldest slot, monotonically with age.
        assert!((fade_alpha(FADE_KEEP) - 1.0).abs() < 1e-6);
        let mut prev = f32::MAX;
        for age in 0..HISTORY_SAMPLES {
            let alpha = fade_alpha(age);
            assert!(alpha <= prev + 1e-6);
            assert!((0.0..=1.0).contains(&alpha));
            prev = alpha;
        }
        assert!(fade_alpha(HISTORY_SAMPLES - 1) < 0.1);
    }

    #[test]
    fn annulus_sector_points_stay_within_the_bar_band() {
        let center = egui::pos2(10.0, 20.0);
        let bar = history_bars(100.0, &[0.5])[0];
        let points = annulus_sector_points(center, &bar);
        assert_eq!(points.len(), 2 * (BAR_ARC_STEPS + 1));
        for p in &points {
            let d = *p - center;
            let dist = (d.x * d.x + d.y * d.y).sqrt();
            assert!(dist >= bar.inner - 1e-3);
            assert!(dist <= bar.fill_outer + 1e-3);
        }
    }

    // -- T10: speed arc geometry (SPEC §5.1) ---------------------------------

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
        assert!((step - 0.02 * std::f32::consts::PI).abs() < 1e-6); // 3.6° per tick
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

    #[test]
    fn dial_geometry_applies_the_content_inset() {
        // 300×300 widget rect → 280×276 content box (§4.2 inset) → the v1
        // r=145/300 viewBox ratio scaled to the content side.
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(300.0, 300.0));
        let dial = dial_geometry(rect);
        assert!((dial.center.x - 150.0).abs() < 1e-4);
        assert!((dial.center.y - 150.0).abs() < 1e-4);
        assert!((dial.radius - 145.0 * 276.0 / 300.0).abs() < 1e-3);
    }
}
