//! Outer history ring (SPEC §5.1 / v1 `CpuHistoryGraph` + `bars.tsx`):
//! usage-scaled radial bars — one per history-ring segment (O3: v1
//! `historyNumSegments: 100`) — on v1's fixed angular slots (rotating write
//! head, T17; N1: ring origin rotated to 12 o'clock, [`HISTORY_ORIGIN_RAD`])
//! over a 72-tick compass backdrop with concentric guide circles, faded by
//! the T20 per-slot 5s clocks.

use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{Color32, Pos2, Stroke};

use crate::anim::FadeOut;
use crate::theme;

use super::{radial, SlotRing};

/// Radial graduation ticks behind the history ring (every 5°, §5.1).
pub const COMPASS_TICKS: usize = 72;
/// History samples kept at full opacity for a `num_slots` ring: the newest
/// three quarters (v1 fades the oldest quarter of the ring).
pub fn fade_keep(num_slots: usize) -> usize {
    num_slots - num_slots / 4
}
/// v1 `bars.tsx` `beginFadeIndex = numBars·0.25 + currentIndex`: the slot
/// starting its 5s fade sits a quarter ring ahead of the write head.
pub(super) fn hist_fade_offset(num_slots: usize) -> usize {
    num_slots / 4
}
/// History-ring band as fractions of the dial radius (`0.8r → r`, §5.1).
pub const HISTORY_INNER_FRACTION: f32 = 0.8;
pub const HISTORY_OUTER_FRACTION: f32 = 1.0;
/// N1: the history ring's angular origin — slot 0 / the write head starts at
/// **12 o'clock** (top of the wheel, `-π/2 rad`), slots advancing clockwise
/// from the top (standard clock/instrument convention). The compass ticks
/// keep their 3-o'clock-referenced 5° grid (72 symmetric ticks, so the
/// backdrop is origin-invariant).
pub const HISTORY_ORIGIN_RAD: f32 = -std::f32::consts::FRAC_PI_2;
/// v1 `bars.tsx` render inset: `padding = 3` viewBox units pulled from
/// **both** band edges (`innerRadius + 3` / `outerRadius - 3`), so a 100%
/// spike never overdraws the guide circles or the `CPU_DIVIDER` inner
/// boundary; scaled with the dial radius like the core-bar inset.
const HISTORY_BAR_INSET_VIEWBOX: f32 = 3.0;
/// v1 `anglePadding`: angular inset on each side of every history bar.
pub(super) const BAR_ANGLE_PADDING: f32 = 0.005;
/// Arc samples per history-bar edge (keeps chord sagitta sub-pixel).
pub(super) const BAR_ARC_STEPS: usize = 4;

/// One history-bar sector: pure geometry so the ring is unit-testable
/// without a GPU (SPEC §6.3 dial assertions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryBar {
    /// Fixed angular slot this bar occupies (v1 `barValues` index; slot 0 =
    /// 12 o'clock — the [`HISTORY_ORIGIN_RAD`] ring origin — slots advance
    /// clockwise).
    pub slot: usize,
    /// Sector angles (radians; 0 = 3 o'clock, clockwise on screen).
    pub start: f32,
    pub end: f32,
    /// Inset band inner radius (`0.8r + inset`) and the usage-scaled fill
    /// outer radius (≤ `r - inset`).
    pub inner: f32,
    pub fill_outer: f32,
    /// Sample usage (0.0..=1.0) and fade alpha (1.0 while young).
    pub usage: f32,
    pub alpha: f32,
}

