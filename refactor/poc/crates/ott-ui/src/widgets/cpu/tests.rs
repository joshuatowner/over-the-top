//! Unit tests for the CPU dial state (split out of `mod.rs` to keep it
//! under the T24 500-line file-size gate).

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

/// O3: the default ring holds v1's 100 segments (100 × 600ms = 60s of
/// history) — 100 pushes fill it exactly and the 101st overwrites the oldest.
#[test]
fn history_ring_holds_the_default_100_segments() {
    let mut h = CpuHistory::new();
    assert_eq!(h.num_slots(), ott_core::DEFAULT_HISTORY_SAMPLES);
    for i in 0..ott_core::DEFAULT_HISTORY_SAMPLES {
        h.push(i as f32 / 100.0, TempReading::Unavailable);
    }
    // Fully filled: oldest = push 0, newest = push 99 on slot 99.
    assert_eq!(h.samples().len(), ott_core::DEFAULT_HISTORY_SAMPLES);
    assert!(h.samples()[0].abs() < f32::EPSILON);
    assert!((h.samples()[99] - 0.99).abs() < f32::EPSILON);
    assert_eq!(h.newest_slot(), 99);
    // The 101st push overwrites the oldest and wraps the head.
    h.push(1.0, TempReading::Unavailable);
    assert_eq!(h.samples().len(), ott_core::DEFAULT_HISTORY_SAMPLES);
    assert!((h.samples()[0] - 0.01).abs() < f32::EPSILON);
    assert_eq!(h.next_slot(), 1);
    assert_eq!(h.newest_slot(), 0);
}

/// O3: `history_samples` from config sizes the ring (and its fade clocks)
/// end to end — a 30-segment ring caps at 30 and wraps at 30.
#[test]
fn history_ring_honors_a_configured_capacity() {
    let mut h = CpuHistory::with_capacity(30);
    let anims = CpuAnims::with_capacity(30);
    assert_eq!(anims.hist_fades.len(), 30);
    for i in 0..40 {
        h.push(i as f32 / 40.0, TempReading::Unavailable);
    }
    assert_eq!(h.num_slots(), 30);
    assert_eq!(h.samples().len(), 30);
    // Oldest retained is push 10; the head wrapped to slot 10.
    assert!((h.samples()[0] - 0.25).abs() < f32::EPSILON);
    assert_eq!(h.next_slot(), 10);
}

#[test]
fn history_caps_at_the_ring_capacity() {
    let mut h = CpuHistory::new();
    for i in 0..150 {
        h.push(i as f32 / 100.0, TempReading::Unavailable);
    }
    assert_eq!(h.samples().len(), ott_core::DEFAULT_HISTORY_SAMPLES);
    // Oldest retained sample is the 51st push (150 − 100 + 1).
    assert!((h.samples()[0] - 0.50).abs() < f32::EPSILON);
}

/// F3: the speed-arc walk is tied directly to the configured
/// `poll_interval_ms` — samples fed at that cadence (the live poller's
/// drain path: one `on_push` per arrival at its recorded stamp) make
/// `speed_fraction` interpolate the previous→new frequency across exactly
/// one interval, completing seamlessly as the next poll arrives.
#[test]
fn speed_walk_spans_the_configured_poll_interval() {
    for &interval in &[500u64, 1_000, 2_000] {
        let config = ott_core::Config {
            poll_interval_ms: interval,
            ..ott_core::Config::default()
        };
        let mut anims = CpuAnims::new();
        let mut cpu = ott_core::SystemSnapshot::zeroed().cpu;
        cpu.max_freq_ghz = Some(4.0);
        // Three arrivals exactly `poll_interval_ms` apart: 1 → 2 → 3 GHz.
        for (k, ghz) in [1.0, 2.0, 3.0].into_iter().enumerate() {
            cpu.avg_freq_ghz = Some(ghz);
            anims.on_push(k, &cpu, k as u64 * config.poll_interval_ms);
        }
        let last = 2 * config.poll_interval_ms;
        let max = cpu.max_freq_ghz;
        // Arrival holds the previous value (2.0/4.0); midpoint is exact.
        assert!((anims.speed_fraction(max, last) - 0.5).abs() < 1e-6);
        assert!(
            (anims.speed_fraction(max, last + config.poll_interval_ms / 2) - 0.625).abs() < 1e-6
        );
        // Completion exactly one interval after arrival, then held.
        assert!((anims.speed_fraction(max, last + config.poll_interval_ms) - 0.75).abs() < 1e-6);
        assert!(
            (anims.speed_fraction(max, last + 4 * config.poll_interval_ms) - 0.75).abs() < 1e-6
        );
        // Seamless handoff: a 4th arrival at that instant keeps the value
        // continuous (no snap/stop when the next poll lands).
        cpu.avg_freq_ghz = Some(3.5);
        anims.on_push(3, &cpu, last + config.poll_interval_ms);
        assert!(
            (anims.speed_fraction(max, last + config.poll_interval_ms) - 0.75).abs() < 1e-6,
            "no jump when the next poll arrives"
        );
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
