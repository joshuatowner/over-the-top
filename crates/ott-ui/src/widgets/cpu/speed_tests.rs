//! Unit tests for the speed arc + curved GHz label ([`super::speed`]): the
//! 76-tick 270° sweep, the fraction mapping, and the shared-baseline arc
//! placement of the `"{cur:.2} GHz / {max:.2} GHz"` run (PA8 optical
//! centering + PA12 one-baseline seat), plus the DF7 label-run decision
//! (the bare rated-max run for the macOS static-clock state). Split out of
//! `speed.rs` to keep it under the T24 500-line file-size gate (the
//! `history_tests.rs` pattern).

use eframe::egui::{self, Painter};

use crate::theme;
use crate::widgets::cpu::cores::CORE_OUTER_FRACTION;
use crate::widgets::cpu::history::HISTORY_INNER_FRACTION;
use crate::widgets::cpu::speed::{
    paint_speed_label, rotate_cw, speed_fraction, speed_label_glyphs, speed_label_max_text,
    speed_label_run, speed_label_text, speed_ticks, SpeedGlyph, LABEL_BOTTOM_ANGLE,
    SPEED_END_ANGLE, SPEED_LABEL_FRACTION, SPEED_LABEL_SIZE_VIEWBOX, SPEED_SEGMENTS,
    SPEED_START_ANGLE, SPEED_TICKS,
};
use crate::widgets::cpu::VIEWBOX_RADIUS;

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
    assert!((step - 0.02 * std::f32::consts::PI).abs() < 1e-6); // 3.6° per tick
}

#[test]
fn speed_tick_sweep_bounded_by_the_v1_end_angles_with_a_clear_6_oclock_gap() {
    let ticks = speed_ticks(100.0, 0.5);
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
}

#[test]
fn speed_ticks_light_white_up_to_the_speed_fraction() {
    // v1 SpeedBar: active when percent <= speed/maxSpeed.
    let ticks = speed_ticks(100.0, 0.5);
    // i/75 <= 0.5 → i ≤ 37.5 → 38 white ticks, the rest gray.
    assert_eq!(ticks.iter().filter(|t| t.active).count(), 38);
    assert!(!ticks.last().unwrap().active);

    // Full speed lights every tick; zero (and clamped-negative) fraction
    // keeps the ENTIRE arc dark (F2 — no lone tick-0 at "unknown speed");
    // over-range clamps to all-active.
    assert!(speed_ticks(100.0, 1.0).iter().all(|t| t.active));
    assert_eq!(
        speed_ticks(100.0, 0.0).iter().filter(|t| t.active).count(),
        0
    );
    assert!(speed_ticks(100.0, 2.0).iter().all(|t| t.active));
    assert_eq!(
        speed_ticks(100.0, -1.0).iter().filter(|t| t.active).count(),
        0
    );
}