/// History-bar sectors for `samples` (oldest → newest), one per sample, on
/// v1's fixed angular slots: `newest_slot` holds the newest sample and older
/// ones trail counter-clockwise; alpha comes from the per-slot 5s fade
/// clocks, which hold at 0 (`forwards`) until the head rewrites the slot.
/// The ring's segment count is `fades.len()` (one fade clock per segment).
/// N1: the slot→angle mapping is rotated so slot 0 sits at the
/// [`HISTORY_ORIGIN_RAD`] origin — 12 o'clock, the top of the wheel — with
/// slots advancing clockwise from the top.
pub fn history_bars(
    r: f32,
    samples: &[f32],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) -> Vec<HistoryBar> {
    let num_slots = fades.len().max(1);
    let inset = history_bar_inset(r);
    let inner = HISTORY_INNER_FRACTION * r + inset;
    let outer = HISTORY_OUTER_FRACTION * r - inset;
    let band = outer - inner;
    let seg = std::f32::consts::TAU / num_slots as f32;
    let n = samples.len();
    (0..n)
        .map(|i| {
            let age = n - 1 - i;
            let slot =
                (newest_slot as isize - age as isize).rem_euclid(num_slots as isize) as usize;
            let usage = samples[i].clamp(0.0, 1.0);
            HistoryBar {
                slot,
                start: HISTORY_ORIGIN_RAD + seg * slot as f32 + BAR_ANGLE_PADDING,
                end: HISTORY_ORIGIN_RAD + seg * (slot as f32 + 1.0) - BAR_ANGLE_PADDING,
                inner,
                fill_outer: inner + band * usage,
                usage,
                alpha: fades[slot].alpha_at(now_ms),
            }
        })
        .collect()
}

/// The bar inset scaled with the dial radius so proportions hold at any
/// widget size.
pub(super) fn history_bar_inset(r: f32) -> f32 {
    HISTORY_BAR_INSET_VIEWBOX * r / super::VIEWBOX_RADIUS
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

/// The 72-tick compass backdrop: a tick every 5°, every 3rd a longer major
/// starting at ¾ of the band (minors at ⅞).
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

/// Concentric guide circles: the inner `CPU_DIVIDER` boundary plus
/// quarter-/half-band `GUIDE_SECONDARY` guides. The outer boundary circle is
/// **hidden** — v1's active `modern` theme sets
/// `.cpu-history-background-outer { display: none }` (T17).
pub fn history_guide_circles(r: f32) -> [(f32, Color32); 3] {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = r - inner;
    [
        (inner, theme::CPU_DIVIDER),
        (inner + band * 0.25, theme::GUIDE_SECONDARY),
        (inner + band * 0.5, theme::GUIDE_SECONDARY),
    ]
}

/// Paint order mirrors v1: compass backdrop first, usage-scaled bars on top
/// (`CpuHistoryGraphBackground` before `CpuHistoryGraphBars`); fully faded
/// bars paint nothing.
pub(super) fn paint_history_ring(ring: &SlotRing, samples: &[f32]) {
    for tick in compass_ticks(ring.radius) {
        let color = if tick.major {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        ring.painter.line_segment(
            [
                radial(ring.center, tick.angle, tick.inner),
                radial(ring.center, tick.angle, tick.outer),
            ],
            Stroke::new(1.0, color),
        );
    }

    for (guide_radius, color) in history_guide_circles(ring.radius) {
        ring.painter
            .circle_stroke(ring.center, guide_radius, Stroke::new(1.0, color));
    }

    for bar in history_bars(
        ring.radius,
        samples,
        ring.newest_slot,
        ring.fades,
        ring.now_ms,
    ) {
        if bar.fill_outer <= bar.inner || bar.alpha <= 0.0 {
            continue; // Zero-usage sample or fully faded bar: nothing to paint.
        }
        let color = theme::PRIMARY.gamma_multiply(bar.alpha);
        ring.painter.add(PathShape::convex_polygon(
            annulus_sector_points(ring.center, &bar),
            color,
            PathStroke::NONE,
        ));
    }
}

/// Closed polygon of one bar's annulus sector: the inner arc (`start → end`),
/// a radial jump, then the outer arc (`end → start`). The arcs make the
/// polygon slightly concave, but the sub-pixel deviation keeps epaint's
/// convex fan tessellation visually exact at bar scale.
pub(super) fn annulus_sector_points(center: Pos2, bar: &HistoryBar) -> Vec<Pos2> {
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
