//! Unit tests for the history ring ([`super::history`]): the 100-sector
//! inset band, the N1 12-o'clock ring origin, the rotating write head, the
//! quarter-ring 5s fade clocks, and the compass/guide backdrop. Split out of
//! `history.rs` to keep it under the T24 500-line file-size gate (the
//! `app/f7_tests.rs` pattern).

use eframe::egui;
use ott_core::TempReading;

use crate::anim::{FADE_DURATION_MS, HEADLESS_TICK_MS};
use crate::theme;
use crate::widgets::cpu::history::{
    annulus_sector_points, compass_ticks, fade_keep, hist_fade_offset, history_bar_inset,
    history_bars, history_guide_circles, BAR_ANGLE_PADDING, BAR_ARC_STEPS, COMPASS_TICKS,
    HISTORY_INNER_FRACTION, HISTORY_ORIGIN_RAD,
};
use crate::widgets::cpu::testutil::{no_fades, push_preseeded};
use crate::widgets::cpu::{CpuAnims, CpuHistory};

/// O3: the ring holds v1's 100 segments — 100 bars on 2π/100 slots.
#[test]
fn history_bars_are_one_hundred_sectors_on_the_inset_band() {
    let ring = ott_core::DEFAULT_HISTORY_SAMPLES;
    let r = 100.0;
    // T17: v1 `bars.tsx` insets the bars 3 viewBox units from BOTH band
    // edges, scaled with the dial (r/145).
    let inset = history_bar_inset(r);
    assert!((inset - 3.0 * r / 145.0).abs() < 1e-6);

    // 100 pushes: head wraps to slot 0, newest sample (push 99) at slot 99.
    let samples = vec![0.5; ring];
    let bars = history_bars(r, &samples, ring - 1, &no_fades(ring), 0);
    assert_eq!(bars.len(), ring);

    let inner = 0.8 * r + inset;
    let outer = r - inset;
    let seg = std::f32::consts::TAU / ring as f32;
    for (i, bar) in bars.iter().enumerate() {
        // Fixed angular slots (v1 getStartAngle/getEndAngle), rotated by
        // N1 so the ring origin sits at 12 o'clock: with 100 pushes,
        // push i landed on slot i — the oldest sample trails to slot 0
        // (12 o'clock), the newest sits on slot 99.
        assert_eq!(bar.slot, i);
        assert!(
            (bar.start - (HISTORY_ORIGIN_RAD + seg * bar.slot as f32 + BAR_ANGLE_PADDING)).abs()
                < 1e-4
        );
        assert!(
            (bar.end - (HISTORY_ORIGIN_RAD + seg * (bar.slot as f32 + 1.0) - BAR_ANGLE_PADDING))
                .abs()
                < 1e-4
        );
        // Each sector spans 2π/100 minus the 0.005 rad padding per side.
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
    // …and the newest bar's mid-angle sits on slot 99 — one slot
    // counter-clockwise of the head at the 12-o'clock origin (just left
    // of the top).
    let newest = bars.last().unwrap();
    let mid = (newest.start + newest.end) * 0.5;
    assert!((mid - (HISTORY_ORIGIN_RAD + seg * (ring as f32 - 0.5))).abs() < 1e-4);
}

/// N1: the history ring's origin is rotated to 12 o'clock — slot 0's
/// sector starts at `-π/2` (top of the wheel) and slots advance
/// clockwise from the top (standard clock/instrument convention).
#[test]
fn history_ring_origin_starts_at_twelve_oclock_and_advances_clockwise() {
    let ring = ott_core::DEFAULT_HISTORY_SAMPLES;
    let r = 100.0;
    let seg = std::f32::consts::TAU / ring as f32;
    // 100 pushes: every slot owned, slot 0 the oldest sample's trail end.
    let samples = vec![0.5; ring];
    let bars = history_bars(r, &samples, ring - 1, &no_fades(ring), 0);

    // The origin sits exactly at 12 o'clock (-π/2 rad): slot 0's sector
    // spans the top of the wheel.
    assert!((HISTORY_ORIGIN_RAD - -std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    assert!((bars[0].start - (HISTORY_ORIGIN_RAD + BAR_ANGLE_PADDING)).abs() < 1e-4);
    assert!((bars[0].end - (HISTORY_ORIGIN_RAD + seg - BAR_ANGLE_PADDING)).abs() < 1e-4);
    // Clockwise advance: each later slot starts exactly one segment
    // further around (positive angle = clockwise on the y-down screen).
    for pair in bars.windows(2) {
        assert!(
            (pair[1].start - pair[0].start - seg).abs() < 1e-4,
            "slots must advance clockwise one segment per step"
        );
    }
    // A quarter ring clockwise from the top lands back at 3 o'clock:
    // slot 25's origin edge is 0 rad (the pre-N1 slot-0 position).
    assert!((bars[ring / 4].start - BAR_ANGLE_PADDING).abs() < 1e-4);
}

#[test]
fn write_head_advances_clockwise_and_overwrites_in_order() {
    // T17 / v1 bars.tsx: the head starts at slot 0 — rotated by N1 to
    // the 12-o'clock ring origin — writes one slot per sample, and
    // wraps; CpuHistory reproduces the exact advance/overwrite order.
    // O3: the ring wraps at 100 segments.
    let ring = ott_core::DEFAULT_HISTORY_SAMPLES as u64;
    let mut h = CpuHistory::new();
    assert_eq!(h.next_slot(), 0); // head starts at 12 o'clock (slot 0)
    assert_eq!(h.newest_slot(), 0); // degenerate until the first push
    for k in 1..=(2 * ring + 5) {
        h.push(k as f32 / 200.0, TempReading::Unavailable);
        // The head advances clockwise one slot per sample and wraps.
        assert_eq!(h.next_slot(), (k % ring) as usize);
        assert_eq!(h.newest_slot(), ((k - 1) % ring) as usize);
    }
    // After 205 pushes the head is at slot 5; the newest sample occupies
    // slot 204 % 100 = 4, one slot behind the head (v1 writes
    // barValues[currentIndex] BEFORE advancing).
    assert_eq!(h.next_slot(), 5);
    assert_eq!(h.newest_slot(), 4);

    // Full ring: every buffered sample owns a distinct fixed slot, and
    // consecutive ages trail counter-clockwise (slot decrements by one,
    // wrapping) — the overwrite order that lets the head re-enter slot s
    // exactly 100 pushes after it last wrote there.
    let samples = h.samples();
    assert_eq!(samples.len(), ring as usize);
    let bars = history_bars(
        100.0,
        &samples,
        h.newest_slot(),
        &no_fades(ring as usize),
        0,
    );
    let slots: Vec<usize> = bars.iter().map(|b| b.slot).collect();
    let mut distinct = slots.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), ring as usize, "100 distinct slots");
    for pair in bars.windows(2) {
        assert_eq!(pair[1].slot, (pair[0].slot + 1) % (ring as usize));
    }
    // Oldest retained sample (push 106 → slot (106−1) mod 100 = 5)
    // trails 99 slots behind the newest (push 205 → slot 4):
    // (4 − 99) mod 100 = 5.
    assert_eq!(bars[0].slot, 5);
    assert_eq!(bars.last().unwrap().slot, 4);
}

#[test]
fn history_fades_flag_a_quarter_ring_ahead_and_target_zero() {
    // T17/T20 / v1 bars.tsx: beginFadeIndex = (numBars·0.25 + currentIndex)
    // % numBars — for O3's 100-slot ring, 25 slots ahead of the write
    // head, i.e. the slot holding the sample 75 samples old. fade_keep
    // is exactly that age; hist_fade_offset the flag distance.
    let ring = ott_core::DEFAULT_HISTORY_SAMPLES;
    assert_eq!(fade_keep(ring), ring - ring / 4);
    assert_eq!(fade_keep(ring), 75);
    assert_eq!(hist_fade_offset(ring), 25);

    let mut anims = CpuAnims::new();
    let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
    // Push on slot 7 at t=1000: slot 7 clears its fade (v1
    // `fading: false`) and slot (7+25) % 100 = 32 starts its 5s fade.
    anims.on_push(7, &zeroed, 1_000);
    assert!(!anims.hist_fades[7].is_active(1_000));
    assert_eq!(anims.hist_fades[7].alpha_at(1_000), 1.0);
    assert!(anims.hist_fades[32].is_active(1_000));
    // The just-flagged slot still paints at full alpha (the v1 animation
    // starts at opacity 1)…
    assert_eq!(anims.hist_fades[32].alpha_at(1_000), 1.0);
    // …and reaches EXACTLY 0.0 at the 5s mark, then stays there
    // (`forwards`) — no ghost floor.
    assert_eq!(anims.hist_fades[32].alpha_at(1_000 + FADE_DURATION_MS), 0.0);
    assert!(!anims.hist_fades[32].is_active(1_000 + FADE_DURATION_MS));
    // Neighbors stay untouched.
    assert!(!anims.hist_fades[31].is_active(1_000));
    assert!(!anims.hist_fades[33].is_active(1_000));
    // Rewriting the flagged slot clears its fade again.
    anims.on_push(32, &zeroed, 2_000);
    assert_eq!(anims.hist_fades[32].alpha_at(2_000), 1.0);
    assert!(!anims.hist_fades[32].is_active(2_000));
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
    // T20: on the deterministic headless tick the 5s v1 fade spans the
    // 25-slot quarter-ring fade window (O3: 100-slot ring): samples
    // younger than fade_keep stay fully opaque, flagged bars ramp
    // linearly down to EXACTLY 0.0 at the oldest slot (the head never
    // sees a ghost floor), and the whole ring is monotone oldest → newest.
    let ring = ott_core::DEFAULT_HISTORY_SAMPLES;
    let keep = fade_keep(ring);
    let mut anims = CpuAnims::new();
    let now = push_preseeded(&mut anims, ring);
    let samples = vec![0.5; ring];
    let bars = history_bars(100.0, &samples, ring - 1, &anims.hist_fades, now);

    let mut prev = -1.0f32;
    for (i, bar) in bars.iter().enumerate() {
        let age = ring - 1 - i;
        if age < keep {
            assert_eq!(bar.alpha, 1.0, "age {age} must stay opaque");
        } else {
            // Flagged on the push that aged it past fade_keep; elapsed =
            // (age - 74) ticks at render (one tick past the last push).
            let elapsed = (age - (keep - 1)) as f32 * HEADLESS_TICK_MS as f32;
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
    // The oldest slot lands at EXACTLY 0.0 (25 ticks × 334ms = 8350ms >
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
