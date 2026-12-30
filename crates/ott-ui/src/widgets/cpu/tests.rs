//! Unit tests for the CPU dial state (split out of `mod.rs` to keep it
//! under the T24 500-line file-size gate).

use super::*;
use crate::anim::{EASE_DURATION_MS, FADE_REPAINT_MS};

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

/// DF7: the macOS static-clock state reaches the dial as `(None, Some(max))`
/// — the speed interpolator is never fed (no live clock was ever read), so
/// the fraction the painter feeds the arc stays exactly 0.0 (dark arc; the
/// `avg == max` 100% peg M5 first hid can never come back) and the repaint
/// scheduler never arms the walk tier for the static stream (only the
/// push's own fade tier remains).
#[test]
fn max_only_samples_keep_the_arc_dark_and_the_walk_dormant() {
    let mut anims = CpuAnims::new();
    let mut cpu = ott_core::SystemSnapshot::zeroed().cpu;
    cpu.avg_freq_ghz = None;
    cpu.max_freq_ghz = Some(3.2);
    anims.on_push(0, &cpu, 0);
    anims.on_push(1, &cpu, 500);
    // The exact fraction the painter feeds `paint_speed_arc`: 0.0.
    assert_eq!(anims.speed_fraction(cpu.max_freq_ghz, 1_000), 0.0);
    // The walk tier stays dormant: ease/walk both off, only the fades of
    // the pushes remain (the 66ms walk tier never arms for them).
    assert_eq!(anims.repaint_step_ms(1_000), Some(FADE_REPAINT_MS));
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

/// Q0 regression (wedge side): run the **real** [`paint_core_annulus`]
/// headlessly, collect the `Shape::Mesh` wedge fills it submits, and
/// rasterize them onto a grid — the per-core wedges must paint non-zero
/// pixels inside the `0.4r → 0.6r` band (proportional to usage, zero for
/// idle cores, never bleeding past the band edges). Guards the "per-core
/// bars blank" class of regressions: empty wedges, zero-scaled fills, or
/// meshes hidden from the paint path all fail here.
#[test]
fn core_wedges_paint_nonzero_pixels_inside_the_band() {
    let center = egui::pos2(200.0, 200.0);
    let r = 133.4; // the dial tests' instrument radius
    let step = 2.0;

    // Idle cores: the annulus skip rule (`fill_outer <= inner`) submits no
    // wedge mesh at all — nothing paints in the band.
    let zero = painted_wedge_meshes(center, r, &[0.0; 8]);
    assert!(
        zero.is_empty(),
        "zero-usage cores must submit no wedge mesh, got {}",
        zero.len()
    );
    let (in_band, bleed, _) = band_coverage(&zero, center, r, step);
    assert_eq!((in_band, bleed), (0, 0));

    // Full usage: one mesh per wedge, covering ≥70% of the band grid points
    // (the ±2-viewBox-unit bar inset + grid quantization take the rest),
    // with zero bleed past the band edges.
    let full = painted_wedge_meshes(center, r, &[1.0; 8]);
    assert_eq!(full.len(), 8, "one wedge mesh per non-zero-usage core");
    let (full_in, full_bleed, band_total) = band_coverage(&full, center, r, step);
    assert!(
        full_in > 0,
        "usage=1.0 wedges must paint non-zero in-band pixels"
    );
    assert!(
        full_in as f32 >= 0.70 * band_total as f32,
        "expected the full band covered, got {full_in}/{band_total}"
    );
    assert_eq!(
        full_bleed, 0,
        "wedge pixels bled outside the 0.4r→0.6r band"
    );

    // Half usage: the fill grows to half the inset band — roughly half the
    // full coverage, never empty.
    let half = painted_wedge_meshes(center, r, &[0.5; 8]);
    let (half_in, _, _) = band_coverage(&half, center, r, step);
    assert!(
        (0.25..=0.55).contains(&(half_in as f32 / band_total as f32)),
        "usage=0.5 coverage off-scale: {half_in}/{band_total}"
    );
}

/// B5: the v1 250ms core-bar feel end to end at the default snappy cadence
/// — every pushed sample retargets the per-core wedge eases, each
/// transition completes inside its own poll tick (250ms ≤ 256ms), and the
/// next sample lands 6ms after settling: the bars stay continuously
/// re-armed (never the stale settled-between-samples feel of v1's old
/// 600ms cadence), with no jump at the retarget.
#[test]
fn core_bars_keep_the_250ms_feel_at_the_default_cadence() {
    let poll = ott_core::DEFAULT_POLL_INTERVAL_MS; // 256ms (T1)
    assert!(
        EASE_DURATION_MS <= poll,
        "the ease must fit inside one poll tick"
    );

    let mut anims = CpuAnims::new();
    let mut cpu = ott_core::SystemSnapshot::zeroed().cpu;
    cpu.per_core = vec![0.2; 4];
    anims.on_push(0, &cpu, 0);

    // Mid-tick: the first ease is in flight toward 0.2 …
    let mid = anims.eased_cores(EASE_DURATION_MS / 2)[0];
    assert!(mid > 0.0 && mid < 0.2, "ease in flight: {mid}");
    // … and lands exactly at +250ms — inside tick 0.
    assert!((anims.eased_cores(EASE_DURATION_MS)[0] - 0.2).abs() < 1e-6);

    // The next sample lands 6ms after settling: continuous retarget, no
    // jump (the ease restarts from the settled value).
    cpu.per_core = vec![0.8; 4];
    anims.on_push(1, &cpu, poll);
    assert!(
        (anims.eased_cores(poll)[0] - 0.2).abs() < 1e-6,
        "retarget must continue from the settled value"
    );
    // Completes 250ms after the new sample — still inside tick 1, so the
    // dial never shows a stale settled bar between samples.
    assert!((anims.eased_cores(poll + EASE_DURATION_MS)[0] - 0.8).abs() < 1e-6);
    assert!(poll + EASE_DURATION_MS <= 2 * poll, "ease fits tick 1");
}

/// Run [`paint_core_annulus`] in a headless egui pass and collect the wedge
/// meshes it submits (`Shape::Mesh` — the usage fills; the guide circles and
/// BG frame strokes ride other shape variants and are not probed here).
fn painted_wedge_meshes(center: Pos2, r: f32, per_core: &[f32]) -> Vec<egui::epaint::Mesh> {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| paint_core_annulus(ui.painter(), center, r, per_core),
    );
    let meshes: Vec<egui::epaint::Mesh> = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Mesh(mesh) => Some((**mesh).clone()),
            _ => None,
        })
        .collect();
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();
    meshes
}

