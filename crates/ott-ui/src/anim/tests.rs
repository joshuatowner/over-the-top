use super::*;

// -- LinearInterpolator (v1 linearInterpolatedObservable.ts) ------------

#[test]
fn interpolator_lags_one_period_then_walks_old_to_new() {
    let mut it = LinearInterpolator::new();
    // v1: with no old value yet, reads 0.
    assert_eq!(it.value_at(0), 0.0);
    // First update: still reads 0 (oldValue undefined in v1).
    it.update(0.2, 0);
    assert_eq!(it.value_at(0), 0.0);
    assert_eq!(
        it.value_at(1_000),
        0.0,
        "single sample: nothing to interpolate"
    );
    // Second update at t=1000: period = 1000, the walk runs 0→0.2 over
    // [1000, 2000] evaluated at now - period.
    it.update(0.8, 1_000);
    // Start of the lag window: holds the OLD value.
    assert!((it.value_at(1_000) - 0.2).abs() < 1e-6);
    assert!((it.value_at(1_000) - it.value_at(0)).abs() < 1e-6);
    // Mid window: halfway between old and new.
    assert!((it.value_at(1_500) - 0.5).abs() < 1e-6);
    // End of the window: exactly the new value (clamped at new_time).
    assert!((it.value_at(2_000) - 0.8).abs() < 1e-6);
    // Past the window: holds the new value.
    assert!((it.value_at(9_000) - 0.8).abs() < 1e-6);
    // Settled exactly when the walk catches up (now >= new + period).
    assert!(!it.is_settled(1_999));
    assert!(it.is_settled(2_000));
}

#[test]
fn interpolator_clamps_and_degenerates() {
    let mut it = LinearInterpolator::new();
    it.update(1.0, 500);
    it.update(0.0, 500); // zero period: jump straight to the new value.
    assert!((it.value_at(500) - 0.0).abs() < 1e-6);
    assert!((it.value_at(9_999) - 0.0).abs() < 1e-6);
    assert!(it.is_settled(500), "zero period settles immediately");

    let mut it = LinearInterpolator::new();
    it.update(1.0, 0);
    it.update(0.0, 1_000);
    // Pre-update `now` never extrapolates below the old value.
    assert!((it.value_at(0) - 1.0).abs() < 1e-6);
    // Monotone walk across the window.
    let mut prev = f32::MAX;
    for now in (0..=2_000u64).step_by(100) {
        let v = it.value_at(now);
        assert!(v <= prev + 1e-6);
        assert!((0.0..=1.0).contains(&v));
        prev = v;
    }
}

#[test]
fn interpolator_walk_spans_exactly_the_configured_poll_interval() {
    // F3: live mode feeds samples exactly `poll_interval_ms` apart, so
    // the walk window (new_t - old_t) must equal that configured
    // interval — no premature snap/stop or lag mismatch.
    for &period in &[500u64, 1_000, 2_000] {
        let mut it = LinearInterpolator::new();
        it.update(1.0, 0);
        it.update(2.0, period);
        // Arrival instant: still holds the old value (the walk evaluates
        // at now - period).
        assert!((it.value_at(period) - 1.0).abs() < 1e-6);
        // Exact midpoint of the interval.
        assert!((it.value_at(period + period / 2) - 1.5).abs() < 1e-6);
        // Completion exactly one interval after arrival — then held.
        assert!((it.value_at(2 * period) - 2.0).abs() < 1e-6);
        assert!((it.value_at(10 * period) - 2.0).abs() < 1e-6);
        // Smooth: monotone, in-range walk across the whole window.
        let mut prev = 0.0f32;
        for step in 0..=period {
            let v = it.value_at(period + step);
            assert!((1.0..=2.0).contains(&v));
            assert!(v >= prev - 1e-6, "walk must be monotone");
            prev = v;
        }
        // Seamless handoff: the next sample at 2·period shifts the pair,
        // and the value at that instant is still the completed 2.0.
        it.update(3.0, 2 * period);
        assert!(
            (it.value_at(2 * period) - 2.0).abs() < 1e-6,
            "no jump when the next poll arrives"
        );
        assert!((it.value_at(3 * period) - 3.0).abs() < 1e-6);
    }
}

#[test]
fn interpolator_holds_old_value_when_now_precedes_old_time() {
    // F2 regression: samples are stamped on the poller's clock but
    // evaluated on the UI's, so `now` can land before `old_time`. That
    // must hold the old value (percent 0) — never subtract-overflow.
    let mut it = LinearInterpolator::new();
    it.update(1.0, 5_000);
    it.update(0.0, 6_000); // old=(1.0, 5000), new=(0.0, 6000)
    assert!((it.value_at(4_000) - 1.0).abs() < 1e-6);
    assert!((it.value_at(0) - 1.0).abs() < 1e-6, "pre-old-time holds");
    // Mid-walk (now=6500 → t=5500, halfway old→new) interpolates normally.
    assert!((it.value_at(6_500) - 0.5).abs() < 1e-6);
    assert!(it.is_settled(7_000));
}

// -- EaseValue (v1 250ms ease-in-out) ------------------------------------

/// B5: the per-core bars keep v1's exact snappy feel — the
/// `.cpu-cores-bar` transition is 250ms (v1 `src/scss/cpu.scss`), and the
/// ease completes inside one snappy CPU poll tick
/// (`ott_core::DEFAULT_POLL_INTERVAL_MS` = 256ms), so every sample's wedge
/// motion finishes before the next retarget lands.
#[test]
fn core_ease_is_the_v1_250ms_transition() {
    assert_eq!(EASE_DURATION_MS, 250);
    let poll = ott_core::DEFAULT_POLL_INTERVAL_MS;
    assert!(
        EASE_DURATION_MS <= poll,
        "the {}ms ease must complete inside one {}ms poll tick",
        EASE_DURATION_MS,
        poll
    );
}

