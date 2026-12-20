//! Temp orbit (SPEC §5.1 / v1 `CpuTemperatureGraph`, T18 write head): 12 dots
//! on v1's fixed angular slots of the `0.3r` ring (the v1 inverted 0.2r–0.4r
//! band midpoint), white→`#FF0000` over 80–100°C, faded to 0 alpha past half
//! an orbit by the T20 per-slot 5s clocks.

use eframe::egui::epaint::CircleShape;
use eframe::egui::{Color32, Painter, Pos2};

use crate::anim::FadeOut;
use crate::theme;

use super::{radial, TEMP_SLOTS, VIEWBOX_RADIUS};

/// Temperature-orbit band as fractions of the dial radius. v1 passes the
/// band *inverted* (`innerRadius: r * 0.4, outerRadius: r * 0.2` —
/// `cpu/graph/index.tsx`) and rides the dot ring at its midpoint (§5.1).
pub const TEMP_ORBIT_INNER_FRACTION: f32 = 0.2;
pub const TEMP_ORBIT_OUTER_FRACTION: f32 = 0.4;
/// Temperature-orbit dot-ring radius as a fraction of `r`: the band midpoint
/// `(0.2r + 0.4r) / 2 = 0.3r` (SPEC §5.1).
pub const TEMP_ORBIT_FRACTION: f32 = 0.3;
/// v1 `MIN_TEMP_RED` / `MAX_TEMP_RED` (`temperature/index.tsx`): the
/// `WHITE_RED_GRADIENT` dot color spans 80–100°C.
const TEMP_GRADIENT_MIN_C: f32 = 80.0;
const TEMP_GRADIENT_MAX_C: f32 = 100.0;
/// v1 dot radius `r: 2` in viewBox units, scaled with the dial (like the
/// core-bar inset) so proportions hold at any widget size.
pub(super) const TEMP_DOT_RADIUS_VIEWBOX: f32 = 2.0;
/// Half an orbit (v1 `temperature/index.tsx` flags the slot
/// `currentIndex + 0.5·numDots` for `fadeOut`): dots aged this many samples
/// or older are flagged and ramp toward 0 alpha as the write head approaches
/// their slot.
const TEMP_FADE_KEEP: usize = TEMP_SLOTS / 2;
/// v1 `temperature/index.tsx` `newFades[currentIndex + 0.5·numDots]`: on
/// every push the orbit slot that starts its 5s fade sits half an orbit
/// ahead of the write head — `TEMP_FADE_KEEP` = 6 slots past it.
pub(super) const TEMP_FADE_OFFSET: usize = TEMP_FADE_KEEP;

/// One temperature-orbit dot: a sample's reading placed on its fixed angular
/// slot of the `0.3r` ring (T18 write-head model).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempDot {
    /// Fixed angular slot this dot occupies (v1 `temperatures` index; slot 0
    /// = 3 o'clock, slots advance clockwise — the orbit write head).
    pub slot: usize,
    /// Dot angle (radians; 0 = 3 o'clock, clockwise on screen): the slot's
    /// fixed angle `2π·slot/TEMP_SLOTS` (v1 render:
    /// `cos/sin(2π·index/numDots)` around the band midpoint).
    pub angle: f32,
    /// Orbit-ring radius (`0.3r`, the v1 inverted-band midpoint).
    pub radius: f32,
    /// Dot radius in points (v1 `r: 2` viewBox units, scaled with the dial).
    pub dot_radius: f32,
    /// `WHITE_RED_GRADIENT` color for the sample's temperature.
    pub color: Color32,
    /// Fade alpha: 1.0 across the newest half-orbit, ramping down for older
    /// dots (deterministic stand-in for v1's 5s `fadeOut`).
    pub alpha: f32,
}