/// Rasterize the wedge meshes onto a `step`-spaced grid around the dial:
/// count grid points inside any triangle, split into in-band
/// (`0.4r → 0.6r`) hits, bleed hits (covered but >1.5px outside the band —
/// the AA feather only reaches ~0.5px), and the total in-band grid points
/// (the coverage denominator).
fn band_coverage(
    meshes: &[egui::epaint::Mesh],
    center: Pos2,
    r: f32,
    step: f32,
) -> (usize, usize, usize) {
    let inner = CORE_INNER_FRACTION * r;
    let outer = CORE_OUTER_FRACTION * r;
    let lo = 0.38 * r;
    let hi = 0.62 * r;
    let mut in_band = 0usize;
    let mut bleed = 0usize;
    let mut band_total = 0usize;
    let mut y = center.y - hi;
    while y <= center.y + hi {
        let mut x = center.x - hi;
        while x <= center.x + hi {
            let p = egui::pos2(x, y);
            let d = (p - center).length();
            if d >= lo && d <= hi {
                if d >= inner && d <= outer {
                    band_total += 1;
                }
                if meshes.iter().any(|m| triangle_covers(m, p)) {
                    if d >= inner && d <= outer {
                        in_band += 1;
                    } else if d < inner - 1.5 || d > outer + 1.5 {
                        bleed += 1;
                    }
                }
            }
            x += step;
        }
        y += step;
    }
    (in_band, bleed, band_total)
}