/// F2: the zero-fraction arc stays COMPLETELY dark. `0.0 <= 0.0` used to
/// light tick 0 whenever the live clock was unknown (the macOS static-clock
/// degrade: `speed_fraction(None, Some(max)) == 0.0`), a lone white tick
/// reading as a measured 0% speed instead of "unknown". Any positive
/// fraction still lights its exact prefix as before.
#[test]
fn speed_ticks_stay_completely_dark_at_zero_fraction() {
    // The DF7 static-clock state end to end: no live avg + an honest rated
    // max → fraction 0.0 → all 76 ticks dark.
    let fraction = speed_fraction(None, Some(3.2));
    assert_eq!(fraction, 0.0);
    let ticks = speed_ticks(100.0, fraction);
    assert_eq!(ticks.len(), SPEED_TICKS);
    assert!(
        !ticks.iter().any(|t| t.active),
        "zero fraction lights nothing"
    );

    // A directly-supplied zero and a clamped-negative fraction stay dark.
    assert!(!speed_ticks(100.0, 0.0).iter().any(|t| t.active));
    assert!(!speed_ticks(100.0, -1.0).iter().any(|t| t.active));

    // Normal behavior for any positive fraction: the smallest representable
    // step (1/75) covers exactly ticks 0 and 1 — the prefix grammar is
    // unchanged, only the zero case went dark.
    let ticks = speed_ticks(100.0, 1.0 / SPEED_SEGMENTS as f32);
    assert_eq!(ticks.iter().filter(|t| t.active).count(), 2);
    assert!(ticks[0].active && ticks[1].active && !ticks[2].active);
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
    assert_eq!(speed_fraction(Some(f32::INFINITY), Some(3.6)), 0.0);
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

/// Headless painter (no GPU): galley layout is CPU-only, so glyph
/// geometry is unit-testable without the kittest harness.
fn label_painter() -> Painter {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    Painter::new(ctx, egui::LayerId::background(), egui::Rect::EVERYTHING)
}

#[test]
fn speed_label_text_matches_v1_format() {
    // SPEC §3.2: `"{cur:.2} GHz / {max:.2} GHz"` (e.g. 2.40 GHz / 3.60 GHz).
    assert_eq!(speed_label_text(2.4, 3.6), "2.40 GHz / 3.60 GHz");
    assert_eq!(speed_label_text(11.256, 16.0), "11.26 GHz / 16.00 GHz");
    assert_eq!(speed_label_text(0.0, 0.0), "0.00 GHz / 0.00 GHz");
}

/// DF7: the bare rated-max run — the v1 label grammar with the honest
/// ceiling alone (the macOS static-clock state), never a pair.
#[test]
fn speed_label_max_text_is_the_bare_rated_max_run() {
    assert_eq!(speed_label_max_text(3.2), "3.20 GHz");
    assert_eq!(speed_label_max_text(16.0), "16.00 GHz");
    assert_eq!(speed_label_max_text(0.0), "0.00 GHz");
    assert!(
        !speed_label_max_text(3.2).contains('/'),
        "never a fabricated pair"
    );
}

/// DF7: the label-run decision — the full pair with a live avg (SPEC §3.2,
/// unchanged), the bare max alone in the `(None, Some(max))` static-clock
/// state, and the existing dead label for everything dishonest (no max,
/// non-finite values, a *broken* avg — never masquerading as "no avg").
#[test]
fn speed_label_run_keeps_the_pair_and_restores_the_max_only_state() {
    // The live pair: unchanged v1 grammar.
    assert_eq!(
        speed_label_run(Some(2.0), Some(3.6)).as_deref(),
        Some("2.00 GHz / 3.60 GHz")
    );
    // The DF7 macOS state: no live avg + an honest rated max → max alone.
    assert_eq!(
        speed_label_run(None, Some(3.2)).as_deref(),
        Some("3.20 GHz")
    );
    // Nothing honest to show → the dead label.
    assert_eq!(speed_label_run(None, None), None);
    assert_eq!(speed_label_run(Some(2.0), None), None);
    assert_eq!(speed_label_run(None, Some(f32::NAN)), None);
    // A broken avg is a broken reading, not "no avg" — stays dead.
    assert_eq!(speed_label_run(Some(f32::NAN), Some(3.6)), None);
    assert_eq!(speed_label_run(Some(2.0), Some(f32::INFINITY)), None);
}

/// DF7 end to end: the headless paint of [`paint_speed_label`] follows the
/// run decision exactly — the static-clock frame inks the bare `3.20 GHz`
/// run in the 6-o'clock gap (whitespace glyphs paint nothing, so the
/// galley concat drops the space), the live frame still inks the pair, and
/// the dishonest frames (broken avg, nothing known) ink nothing at all.
#[test]
fn paint_speed_label_follows_the_run_decision() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let center = egui::pos2(195.0, 175.0);
    let r = 133.4;
    let inked_run = |avg: Option<f32>, max: Option<f32>| -> String {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::font_definitions());
        let mut snapshot = ott_core::SystemSnapshot::zeroed().cpu;
        snapshot.avg_freq_ghz = avg;
        snapshot.max_freq_ghz = max;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| paint_speed_label(ui.ctx(), ui.painter(), center, r, &snapshot),
        );
        // Headless: no backend applies the font-atlas delta — drop it
        // intentionally (the debug-asserted contract) before `output` drops.
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    };

    // The DF7 static-clock frame: the bare rated max, on the label arc.
    let static_frame = inked_run(None, Some(3.2));
    assert_eq!(static_frame, "3.20GHz", "the restored max rides the gap");
    // The live pair frame: unchanged.
    assert_eq!(inked_run(Some(2.0), Some(3.6)), "2.00GHz/3.60GHz");
    // Dishonest frames ink nothing (no panic, no stale ink).
    assert_eq!(inked_run(Some(f32::NAN), Some(3.6)), "");
    assert_eq!(inked_run(None, None), "");
}

