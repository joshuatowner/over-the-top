//! Outer history ring (SPEC §5.1 / v1 `CpuHistoryGraph` + `bars.tsx`): 60
//! usage-scaled radial bars on v1's fixed angular slots (rotating write head,
//! T17) over a 72-tick compass backdrop with concentric guide circles, faded
//! by the T20 per-slot 5s clocks.

use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{Color32, Pos2, Stroke};

use crate::anim::FadeOut;
use crate::theme;

use super::{radial, SlotRing, HISTORY_SAMPLES};

/// Radial graduation ticks behind the history ring (every 5°, §5.1).
pub const COMPASS_TICKS: usize = 72;
/// History samples kept at full opacity; older bars fade out (§5.1: bars
/// older than the most recent 45 samples fade to transparent).
pub const FADE_KEEP: usize = 45;
/// v1 `bars.tsx` `beginFadeIndex = numBars·0.25 + currentIndex`: on every
/// push the slot that starts its 5s fade sits a quarter of the ring ahead of
/// the write head — i.e. `HISTORY_SAMPLES - FADE_KEEP` = 15 slots past it
/// (the sample 45 samples old).
pub(super) const HIST_FADE_OFFSET: usize = HISTORY_SAMPLES - FADE_KEEP;
/// History-ring band as fractions of the dial radius (`0.8r → r`, §5.1).
pub const HISTORY_INNER_FRACTION: f32 = 0.8;
pub const HISTORY_OUTER_FRACTION: f32 = 1.0;
/// v1 `bars.tsx` render inset: `padding = 3` viewBox units pulled from
/// **both** band edges (`innerRadius + 3` / `outerRadius - 3`), so a 100%
/// spike never overdraws the guide circles or the `CPU_DIVIDER` inner
/// boundary; scaled with the dial radius like the core-bar inset.
const HISTORY_BAR_INSET_VIEWBOX: f32 = 3.0;
/// v1 `anglePadding`: angular inset on each side of every history bar.
const BAR_ANGLE_PADDING: f32 = 0.005;
/// Arc samples per history-bar edge (keeps chord sagitta sub-pixel).
const BAR_ARC_STEPS: usize = 4;

/// One history-bar sector: pure geometry so the ring is unit-testable
/// without a GPU (SPEC §6.3 dial assertions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryBar {
    /// Fixed angular slot this bar occupies (v1 `barValues` index; slot 0 =
    /// 3 o'clock, slots advance clockwise).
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

/// The history-bar sectors for `samples` (oldest → newest), one per sample,
/// placed on v1's fixed angular slots by the rotating write head.
///
/// v1 `bars.tsx` keeps `numBars` fixed slots — slot `i` spans
/// `[2πi/N, 2π(i+1)/N] ± anglePadding`, slot 0 at 3 o'clock — and a write
/// head that advances one slot clockwise per sample. `newest_slot` is the
/// fixed slot the newest sample occupies (the head's previous position);
/// older samples trail counter-clockwise one slot each. Bar alpha comes from
/// the per-slot 5s fade clocks (T20): a slot flagged a quarter ring ahead of
/// the head ramps 1 → 0 over [`FADE_DURATION_MS`](crate::anim::FADE_DURATION_MS)
/// of the caller's clock and stays at 0 (`forwards`) until the head rewrites
/// the slot.
pub fn history_bars(
    r: f32,
    samples: &[f32],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) -> Vec<HistoryBar> {
    // v1 insets the bars `padding = 3` viewBox units from BOTH band edges,
    // so a 100% spike never overdraws the guide circles or CPU_DIVIDER.
    let inset = history_bar_inset(r);
    let inner = HISTORY_INNER_FRACTION * r + inset;
    let outer = HISTORY_OUTER_FRACTION * r - inset;
    let band = outer - inner;
    let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
    let n = samples.len();
    (0..n)
        .map(|i| {
            let age = n - 1 - i;
            let slot =
                (newest_slot as isize - age as isize).rem_euclid(HISTORY_SAMPLES as isize) as usize;
            let usage = samples[i].clamp(0.0, 1.0);
            HistoryBar {
                slot,
                start: seg * slot as f32 + BAR_ANGLE_PADDING,
                end: seg * (slot as f32 + 1.0) - BAR_ANGLE_PADDING,
                inner,
                fill_outer: inner + band * usage,
                usage,
                alpha: fades[slot].alpha_at(now_ms),
            }
        })
        .collect()
}