/// `true` when `p` falls inside any triangle of `mesh` (edge-function test;
/// boundary points count as covered).
fn triangle_covers(mesh: &egui::epaint::Mesh, p: Pos2) -> bool {
    mesh.indices.chunks(3).any(|t| {
        let a = mesh.vertices[t[0] as usize].pos;
        let b = mesh.vertices[t[1] as usize].pos;
        let c = mesh.vertices[t[2] as usize].pos;
        let d1 = (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
        let d2 = (p.x - c.x) * (b.y - c.y) - (b.x - c.x) * (p.y - c.y);
        let d3 = (p.x - a.x) * (c.y - a.y) - (c.x - a.x) * (p.y - a.y);
        let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(has_neg && has_pos)
    })
}

/// SH4: the GPU orbit instances are the CPU circle tier's exact dots — the
/// shared [`temp_dots`] solver feeds both tiers (zero layout drift), packed
/// as `SHAPE_DOT` instances at the solver's centers/radii with the solver's
/// gradient color × fade alpha (the SH2 parity contract). The fixture
/// exercises every dot path: full opacity, the T20 mid-fade tail, the
/// white→red gradient band, and a `None` (unavailable) slot's graceful
/// absence.
#[cfg(feature = "gpu-shaders")]
#[test]
fn gpu_orbit_instances_match_the_cpu_circle_tier() {
    use crate::widgets::cpu::testutil::push_preseeded;
    use crate::widgets::gpu_shaders::{premultiplied_gamma, SHAPE_DOT};

    let r = 133.4; // the dial tests' instrument radius
    let center = egui::pos2(320.0, 320.0);
    // 108 pushes = 9 whole orbits: the head lands back on slot 11 and the
    // T20 fade clocks leave the ages 6–11 tail mid-fade (never zero here).
    let mut anims = CpuAnims::new();
    let now = push_preseeded(&mut anims, 108);
    let temps: Vec<Option<f32>> = (0..TEMP_SLOTS)
        .map(|i| match i {
            4 => None,                       // graceful absence: no dot on this slot
            9..=11 => Some(85.0 + i as f32), // 80–100°C gradient band
            _ => Some(50.0 + i as f32),      // white band
        })
        .collect();

    // The packer runs inside a headless pass (`SlotRing` carries a Painter).
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 640.0));
    let mut instances = Vec::new();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let ring = SlotRing {
                painter: ui.painter(),
                center,
                radius: r,
                newest_slot: TEMP_SLOTS - 1,
                fades: &anims.temp_fades,
                now_ms: now,
            };
            instances = super::gpu::orbit_dot_instances(&ring, &temps);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();

    // The CPU circle tier's dots: the same solver output, minus the fully
    // faded slots (the tier's skip rule).
    let dots: Vec<_> = temp_dots(r, &temps, TEMP_SLOTS - 1, &anims.temp_fades, now)
        .into_iter()
        .filter(|d| d.alpha > 0.0)
        .collect();
    assert_eq!(
        dots.len(),
        TEMP_SLOTS - 1,
        "fixture: one None slot, no fully-faded dot"
    );
    assert!(
        dots.iter().any(|d| d.alpha < 1.0),
        "fixture: the faded tail exercises the alpha path"
    );
    assert!(
        dots.iter().any(|d| d.color != crate::theme::PRIMARY),
        "fixture: the gradient band exercises the color path"
    );
    assert_eq!(
        instances.len(),
        dots.len(),
        "instance count must match the visible dots"
    );
    for (dot, inst) in dots.iter().zip(&instances) {
        let want = radial(center, dot.angle, dot.radius);
        assert_eq!(inst.pos, [want.x, want.y], "instance position drift");
        assert_eq!(inst.size, [dot.dot_radius, dot.dot_radius]);
        assert_eq!(inst.shape, SHAPE_DOT);
        // The CPU tier's exact color math: gradient color × fade alpha,
        // expanded to premultiplied gamma (SH2 parity contract).
        assert_eq!(
            inst.color,
            premultiplied_gamma(dot.color.gamma_multiply(dot.alpha))
        );
    }
}