/// The `WHITE_RED_GRADIENT` dot color for a temperature reading (v1
/// `getColorForPercentage` with `MIN_TEMP_RED`=80 / `MAX_TEMP_RED`=100):
/// ≤80°C pure `PRIMARY` white, ≥100°C pure `TEMP_HOT` `#FF0000`, linear
/// lerp between with v1's per-channel floor. Non-finite readings read as
/// white instead of panicking.
pub fn temp_gradient_color(temp_c: f32) -> Color32 {
    if !temp_c.is_finite() {
        return theme::PRIMARY;
    }
    let t = ((temp_c - TEMP_GRADIENT_MIN_C) / (TEMP_GRADIENT_MAX_C - TEMP_GRADIENT_MIN_C))
        .clamp(0.0, 1.0);
    // v1 floors each channel: white (255,255,255) → red (255,0,0).
    let cool = (255.0 * (1.0 - t)).floor() as u8;
    Color32::from_rgb(255, cool, cool)
}

/// The temperature-orbit dots for buffered per-sample temps (oldest →
/// newest), one dot per *available* sample, placed on v1's fixed angular
/// slots by the rotating orbit write head.
///
/// v1 `temperature/index.tsx` keeps `numDots` fixed slots — slot `i` at
/// angle `2π·i/N` (slot 0 at 3 o'clock, slots advance clockwise) — and a
/// write head that advances one slot clockwise per sample. `newest_slot` is
/// the fixed slot the newest sample occupies (the head's previous position);
/// older dots trail counter-clockwise one slot each. Dot alpha comes from
/// the per-slot 5s fade clocks (T20): a slot flagged half an orbit ahead of
/// the head ramps 1 → 0 over [`FADE_DURATION_MS`](crate::anim::FADE_DURATION_MS)
/// of the caller's clock and stays at 0 (`forwards`) until the head rewrites
/// the slot. `TempReading::Unavailable` (and non-finite) samples emit **no**
/// dot — graceful absence, never a placeholder ring.
pub fn temp_dots(
    r: f32,
    temps: &[Option<f32>],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) -> Vec<TempDot> {
    // Only the newest TEMP_SLOTS readings form the orbit (the history ring
    // already caps this; the slice is defensive for direct callers).
    let window = &temps[temps.len().saturating_sub(TEMP_SLOTS)..];
    let n = window.len();
    let orbit_radius = TEMP_ORBIT_FRACTION * r;
    let dot_radius = TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
    let step = std::f32::consts::TAU / TEMP_SLOTS as f32;
    window
        .iter()
        .enumerate()
        .filter_map(|(i, &temp)| {
            let temp = match temp {
                Some(t) if t.is_finite() => t,
                _ => return None, // Unavailable sample: no dot (graceful).
            };
            let age = n - 1 - i;
            let slot =
                (newest_slot as isize - age as isize).rem_euclid(TEMP_SLOTS as isize) as usize;
            Some(TempDot {
                slot,
                angle: step * slot as f32,
                radius: orbit_radius,
                dot_radius,
                color: temp_gradient_color(temp),
                alpha: fades[slot].alpha_at(now_ms),
            })
        })
        .collect()
}

/// Temperature orbit (SPEC §5.1 / v1 `CpuTemperatureGraph` + T18 write head):
/// one dot per available sample on its fixed angular slot of the `0.3r` ring
/// — white below 80°C, lerping to `#FF0000` at 100°C — faded to **0 alpha**
/// past half an orbit (v1 `fadeOut`: opacity 1 → 0, `forwards`).
/// `TempReading::Unavailable` samples emit no dot: graceful absence, no
/// placeholder ring (T12 removes the old muted-dash placeholder; v1 has no
/// unavailable state to mirror).
pub(super) fn paint_temp_orbit(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    temps: &[Option<f32>],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) {
    for dot in temp_dots(radius, temps, newest_slot, fades, now_ms) {
        if dot.alpha <= 0.0 {
            continue; // Fully faded out: nothing visible to paint.
        }
        painter.add(CircleShape::filled(
            radial(center, dot.angle, dot.radius),
            dot.dot_radius,
            dot.color.gamma_multiply(dot.alpha),
        ));
    }
}

#[cfg(test)]
mod tests {
    use ott_core::TempReading;

    use crate::anim::{FADE_DURATION_MS, HEADLESS_TICK_MS};
    use crate::widgets::cpu::history::HIST_FADE_OFFSET;
    use crate::widgets::cpu::testutil::{no_fades, push_preseeded};
    use crate::widgets::cpu::{CpuAnims, CpuHistory, HISTORY_SAMPLES};

    use super::*;

