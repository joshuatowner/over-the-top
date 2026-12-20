//! CPU widget (placeholder dial): a rolling 60-sample usage history ring,
//! a speed arc, per-core radial arcs, a temperature ring, and a center
//! `%` / `GHz` / `°C` readout, painted entirely with `epaint` shapes.
//!
//! Monochrome only (T7): foregrounds are `PRIMARY` white or gray guide
//! tiers on the `#242424` canvas.

use eframe::egui::accesskit;
use eframe::egui::epaint::{CircleShape, PathShape, PathStroke};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use ott_core::{RingBuffer, TempReading};

use crate::{format, theme};

/// Number of samples retained in the history ring.
pub const HISTORY_SAMPLES: usize = 60;
/// Dots in the temp orbit (one per sample; the oldest is replaced).
pub const TEMP_SLOTS: usize = 12;
/// Placeholder speed-arc frequency mapping floor/ceiling (GHz).
const FREQ_MIN_GHZ: f32 = 1.0;
const FREQ_MAX_GHZ: f32 = 5.0;
/// Placeholder temperature-arc mapping floor/ceiling (°C).
const TEMP_MIN_C: f32 = 30.0;
const TEMP_MAX_C: f32 = 100.0;
/// Muted dash color for the `TempReading::Unavailable` state.
const TEMP_MUTED: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);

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
    let center = rect.center();
    let radius = (rect.width().min(rect.height()) * 0.5 - 10.0).max(12.0);

    paint_history_ring(painter, center, radius, &history.samples());
    paint_speed_arc(painter, center, radius - 16.0, snapshot.avg_freq_ghz);
    paint_core_arcs(painter, center, radius - 32.0, &snapshot.per_core);
    paint_temp_ring(painter, center, radius - 44.0, snapshot.temp);
    paint_readout(ctx, painter, center, snapshot);
}

/// Sample color: the v1 monochrome HUD paints every usage stroke in
/// `PRIMARY` white (pastel accents removed in T7).
fn usage_color(_fraction: f32) -> Color32 {
    theme::PRIMARY
}

/// Outer ring: each history sample is a short arc segment around the circle,
/// colored by usage. Newest sample ends at 12 o'clock.
fn paint_history_ring(painter: &egui::Painter, center: Pos2, radius: f32, samples: &[f32]) {
    let n = HISTORY_SAMPLES as f32;
    if samples.is_empty() {
        // Empty track so the widget still reads as a ring.
        painter.add(CircleShape {
            center,
            radius,
            fill: Color32::TRANSPARENT,
            stroke: Stroke::new(8.0, Color32::from_rgb(0x33, 0x33, 0x33)),
        });
        return;
    }

    let seg = std::f32::consts::TAU / n;
    let gap = seg * 0.25;
    let m = samples.len() as f32;
    for (i, sample) in samples.iter().enumerate() {
        // Position from the right so the newest (last) sample sits at the top.
        let offset_from_newest = m - 1.0 - i as f32;
        let mid = -std::f32::consts::FRAC_PI_2 + offset_from_newest * seg;
        let a0 = mid - seg * 0.5 + gap * 0.5;
        let a1 = mid + seg * 0.5 - gap * 0.5;

        let color = usage_color(*sample);
        // Fill fraction is encoded in opacity so low usage looks subtle.
        let alpha = (0.35 + 0.65 * *sample).clamp(0.0, 1.0);
        let colored = color.gamma_multiply(alpha);

        painter.add(PathShape::line(
            arc_points(center, radius, a0, a1),
            PathStroke::new(8.0, colored),
        ));
    }
}

/// Speed arc: maps the average frequency into `FREQ_MIN_GHZ..=FREQ_MAX_GHZ`.
fn paint_speed_arc(painter: &egui::Painter, center: Pos2, radius: f32, avg_freq_ghz: Option<f32>) {
    painter.add(PathShape::line(
        arc_points(
            center,
            radius,
            -std::f32::consts::FRAC_PI_2,
            3.0 * std::f32::consts::FRAC_PI_2,
        ),
        PathStroke::new(4.0, theme::GUIDE_PRIMARY),
    ));

    if let Some(ghz) = avg_freq_ghz.filter(|g| g.is_finite()) {
        let t = ((ghz - FREQ_MIN_GHZ) / (FREQ_MAX_GHZ - FREQ_MIN_GHZ)).clamp(0.0, 1.0);
        let a1 = -std::f32::consts::FRAC_PI_2 + t * 2.0 * std::f32::consts::PI;
        painter.add(PathShape::line(
            arc_points(center, radius, -std::f32::consts::FRAC_PI_2, a1),
            PathStroke::new(4.0, theme::PRIMARY),
        ));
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
}