#[test]
fn speed_label_glyphs_ride_symmetrically_on_the_seventy_percent_arc() {
    let r = 133.4;
    let center = egui::pos2(195.0, 175.0);
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
    let text = speed_label_text(2.0, 3.6);
    let painter = label_painter();
    let glyphs = speed_label_glyphs(&painter, center, r, &text, font.clone());
    assert_eq!(glyphs.len(), text.chars().count());
    let rho = SPEED_LABEL_FRACTION * r;
    // PA12: the shared vertical reference — the WHOLE run's ink-box center y.
    let full = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
    let run_ink_cy = full.rows[0].row.visuals.mesh_bounds.center().y;

    for glyph in &glyphs {
        // Every glyph's arc anchor rides the 0.7r mid-band arc exactly.
        let d = glyph.anchor - center;
        assert!((d.length() - rho).abs() < 1e-3);
        // Rotation follows the arc tangent: zero at 6 o'clock.
        assert!((glyph.rotation - (glyph.angle - LABEL_BOTTOM_ANGLE)).abs() < 1e-6);
        // Inside the speed arc's 90° 6-o'clock gap (±45°), so no tick is
        // overdrawn by the label.
        assert!((glyph.angle - LABEL_BOTTOM_ANGLE).abs() < 0.25 * std::f32::consts::PI);
        // Pivot math: rotating the galley-local placement reference (the
        // glyph's own ink center x + the run's shared ink center y) around
        // the pivot lands it exactly on the arc anchor — PA8 pins the ink,
        // PA12 shares one baseline y across the run.
        if !glyph.chr.is_whitespace() {
            let galley =
                painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
            let ink_cx = galley.rows[0].row.visuals.mesh_bounds.center().x;
            let landed = glyph.pos + rotate_cw(glyph.rotation, egui::vec2(ink_cx, run_ink_cy));
            assert!((landed - glyph.anchor).length() < 1e-3);
        }
    }

    // Reading order: angles strictly decrease left→right along the bottom.
    for pair in glyphs.windows(2) {
        assert!(pair[0].angle > pair[1].angle);
    }
    // The run is centered on 6 o'clock: the span midpoint mirrors around
    // π/2 (slack = half the end-advance difference over 2ρ, « 1°).
    let mid = (glyphs[0].angle + glyphs[glyphs.len() - 1].angle) * 0.5;
    assert!((mid - LABEL_BOTTOM_ANGLE).abs() < 0.05);
    // The glyph nearest 6 o'clock is upright (v1 bottom-half textPath).
    let upright = glyphs
        .iter()
        .min_by(|a, b| {
            (a.angle - LABEL_BOTTOM_ANGLE)
                .abs()
                .total_cmp(&(b.angle - LABEL_BOTTOM_ANGLE).abs())
        })
        .unwrap();
    assert!(upright.rotation.abs() < 0.05);
}

#[test]
fn speed_label_ink_sits_optically_centered_on_the_label_arc() {
    // PA8: the curved readout hung low in the 6 o'clock gap (the pivot
    // used the galley's logical baseline point, not the ink). PA12 keeps
    // that optical centering for the run as a whole — no glyph's ink
    // floats outside the run's own ink box around the 0.7r arc — while
    // every glyph seats on one shared baseline (pinned in the sibling
    // test). The upright 6-o'clock glyph — the run's middle glyph, whose
    // ink centers on the run's ink center — stays dead-centered on the
    // dial-center line.
    let r = 133.4;
    let center = egui::pos2(195.0, 175.0);
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
    let painter = label_painter();
    let text = speed_label_text(2.0, 3.6);
    let glyphs = speed_label_glyphs(&painter, center, r, &text, font.clone());
    let rho = SPEED_LABEL_FRACTION * r;
    let full = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
    let run_half = full.rows[0].row.visuals.mesh_bounds.height() * 0.5;
    let mut upright: Option<&SpeedGlyph> = None;

    for glyph in glyphs.iter().filter(|g| !g.chr.is_whitespace()) {
        let galley = painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
        let ink = galley.rows[0].row.visuals.mesh_bounds;
        let world = glyph.pos + rotate_cw(glyph.rotation, ink.center().to_vec2());
        // The shared-baseline seat keeps every ink box inside the run's own
        // optical envelope: the `.` sits low in the band, never hovering.
        let off = ((world - center).length() - rho).abs();
        assert!(
            off <= run_half + 0.5,
            "ink of {:?} floats {:.2}px outside the run's ink band",
            glyph.chr,
            off
        );
        match upright {
            Some(u)
                if (u.angle - LABEL_BOTTOM_ANGLE).abs()
                    <= (glyph.angle - LABEL_BOTTOM_ANGLE).abs() => {}
            _ => upright = Some(glyph),
        }
    }

    // The upright glyph straddling 6 o'clock: its world ink box mid-y
    // sits exactly rho below the dial center (slack covers the straddler's
    // sub-half-glyph corner rotation).
    let upright = upright.unwrap();
    let galley = painter.layout_no_wrap(upright.chr.to_string(), font.clone(), theme::PRIMARY);
    let ink = galley.rows[0].row.visuals.mesh_bounds;
    let top = (upright.pos + rotate_cw(upright.rotation, ink.min.to_vec2())).y;
    let bottom = (upright.pos + rotate_cw(upright.rotation, ink.max.to_vec2())).y;
    assert!(((top + bottom) * 0.5 - center.y - rho).abs() < 0.5);
}