/// The ±3 viewBox-unit history-bar inset (v1 `bars.tsx` `padding = 3`),
/// scaled with the dial radius so proportions hold at any widget size.
fn history_bar_inset(r: f32) -> f32 {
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

/// Concentric guide circles of the history ring (SPEC §5.1 / v1
/// `CpuHistoryGraphBackground`): inner `CPU_DIVIDER` boundary plus the
/// quarter- and half-band `GUIDE_SECONDARY` guides. The outer boundary
/// circle is **hidden** — the active v1 `modern` theme sets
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

/// Outer history ring (SPEC §5.1 / v1 `CpuHistoryGraph` + `bars.tsx`): the
/// 72-tick compass backdrop with its concentric guide circles first, then the
/// 60 usage-scaled annulus-sector bars on top — v1 draws
/// `CpuHistoryGraphBackground` before `CpuHistoryGraphBars`, so the backdrop
/// sits behind the bars. Bars ride v1's fixed angular slots at the rotating
/// write head position (`newest_slot`); fully faded bars paint nothing.
pub(super) fn paint_history_ring(ring: &SlotRing, samples: &[f32]) {
    // Compass backdrop: a radial graduation every 5°, every 3rd one a longer
    // major tick (1px SVG-default strokes, v1 SCSS).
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

    // Concentric guides: inner boundary plus the quarter- and half-band
    // circles (the outer boundary is hidden per v1's modern theme, T17).
    for (guide_radius, color) in history_guide_circles(ring.radius) {
        ring.painter
            .circle_stroke(ring.center, guide_radius, Stroke::new(1.0, color));
    }

    // History bars: one annulus sector per sample on its fixed slot, filled
    // outward by usage, white with older samples faded (v1
    // `.cpu-history-bar` + `cpu-fade-out` to 0 alpha, T17).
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

#[cfg(test)]
mod tests {
    use eframe::egui;
    use ott_core::TempReading;

    use crate::anim::{FADE_DURATION_MS, HEADLESS_TICK_MS};
    use crate::widgets::cpu::testutil::{no_fades, push_preseeded};
    use crate::widgets::cpu::{CpuAnims, CpuHistory};

    use super::*;

    #[test]
    fn history_bars_are_sixty_sectors_on_the_inset_band() {
        let r = 100.0;
        // T17: v1 `bars.tsx` insets the bars 3 viewBox units from BOTH band
        // edges, scaled with the dial (r/145).
        let inset = history_bar_inset(r);
        assert!((inset - 3.0 * r / 145.0).abs() < 1e-6);

        // 60 pushes: head wraps to slot 0, newest sample (push 59) at slot 59.
        let samples = vec![0.5; HISTORY_SAMPLES];
        let bars = history_bars(
            r,
            &samples,
            HISTORY_SAMPLES - 1,
            &no_fades(HISTORY_SAMPLES),
            0,
        );
        assert_eq!(bars.len(), HISTORY_SAMPLES);

        let inner = 0.8 * r + inset;
        let outer = r - inset;
        let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
        for (i, bar) in bars.iter().enumerate() {
            // Fixed angular slots (v1 getStartAngle/getEndAngle): with 60
            // pushes, push i landed on slot i — the oldest sample trails to
            // slot 0 (3 o'clock), the newest sits on slot 59.
            assert_eq!(bar.slot, i);
            assert!((bar.start - (seg * bar.slot as f32 + BAR_ANGLE_PADDING)).abs() < 1e-4);
            assert!((bar.end - (seg * (bar.slot as f32 + 1.0) - BAR_ANGLE_PADDING)).abs() < 1e-4);
            // Each sector spans 2π/60 minus the 0.005 rad padding per side.
            let span = bar.end - bar.start;
            assert!((span - (seg - 2.0 * BAR_ANGLE_PADDING)).abs() < 1e-4);
            // Inset band on BOTH edges: inner never touches the 0.8r
            // CPU_DIVIDER circle, 100% spikes never reach the band edge r.
            assert!((bar.inner - inner).abs() < 1e-4);
            assert!(bar.inner > 0.8 * r);
            // 50% usage fills half the INSET band outward from the inner edge.
            assert!((bar.fill_outer - (inner + (outer - inner) * 0.5)).abs() < 1e-4);
            assert!(bar.fill_outer <= outer + 1e-4);
        }
        // Full usage reaches exactly the inset outer edge (r − inset).
        let full = history_bars(r, &[1.0], 0, &no_fades(1), 0);
        assert!((full[0].fill_outer - outer).abs() < 1e-4);
        // …and the newest bar's mid-angle sits on slot 59 (just above 3
        // o'clock, one slot counter-clockwise of the head at slot 0).
        let newest = bars.last().unwrap();
        let mid = (newest.start + newest.end) * 0.5;
        assert!((mid - seg * (HISTORY_SAMPLES as f32 - 0.5)).abs() < 1e-4);
    }

    #[test]
    fn write_head_advances_clockwise_and_overwrites_in_order() {
        // T17 / v1 bars.tsx: the head starts at slot 0 (3 o'clock), writes
        // one slot per sample, and wraps; CpuHistory reproduces the exact
        // advance/overwrite order.
        let mut h = CpuHistory::new();
        assert_eq!(h.next_slot(), 0); // head starts at 3 o'clock
        assert_eq!(h.newest_slot(), 0); // degenerate until the first push
        for k in 1..=(2 * HISTORY_SAMPLES as u64 + 5) {
            h.push(k as f32 / 200.0, TempReading::Unavailable);
            // The head advances clockwise one slot per sample and wraps.
            assert_eq!(h.next_slot(), (k % HISTORY_SAMPLES as u64) as usize);
            assert_eq!(h.newest_slot(), ((k - 1) % HISTORY_SAMPLES as u64) as usize);
        }
        // After 125 pushes the head is at slot 5; the newest sample occupies
        // slot 124 % 60 = 4, one slot behind the head (v1 writes
        // barValues[currentIndex] BEFORE advancing).
        assert_eq!(h.next_slot(), 5);
        assert_eq!(h.newest_slot(), 4);

        // Full ring: every buffered sample owns a distinct fixed slot, and
        // consecutive ages trail counter-clockwise (slot decrements by one,
        // wrapping) — the overwrite order that lets the head re-enter slot s
        // exactly 60 pushes after it last wrote there.
        let samples = h.samples();
        assert_eq!(samples.len(), HISTORY_SAMPLES);
        let bars = history_bars(
            100.0,
            &samples,
            h.newest_slot(),
            &no_fades(HISTORY_SAMPLES),
            0,
        );
        let slots: Vec<usize> = bars.iter().map(|b| b.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), HISTORY_SAMPLES, "60 distinct slots");
        for pair in bars.windows(2) {
            assert_eq!(pair[1].slot, (pair[0].slot + 1) % HISTORY_SAMPLES);
        }
        // Oldest retained sample (push 66 → slot (66−1) mod 60 = 5) trails
        // 59 slots behind the newest (push 125 → slot 4): (4 − 59) mod 60 = 5.
        assert_eq!(bars[0].slot, 5);
        assert_eq!(bars.last().unwrap().slot, 4);
    }

    #[test]
    fn history_fades_flag_a_quarter_ring_ahead_and_target_zero() {
        // T17/T20 / v1 bars.tsx: beginFadeIndex = (numBars·0.25 + currentIndex)
        // % numBars — for the 60-slot ring, 15 slots ahead of the write head,
        // i.e. the slot holding the sample 45 samples old. FADE_KEEP is
        // exactly that age; HIST_FADE_OFFSET the flag distance.
        assert_eq!(FADE_KEEP, HISTORY_SAMPLES - HISTORY_SAMPLES / 4);
        assert_eq!(FADE_KEEP, 45);
        assert_eq!(HIST_FADE_OFFSET, 15);

        let mut anims = CpuAnims::new();
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        // Push on slot 7 at t=1000: slot 7 clears its fade (v1
        // `fading: false`) and slot (7+15) % 60 = 22 starts its 5s fade.
        anims.on_push(7, &zeroed, 1_000);
        assert!(!anims.hist_fades[7].is_active(1_000));
        assert_eq!(anims.hist_fades[7].alpha_at(1_000), 1.0);
        assert!(anims.hist_fades[22].is_active(1_000));
        // The just-flagged slot still paints at full alpha (the v1 animation
        // starts at opacity 1)…
        assert_eq!(anims.hist_fades[22].alpha_at(1_000), 1.0);
        // …and reaches EXACTLY 0.0 at the 5s mark, then stays there
        // (`forwards`) — no ghost floor.
        assert_eq!(anims.hist_fades[22].alpha_at(1_000 + FADE_DURATION_MS), 0.0);
        assert!(!anims.hist_fades[22].is_active(1_000 + FADE_DURATION_MS));
        // Neighbors stay untouched.
        assert!(!anims.hist_fades[21].is_active(1_000));
        assert!(!anims.hist_fades[23].is_active(1_000));
        // Rewriting the flagged slot clears its fade again.
        anims.on_push(22, &zeroed, 2_000);
        assert_eq!(anims.hist_fades[22].alpha_at(2_000), 1.0);
        assert!(!anims.hist_fades[22].is_active(2_000));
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
    fn history_guide_circles_hide_the_outer_boundary() {
        // T17: the active v1 `modern` theme sets
        // `.cpu-history-background-outer { display: none }` — only the inner
        // CPU_DIVIDER boundary and the quarter-/half-band guides remain.
        let r = 100.0;
        let inner = HISTORY_INNER_FRACTION * r;
        let band = r - inner;
        let expected = [
            (inner, theme::CPU_DIVIDER),
            (inner + band * 0.25, theme::GUIDE_SECONDARY),
            (inner + band * 0.5, theme::GUIDE_SECONDARY),
        ];
        let circles = history_guide_circles(r);
        assert_eq!(circles.len(), expected.len());
        for (got, want) in circles.iter().zip(expected) {
            assert!((got.0 - want.0).abs() < 1e-4);
            assert_eq!(got.1, want.1);
        }
        // No guide circle rides the outer band edge r anymore.
        assert!(circles.iter().all(|(radius, _)| *radius < r));
    }

    #[test]
    fn headless_tick_keeps_recent_opaque_and_fades_the_quarter_to_zero() {
        // T20: on the deterministic headless tick the 5s v1 fade spans
        // exactly the 15-slot quarter-ring fade window: samples younger than
        // FADE_KEEP stay fully opaque, flagged bars ramp linearly down to
        // EXACTLY 0.0 at the oldest slot (the head never sees a ghost
        // floor), and the whole ring is monotone oldest → newest.
        let mut anims = CpuAnims::new();
        let now = push_preseeded(&mut anims, HISTORY_SAMPLES);
        let samples = vec![0.5; HISTORY_SAMPLES];
        let bars = history_bars(100.0, &samples, HISTORY_SAMPLES - 1, &anims.hist_fades, now);

        let mut prev = -1.0f32;
        for (i, bar) in bars.iter().enumerate() {
            let age = HISTORY_SAMPLES - 1 - i;
            if age < FADE_KEEP {
                assert_eq!(bar.alpha, 1.0, "age {age} must stay opaque");
            } else {
                // Flagged on push (age - FADE_KEEP) + FADE_KEEP - 1 = the
                // push that aged it past FADE_KEEP; elapsed = (age - 44) ticks.
                let elapsed = (age - (FADE_KEEP - 1)) as f32 * HEADLESS_TICK_MS as f32;
                let expected = 1.0 - (elapsed / FADE_DURATION_MS as f32).clamp(0.0, 1.0);
                assert!(
                    (bar.alpha - expected).abs() < 1e-6,
                    "age {age}: got {}",
                    bar.alpha
                );
            }
            assert!(bar.alpha >= prev - 1e-6, "ring must ramp oldest → newest");
            prev = bar.alpha;
        }
        // The oldest slot lands at EXACTLY 0.0 (15 ticks × 334ms = 5010ms >
        // the 5s window) and the newest at full opacity.
        assert_eq!(bars.first().unwrap().alpha, 0.0);
        assert_eq!(bars.last().unwrap().alpha, 1.0);
    }

    #[test]
    fn annulus_sector_points_stay_within_the_bar_band() {
        let center = egui::pos2(10.0, 20.0);
        let r = 100.0;
        let inset = history_bar_inset(r);
        let bar = history_bars(r, &[0.5], 0, &no_fades(1), 0)[0];
        let points = annulus_sector_points(center, &bar);
        assert_eq!(points.len(), 2 * (BAR_ARC_STEPS + 1));
        for p in &points {
            let d = *p - center;
            let dist = (d.x * d.x + d.y * d.y).sqrt();
            // Inset band on both edges (T17): inner > 0.8r, fill ≤ r − inset.
            assert!(dist >= bar.inner - 1e-3);
            assert!(dist <= bar.fill_outer + 1e-3);
            assert!(bar.inner > 0.8 * r);
            assert!(bar.fill_outer <= r - inset + 1e-3);
        }
    }
}