    #[test]
    fn temp_dots_are_twelve_fixed_slots_from_three_oclock() {
        let r = 133.4;
        // 12 pushes: the orbit head wrapped back to slot 0, so the newest
        // sample (push 11) sits on slot 11 and every sample owns a distinct
        // fixed slot.
        let temps: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|i| Some(50.0 + i as f32)).collect();
        let dots = temp_dots(r, &temps, TEMP_SLOTS - 1, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS);

        let step = std::f32::consts::TAU / TEMP_SLOTS as f32;
        let dot_radius = TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
        for (i, dot) in dots.iter().enumerate() {
            // v1 render: slot i rides angle 2π·i/12 — slot 0 at 3 o'clock,
            // slots advance clockwise (y-down screen convention).
            assert_eq!(dot.slot, i);
            assert!((dot.angle - step * i as f32).abs() < 1e-4);
            // Every dot rides the 0.3r mid-band ring (the v1 inverted-band
            // midpoint) with the v1 2-unit radius scaled with the dial.
            assert!((dot.radius - 0.3 * r).abs() < 1e-4);
            assert!((dot.radius - TEMP_ORBIT_FRACTION * r).abs() < 1e-6);
            assert!((dot.dot_radius - dot_radius).abs() < 1e-6);
            // T20: with no fade clocks flagged (headless default), every
            // dot paints at full opacity.
            assert_eq!(dot.alpha, 1.0);
        }
        // The oldest sample (age 11) trails 11 slots behind the newest: slot
        // 0 — exactly 3 o'clock, the orbit head's starting position.
        let oldest = dots.first().unwrap();
        assert_eq!(oldest.slot, 0);
        assert!(oldest.angle.abs() < 1e-6);
    }

    #[test]
    fn temp_write_head_advances_clockwise_and_overwrites_in_order() {
        // T18 / v1 temperature/index.tsx: the orbit head starts at slot 0 (3
        // o'clock), writes one slot per sample, and wraps at 12 — CpuHistory
        // reproduces the exact advance/overwrite order (same push stream as
        // the history ring, different slot modulus).
        let mut h = CpuHistory::new();
        assert_eq!(h.temp_next_slot(), 0); // head starts at 3 o'clock
        assert_eq!(h.temp_newest_slot(), 0); // degenerate until the first push
        for k in 1..=(2 * TEMP_SLOTS as u64 + 5) {
            h.push(k as f32 / 200.0, TempReading::Celsius(50.0 + k as f32));
            // The head advances clockwise one slot per sample and wraps.
            assert_eq!(h.temp_next_slot(), (k % TEMP_SLOTS as u64) as usize);
            assert_eq!(h.temp_newest_slot(), ((k - 1) % TEMP_SLOTS as u64) as usize);
        }
        // After 29 pushes the head is at slot 5; the newest sample occupies
        // slot 28 % 12 = 4, one slot behind the head (v1 writes
        // temperatures[currentIndex] BEFORE advancing).
        assert_eq!(h.temp_next_slot(), 5);
        assert_eq!(h.temp_newest_slot(), 4);

        // Full orbit: every buffered sample owns a distinct fixed slot, and
        // consecutive ages trail counter-clockwise (slot decrements by one,
        // wrapping) — the overwrite order that lets the head re-enter slot s
        // exactly 12 pushes after it last wrote there.
        let temps = h.temps();
        assert_eq!(temps.len(), TEMP_SLOTS);
        let dots = temp_dots(
            100.0,
            &temps,
            h.temp_newest_slot(),
            &no_fades(TEMP_SLOTS),
            0,
        );
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), TEMP_SLOTS, "12 distinct slots");
        for pair in dots.windows(2) {
            assert_eq!(pair[1].slot, (pair[0].slot + 1) % TEMP_SLOTS);
        }
        // Oldest retained sample (push 18 → slot (18−1) mod 12 = 5) trails
        // 11 slots behind the newest (push 29 → slot 4): (4 − 11) mod 12 = 5.
        assert_eq!(dots[0].slot, 5);
        assert_eq!(dots.last().unwrap().slot, 4);
    }

    #[test]
    fn temp_gradient_is_white_below_80_and_hot_red_at_100() {
        // v1 WHITE_RED_GRADIENT with MIN_TEMP_RED=80 / MAX_TEMP_RED=100 and
        // per-channel floor (`getColorForPercentage` floors 127.5 → 127).
        assert_eq!(temp_gradient_color(0.0), theme::PRIMARY);
        assert_eq!(temp_gradient_color(79.9), theme::PRIMARY);
        assert_eq!(temp_gradient_color(80.0), theme::PRIMARY);
        assert_eq!(temp_gradient_color(90.0), Color32::from_rgb(255, 127, 127));
        assert_eq!(temp_gradient_color(100.0), theme::TEMP_HOT);
        // Out-of-range readings clamp; nonsensical ones degrade to white.
        assert_eq!(temp_gradient_color(120.0), theme::TEMP_HOT);
        assert_eq!(temp_gradient_color(f32::NAN), theme::PRIMARY);
        assert_eq!(temp_gradient_color(f32::INFINITY), theme::PRIMARY);
    }

    #[test]
    fn temp_dots_omit_unavailable_samples_entirely() {
        // SPEC §5.1: "If TempReading::Unavailable, draw nothing (graceful
        // absence, no placeholder dot)" — None slots emit no dot at all.
        let none: Vec<Option<f32>> = vec![None; TEMP_SLOTS];
        assert!(temp_dots(133.4, &none, 0, &no_fades(TEMP_SLOTS), 0).is_empty());

        // Mixed availability keeps only the available samples, each on its
        // fixed slot: with the head's previous slot at 11 (newest = push 11),
        // window position i maps to slot i, so the None at position 0
        // (oldest, age 11) leaves slot 0 (3 o'clock) empty and the None at
        // position 5 (age 6) leaves slot 5 empty.
        let mut mixed: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|_| Some(60.0)).collect();
        mixed[0] = None;
        mixed[5] = None;
        let dots = temp_dots(133.4, &mixed, 11, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS - 2);
        assert!(dots.iter().all(|d| d.color == theme::PRIMARY));
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        assert!(
            !slots.contains(&0) && !slots.contains(&5),
            "empty slots stay empty"
        );
        // The newest sample sits on the head's previous slot (11) — a fixed
        // angular slot, not a 12-o'clock scroll position (T18).
        let newest = dots.last().unwrap();
        assert_eq!(newest.slot, 11);

        // A non-finite reading is treated as unavailable, too.
        let mut nan = vec![Some(60.0); 3];
        nan[1] = Some(f32::NAN);
        assert_eq!(temp_dots(133.4, &nan, 2, &no_fades(TEMP_SLOTS), 0).len(), 2);
    }

    #[test]
    fn temp_dots_handle_partial_and_overflow_windows() {
        // Fewer than 12 buffered samples: the dots still sit on the 0.3r
        // ring's fixed slots, the newest on the head's previous slot (here
        // slot 2 after 3 pushes).
        let partial = vec![Some(55.0), None, Some(85.0)];
        let dots = temp_dots(133.4, &partial, 2, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), 2);
        assert!(dots.iter().all(|d| (d.radius - 0.3 * 133.4).abs() < 1e-4));
        // Oldest (age 2) trails to slot 0 (3 o'clock); the None (age 1)
        // leaves slot 1 empty; the newest (age 0) sits on slot 2.
        assert_eq!(dots[0].slot, 0);
        assert_eq!(dots[1].slot, 2);

        // More readings than orbit slots: only the newest TEMP_SLOTS survive,
        // placed on the 12 fixed slots by the head.
        let mut overflow: Vec<Option<f32>> = (0..30).map(|i| Some(50.0 + i as f32)).collect();
        overflow[29] = Some(100.0); // newest reading: hot
        let dots = temp_dots(133.4, &overflow, 11, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS);
        assert_eq!(dots.last().unwrap().color, theme::TEMP_HOT);
        // Oldest retained reading is sample 18 (68°C) — white.
        assert_eq!(dots.first().unwrap().color, theme::PRIMARY);
        // 12 buffered samples on 12 slots: every slot exactly once.
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), TEMP_SLOTS);
    }

    #[test]
    fn temp_fades_flag_half_an_orbit_ahead_and_target_zero() {
        // T18/T20 / v1 temperature/index.tsx: newFades[currentIndex +
        // 0.5·numDots] flags the slot half an orbit (6 slots) ahead of the
        // write head — the slot holding the sample 6 samples old.
        // TEMP_FADE_KEEP is exactly that age; TEMP_FADE_OFFSET the flag
        // distance.
        assert_eq!(TEMP_FADE_KEEP, TEMP_SLOTS / 2);
        assert_eq!(TEMP_FADE_KEEP, 6);
        assert_eq!(TEMP_FADE_OFFSET, 6);

        let mut anims = CpuAnims::new();
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        // Push on orbit slot 3 at t=500: slot 3 clears its fade and slot
        // (3+6) % 12 = 9 starts its 5s fade (opacity 1 → 0, `forwards`).
        anims.on_push(3, &zeroed, 500);
        assert!(!anims.temp_fades[3].is_active(500));
        assert!(anims.temp_fades[9].is_active(500));
        assert_eq!(anims.temp_fades[9].alpha_at(500), 1.0);
        assert!((anims.temp_fades[9].alpha_at(500 + 2_500) - 0.5).abs() < 1e-6);
        assert_eq!(anims.temp_fades[9].alpha_at(500 + FADE_DURATION_MS), 0.0);
        assert!(!anims.temp_fades[9].is_active(500 + FADE_DURATION_MS));
        // The history ring keeps its own, longer flag distance.
        assert!(anims.hist_fades[(3 + HIST_FADE_OFFSET) % HISTORY_SAMPLES].is_active(500));
    }

    #[test]
    fn headless_tick_keeps_the_orbit_visible_with_a_faded_tail() {
        // T20: on the headless tick the orbit's flagged dots (ages 6–11)
        // stay partially visible at render time — v1's "half an orbit of
        // dots, then fade" look — while the newest half-orbit paints at
        // full opacity and nothing floors at a ghost alpha.
        let mut anims = CpuAnims::new();
        let now = push_preseeded(&mut anims, HISTORY_SAMPLES);
        let temps: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|i| Some(50.0 + i as f32)).collect();
        let dots = temp_dots(133.4, &temps, TEMP_SLOTS - 1, &anims.temp_fades, now);
        assert_eq!(dots.len(), TEMP_SLOTS);
        for (i, dot) in dots.iter().enumerate() {
            let age = TEMP_SLOTS - 1 - i;
            if age < TEMP_FADE_KEEP {
                assert_eq!(dot.alpha, 1.0, "age {age} must stay opaque");
            } else {
                // Flagged on the push that aged it past TEMP_FADE_KEEP;
                // elapsed = (age - 5) headless ticks at render.
                let elapsed = (age - (TEMP_FADE_KEEP - 1)) as f32 * HEADLESS_TICK_MS as f32;
                let expected = 1.0 - (elapsed / FADE_DURATION_MS as f32).clamp(0.0, 1.0);
                assert!(dot.alpha > 0.0 && dot.alpha < 1.0, "age {age}: mid-fade");
                assert!(
                    (dot.alpha - expected).abs() < 1e-6,
                    "age {age}: got {}",
                    dot.alpha
                );
            }
        }
    }

    #[test]
    fn preseeded_orbit_mixes_white_and_gradient_dots() {
        // SPEC §6.2: the pre-seeded tail exercises both dot tiers — white
        // dots (<80°C) and white→red gradient dots (80–100°C) in one orbit.
        use ott_core::TelemetryProvider as _;
        let mut mock = ott_core::MockTelemetryProvider::preseeded_60();
        let mut history = CpuHistory::new();
        for _ in 0..ott_core::mock_provider::PRESEED_SAMPLES {
            let snapshot = mock.sample();
            history.push(snapshot.cpu.overall, snapshot.cpu.temp);
        }
        let dots = temp_dots(
            133.4,
            &history.temps(),
            history.temp_newest_slot(),
            &no_fades(TEMP_SLOTS),
            0,
        );
        assert_eq!(dots.len(), TEMP_SLOTS);
        assert!(
            dots.iter().any(|d| d.color == theme::PRIMARY),
            "orbit needs white dots below the 80°C gradient floor"
        );
        assert!(
            dots.iter().any(|d| d.color != theme::PRIMARY),
            "orbit needs at least one dot in the 80–100°C band"
        );
    }
}