#[test]
fn speed_label_decimal_point_seats_on_the_digits_shared_baseline() {
    // PA12: PA8 centered each glyph's OWN ink box on the arc; the `.`'s tiny
    // ink box (0.5px of ink above the baseline) centered on the arc floated
    // it ~4px above the digits' baseline. Pin the fix: every glyph — the
    // decimal points included — rides ONE common baseline arc, and the dot's
    // ink seats down with the digits instead of hovering on the arc.
    let r = 133.4;
    let center = egui::pos2(195.0, 175.0);
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
    let painter = label_painter();
    let text = speed_label_text(2.0, 3.6);
    let glyphs = speed_label_glyphs(&painter, center, r, &text, font.clone());
    let rho = SPEED_LABEL_FRACTION * r;

    // The run's shared references: the ink-box center y (the anchor's
    // partner) and the baseline y — identical in every single-glyph galley
    // (one font, one size).
    let full = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
    let full_row = &full.rows[0].row;
    let run_ink_cy = full_row.visuals.mesh_bounds.center().y;
    let baseline_y = full_row.glyphs[0].pos.y;
    // The shared baseline arc: the baseline seats `baseline_y - run_ink_cy`
    // outward from the label arc (y-down: below the ink center = farther
    // from the dial center at 6 o'clock).
    let rho_base = rho + baseline_y - run_ink_cy;
    assert!(
        rho_base > rho,
        "the baseline must seat outside the ink center"
    );

    let mut dots = 0;
    for glyph in glyphs.iter().filter(|g| !g.chr.is_whitespace()) {
        let galley = painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
        let row = &galley.rows[0].row;
        // One baseline for every glyph galley.
        assert!((row.glyphs[0].pos.y - baseline_y).abs() < 1e-4);
        // The glyph's baseline point — directly below its angular-slot
        // reference — lands exactly on the shared baseline arc.
        let ink_cx = row.visuals.mesh_bounds.center().x;
        let world = glyph.pos + rotate_cw(glyph.rotation, egui::vec2(ink_cx, baseline_y));
        assert!(
            ((world - center).length() - rho_base).abs() < 1e-3,
            "baseline of {:?} off the shared baseline arc",
            glyph.chr
        );
        dots += usize::from(glyph.chr == '.');
    }
    assert_eq!(dots, 2, "the run carries two decimal points");

    // The regression itself: the `.`'s ink center no longer rides the label
    // arc (PA8's float) — it seats between the arc and the shared baseline,
    // within the dot's own ink height of it.
    let dot = glyphs.iter().find(|g| g.chr == '.').unwrap();
    let dot_galley = painter.layout_no_wrap(".".to_owned(), font.clone(), theme::PRIMARY);
    let dot_ink = dot_galley.rows[0].row.visuals.mesh_bounds;
    let dot_world = dot.pos + rotate_cw(dot.rotation, dot_ink.center().to_vec2());
    let dot_radius = (dot_world - center).length();
    assert!(
        dot_radius > rho + 1.0,
        "the decimal point still floats on the arc"
    );
    assert!(dot_radius < rho_base + dot_ink.height());
}

#[test]
fn speed_label_stays_clear_of_adjacent_rings() {
    // Standard (r≈133.4) and ultrawide (r≈254) dials: the label ink must
    // sit between the per-core annulus outer edge (0.6r) and the history
    // ring inner edge (0.8r), and its angular run must fit the speed
    // arc's 90° gap — at every dial size (font and ρ scale with r).
    for r in [133.4f32, 254.0] {
        let rho = SPEED_LABEL_FRACTION * r;
        let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
        let painter = label_painter();
        let text = speed_label_text(2.0, 3.6);
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
        let row = &galley.rows[0].row;
        // The run's tessellated ink box (whitespace excluded): with the
        // ink centered on the arc it hangs `half` either side of rho.
        let ink_half = row.visuals.mesh_bounds.height() * 0.5;
        assert!(ink_half > 0.0, "label run must tessellate ink");

        // Radial: ink stays inside the 0.6r → 0.8r clearance band.
        assert!(rho - ink_half > CORE_OUTER_FRACTION * r + 1.0);
        assert!(rho + ink_half < HISTORY_INNER_FRACTION * r - 1.0);

        // Angular: the full run (all advances) fits the 90° gap.
        let total: f32 = row.glyphs.iter().map(|g| g.advance_width).sum();
        assert!(total / rho < 0.45 * std::f32::consts::PI);
    }
}

#[test]
fn speed_label_glyphs_degrade_gracefully() {
    let painter = label_painter();
    let font = theme::exo(theme::TAG_SIZE);
    // Empty text or a degenerate radius place nothing (no panics).
    assert!(speed_label_glyphs(&painter, egui::pos2(0.0, 0.0), 133.4, "", font.clone()).is_empty());
    assert!(speed_label_glyphs(
        &painter,
        egui::pos2(0.0, 0.0),
        0.0,
        "2.00 GHz / 3.60 GHz",
        font
    )
    .is_empty());
}