#[test]
fn ease_value_hits_start_mid_end_exactly() {
    let mut e = EaseValue::new();
    assert_eq!(e.value_at(0), 0.0, "v1 bars start at scale 0");
    e.retarget(1.0, 100);
    // Start: holds `from`.
    assert!((e.value_at(100) - 0.0).abs() < 1e-6);
    // Mid: the symmetric ease-in-out curve maps 0.5 → 0.5.
    assert!((e.value_at(100 + EASE_DURATION_MS / 2) - 0.5).abs() < 1e-3);
    // End: exactly `to`, and held afterwards.
    assert!((e.value_at(100 + EASE_DURATION_MS) - 1.0).abs() < 1e-6);
    assert!((e.value_at(100 + 10 * EASE_DURATION_MS) - 1.0).abs() < 1e-6);
    assert!(!e.is_settled(100 + EASE_DURATION_MS - 1));
    assert!(e.is_settled(100 + EASE_DURATION_MS));
}

#[test]
fn ease_value_curve_is_monotone_s_and_clamps() {
    // The bezier itself: endpoints exact, symmetric midpoint, monotone.
    assert!((ease_in_out(0.0)).abs() < 1e-6);
    assert!((ease_in_out(1.0) - 1.0).abs() < 1e-6);
    assert!((ease_in_out(0.5) - 0.5).abs() < 1e-3);
    let mut prev = -1.0f32;
    for i in 0..=100 {
        let y = ease_in_out(i as f32 / 100.0);
        assert!(y >= prev - 1e-6, "ease must be monotone");
        assert!((-1e-6..=1.0 + 1e-6).contains(&y));
        prev = y;
    }
    // Ease-in-out is slower than linear at the start, faster mid… and
    // clamps outside [0,1] progress.
    let mut e = EaseValue::new();
    e.retarget(10.0, 0);
    assert!(e.value_at(60) < 6.0, "ease-in starts slow");
    assert!((e.value_at(0) - 0.0).abs() < 1e-6);
    assert!((e.value_at(99_999) - 10.0).abs() < 1e-6);
    // Mid-flight retarget continues from the current animated value.
    let mut e = EaseValue::new();
    e.retarget(1.0, 0);
    let midway = e.value_at(125);
    e.retarget(0.0, 125);
    assert!(
        (e.value_at(125) - midway).abs() < 1e-6,
        "continuous retarget"
    );
    assert!((e.value_at(375) - 0.0).abs() < 1e-6);
}

// -- FadeOut (v1 fadeOut 5s forwards) ------------------------------------

#[test]
fn fade_out_ramps_one_to_exactly_zero_over_five_seconds() {
    let f = FadeOut::new();
    assert_eq!(f.alpha_at(0), 1.0, "unflagged reads fully visible");
    assert!(!f.is_active(0));

    let mut f = FadeOut::new();
    f.start(1_000);
    // Just flagged: still fully visible (v1 animation starts at opacity 1).
    assert_eq!(f.alpha_at(1_000), 1.0);
    assert!(f.is_active(1_000));
    // Quarter / half / four-fifths of the 5s window.
    assert!((f.alpha_at(1_000 + 1_250) - 0.75).abs() < 1e-6);
    assert!((f.alpha_at(1_000 + 2_500) - 0.5).abs() < 1e-6);
    assert!((f.alpha_at(1_000 + 4_000) - 0.2).abs() < 1e-6);
    // EXACTLY 0.0 at the 5s mark — and held at 0 (`forwards`).
    assert_eq!(f.alpha_at(1_000 + FADE_DURATION_MS), 0.0);
    assert_eq!(f.alpha_at(1_000 + 10 * FADE_DURATION_MS), 0.0);
    assert!(!f.is_active(1_000 + FADE_DURATION_MS));
    // Monotone ramp into zero, never negative.
    let mut prev = f32::MAX;
    for elapsed in (0..=FADE_DURATION_MS).step_by(50) {
        let a = f.alpha_at(1_000 + elapsed);
        assert!(a <= prev + 1e-6);
        assert!((0.0..=1.0).contains(&a));
        prev = a;
    }
}

#[test]
fn fade_out_reset_restarts_and_pre_start_reads_one() {
    let mut f = FadeOut::new();
    f.start(0);
    assert_eq!(f.alpha_at(0), 1.0);
    // Restarting mid-fade re-arms the clock from 1.0.
    f.start(3_000);
    assert_eq!(f.alpha_at(3_000), 1.0);
    assert!((f.alpha_at(5_500) - 0.5).abs() < 1e-6);
    // Reset clears the flag (slot rewritten): visible again.
    f.reset();
    assert_eq!(f.alpha_at(8_000), 1.0);
    assert!(!f.is_active(8_000));
}

#[test]
fn fade_out_with_duration_scales_the_window() {
    // F5: a custom window fades 1 → 0 over exactly `duration_ms` and
    // reports activity only inside it.
    let mut f = FadeOut::with_duration(2_000);
    assert_eq!(f.alpha_at(0), 1.0);
    f.start(1_000);
    assert!((f.alpha_at(1_500) - 0.75).abs() < 1e-6);
    assert_eq!(f.alpha_at(3_000), 0.0, "exactly 0 at start + duration");
    assert!(!f.is_active(3_000));
    assert!(f.is_active(2_999));
    // Degenerate zero duration never divides by zero.
    let mut z = FadeOut::with_duration(0);
    z.start(0);
    assert_eq!(z.alpha_at(0), 1.0);
    assert_eq!(z.alpha_at(1), 0.0);
}
