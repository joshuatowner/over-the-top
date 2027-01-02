//! M1: structural min-size invariant sweep — the gated [`active_panels`]
//! choke-point over 15 resolutions × both GPU states (TASKS.md M1): every
//! emitted `(panel, rect)` clears `panel_min_size`, rects stay pairwise
//! disjoint and strictly in-bounds.
//!
//! Gate findings for the M2 ultra-wide rewrite (TASKS.md M1 note): at
//! `2560×733` and `3840×1100` the current var_c row emits **no** sub-minimum
//! rect, so the gate hides nothing there — but at `2560×733` GPU-on the
//! Memory band is a 150px-wide sliver (8 cell columns) that passes the floor
//! yet still needs M2's 2-tier widening. The gate only bites at the
//! degenerate sizes: `600×400` drops its 550×150 Disk band (under the 615px
//! honest composite width), `400×300` drops the 1-cell dial and the 350×150
//! Disk, and `200×200` emits nothing at all.

use super::{
    active_panels, panel_min_size, top_bar_reservation, var_c, LayoutOptions, Panel, TOP_BAR_HEIGHT,
};

/// The M1 sweep resolutions (TASKS.md M1): the portrait anchor, the desktop
/// anchors, the `2560×733` / `3840×1100` ultra-wide pair, and the three
/// degenerate sizes.
const RESOLUTIONS: [(f32, f32); 15] = [
    (900.0, 1400.0),
    (1024.0, 768.0),
    (1280.0, 720.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1920.0, 1080.0),
    (2560.0, 733.0),
    (2560.0, 1440.0),
    (3440.0, 1440.0),
    (3840.0, 1100.0),
    (3840.0, 2160.0),
    (2400.0, 600.0),
    (600.0, 400.0),
    (400.0, 300.0),
    (200.0, 200.0),
];

/// The M1 invariant sweep: min-size clearance, pairwise disjointness, and
/// in-bounds emission at every resolution × GPU state × GN6 lens gate
/// (the lens lane must never break an invariant at any anchor — the
/// cramped bands drop it honestly instead of crushing a floor).
#[test]
fn m1_sweep_gated_active_panels_invariants() {
    for (w, h) in RESOLUTIONS {
        for gpu in [false, true] {
            for gn in [false, true] {
                let size = egui::vec2(w, h);
                let rects = active_panels(
                    size,
                    LayoutOptions {
                        gpu_enabled: gpu,
                        global_net_enabled: gn,
                        ..Default::default()
                    },
                );
                let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
                for (panel, rect) in &rects {
                    let min = panel_min_size(*panel);
                    assert!(
                        rect.width() >= min.x && rect.height() >= min.y,
                        "{panel:?} {rect:?} is below its {min:?} minimum at {w}x{h} gpu={gpu} gn={gn}"
                    );
                    assert!(
                        screen.contains_rect(*rect),
                        "{panel:?} {rect:?} escapes {screen:?} at {w}x{h} gpu={gpu} gn={gn}"
                    );
                }
                for i in 0..rects.len() {
                    for j in (i + 1)..rects.len() {
                        assert!(
                            !rects[i].1.intersect(rects[j].1).is_positive(),
                            "{:?} {:?} overlaps {:?} {:?} at {w}x{h} gpu={gpu} gn={gn}",
                            rects[i].0,
                            rects[i].1,
                            rects[j].0,
                            rects[j].1
                        );
                    }
                }
            }
        }
    }
}

/// Pin every [`panel_min_size`] value to the SHAPE_CONSTRAINTS §8 audit
/// (real painter geometry) as raised by the `min-size-visual-audit` V2 visual
/// audit (`refactor/research/min_size_audit/REPORT.md`) so the floors can
/// never drift silently.
#[test]
fn m1_panel_min_size_pins_audit_floors() {
    assert_eq!(panel_min_size(Panel::Cpu), egui::vec2(150.0, 150.0));
    assert_eq!(panel_min_size(Panel::Memory), egui::vec2(190.0, 140.0));
    assert_eq!(panel_min_size(Panel::Network), egui::vec2(301.0, 68.0));
    assert_eq!(panel_min_size(Panel::PingWeb), egui::vec2(180.0, 180.0));
    assert_eq!(panel_min_size(Panel::Processes), egui::vec2(280.0, 150.0));
    assert_eq!(panel_min_size(Panel::Disk), egui::vec2(615.0, 140.0));
    assert_eq!(panel_min_size(Panel::Gpu), egui::vec2(160.0, 80.0));
    assert_eq!(panel_min_size(Panel::Battery), egui::vec2(280.0, 100.0));
    // GN6: the embedded lens floor — 28px identity band + 90px dot-matrix
    // body floor + 12px frame padding, 300px tag + count + trigger width.
    assert_eq!(panel_min_size(Panel::GlobalNet), egui::vec2(300.0, 130.0));
}

/// V3: the six audit resolutions (the 2400×600 / 2560×733 ultrawide pair,
/// the 1440×900 / 1920×1080 desktop anchors and the 3440×1440 / 3840×2160
/// hi-dpi pair) keep **every** panel the raw var_c recipe emits in both GPU
/// states — the raised floors drop nothing at any production anchor — and the
/// core ledger set (CPU/Memory/Network/PingWeb/Processes, +GPU when enabled)
/// is always present.
#[test]
fn v3_audit_resolutions_gate_drops_nothing() {
    const AUDIT_RESOLUTIONS: [(f32, f32); 6] = [
        (2400.0, 600.0),
        (2560.0, 733.0),
        (1440.0, 900.0),
        (1920.0, 1080.0),
        (3440.0, 1440.0),
        (3840.0, 2160.0),
    ];
    for (w, h) in AUDIT_RESOLUTIONS {
        for gpu in [false, true] {
            let size = egui::vec2(w, h);
            let raw = var_c::var_c_panels(
                size,
                LayoutOptions {
                    gpu_enabled: gpu,
                    ..Default::default()
                },
            );
            let gated = active_panels(
                size,
                LayoutOptions {
                    gpu_enabled: gpu,
                    ..Default::default()
                },
            );
            for (panel, rect) in &raw {
                assert!(
                    gated.iter().any(|(p, _)| p == panel),
                    "{panel:?} {rect:?} emitted at {w}x{h} gpu={gpu} was dropped by the gate"
                );
            }
            let mut required = vec![
                Panel::Cpu,
                Panel::Memory,
                Panel::Network,
                Panel::PingWeb,
                Panel::Processes,
            ];
            if gpu {
                required.push(Panel::Gpu);
            }
            for panel in required {
                assert!(
                    gated.iter().any(|(p, _)| *p == panel),
                    "{panel:?} missing from the gated layout at {w}x{h} gpu={gpu}"
                );
            }
        }
    }
}

/// The gate is the clean filter choke-point: rects the raw recipe still
/// emits below their floor are dropped by [`active_panels`] while the
/// legible panels survive.
#[test]
fn m1_gate_drops_sub_minimum_rects() {
    // 600×400 (11×7 grid): the recipe emits a 550×150 disk band — under the
    // 615px honest composite width the gate drops it; the 150×150 dial sits
    // exactly on its floor and the 200×150 Memory band clears both.
    let raw = var_c::var_c_panels(egui::vec2(600.0, 400.0), LayoutOptions::default());
    assert!(raw.iter().any(|(p, _)| *p == Panel::Disk));
    let gated = active_panels(egui::vec2(600.0, 400.0), LayoutOptions::default());
    assert!(!gated.iter().any(|(p, _)| *p == Panel::Disk));
    assert!(gated.iter().any(|(p, _)| *p == Panel::Cpu));
    assert!(gated.iter().any(|(p, _)| *p == Panel::Memory));

    // 400×300 (7×5 grid): the 1-cell 50×50 dial and the 350×150 disk both
    // fall under their floors — nothing legible survives.
    let gated = active_panels(egui::vec2(400.0, 300.0), LayoutOptions::default());
    assert!(gated.is_empty());

    // 200×200 is sub-budget: the recipe emits nothing at all.
    assert!(active_panels(egui::vec2(200.0, 200.0), LayoutOptions::default()).is_empty());
}

/// P0.2: the five task verification resolutions — the two desktop anchors,
/// the `HDMI-1` ultrawide, and the hi-dpi pair.
const P0_2_RESOLUTIONS: [(f32, f32); 5] = [
    (1440.0, 900.0),
    (1920.0, 1080.0),
    (2560.0, 733.0),
    (3440.0, 1440.0),
    (3840.0, 2160.0),
];

/// P0.2: pin the `TopBarReservation` contract — exactly `0.0` when the bar is
/// OFF (zero-gap identity) and the HUD band when ON. W1b: Round 4 Option C
/// steps the band up to 44px; the drift window stays ±2px around it.
#[test]
fn p0_2_top_bar_reservation_contract() {
    assert_eq!(top_bar_reservation(false), 0.0);
    assert_eq!(top_bar_reservation(true), TOP_BAR_HEIGHT);
    assert!(
        (42.0..=46.0).contains(&TOP_BAR_HEIGHT),
        "TOP_BAR_HEIGHT {TOP_BAR_HEIGHT} drifted outside the 42–46px HUD band"
    );
}

/// P0.2: per-rect structural invariants — the `panel_min_size` floor, full
/// viewport containment, the reserved-band clearance when the bar is ON, and
/// pairwise disjointness. `pub(super)`: the FI1 full-gate sweep reuses it.
pub(super) fn p0_2_assert_structural_invariants(
    w: f32,
    h: f32,
    gpu: bool,
    bar: bool,
    rects: &[(Panel, egui::Rect)],
) {
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h));
    for (panel, rect) in rects {
        let min = panel_min_size(*panel);
        assert!(
            rect.width() >= min.x && rect.height() >= min.y,
            "{panel:?} {rect:?} below its {min:?} minimum at {w}x{h} gpu={gpu} bar={bar}"
        );
        assert!(
            screen.contains_rect(*rect),
            "{panel:?} {rect:?} escapes {screen:?} at {w}x{h} gpu={gpu} bar={bar}"
        );
        if bar {
            assert!(
                rect.min.y >= TOP_BAR_HEIGHT,
                "{panel:?} {rect:?} overlaps the {TOP_BAR_HEIGHT}px top-bar band at {w}x{h} gpu={gpu}"
            );
        }
    }
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            assert!(
                !rects[i].1.intersect(rects[j].1).is_positive(),
                "{:?} {:?} overlaps {:?} {:?} at {w}x{h} gpu={gpu} bar={bar}",
                rects[i].0,
                rects[i].1,
                rects[j].0,
                rects[j].1
            );
        }
    }
}

/// P0.2: the core ledger set always survives — the reservation reflows
/// honestly instead of starving panels out. `pub(super)`: the FI1 full-gate
/// sweep reuses it.
pub(super) fn p0_2_assert_core_set_survives(
    w: f32,
    h: f32,
    gpu: bool,
    bar: bool,
    rects: &[(Panel, egui::Rect)],
) {
    let mut required = vec![
        Panel::Cpu,
        Panel::Memory,
        Panel::Network,
        Panel::PingWeb,
        Panel::Processes,
    ];
    if gpu {
        required.push(Panel::Gpu);
    }
    for panel in required {
        assert!(
            rects.iter().any(|(p, _)| *p == panel),
            "{panel:?} missing from the layout at {w}x{h} gpu={gpu} bar={bar}"
        );
    }
}

/// P0.2: bar OFF is exactly the bar-free layout — the zero-gap identity at
/// every task resolution × GPU state.
#[test]
fn p0_2_top_bar_off_is_bar_free_identity() {
    for (w, h) in P0_2_RESOLUTIONS {
        for gpu in [false, true] {
            let size = egui::vec2(w, h);
            let rects = active_panels(
                size,
                LayoutOptions {
                    gpu_enabled: gpu,
                    top_bar_enabled: false,
                    ..Default::default()
                },
            );
            let baseline = active_panels(
                size,
                LayoutOptions {
                    gpu_enabled: gpu,
                    ..Default::default()
                },
            );
            assert_eq!(
                rects, baseline,
                "bar OFF diverges from the bar-free layout at {w}x{h} gpu={gpu}"
            );
        }
    }
}

/// P0.2: the bar ON/OFF sweep at the five task resolutions × GPU states —
/// every emitted rect clears its `panel_min_size` floor, stays pairwise
/// disjoint and in-bounds, lands below the reserved band when the bar is ON
/// (zero overlap), and the core ledger set survives in both states.
#[test]
fn p0_2_top_bar_sweep_invariants() {
    for (w, h) in P0_2_RESOLUTIONS {
        for gpu in [false, true] {
            for bar in [false, true] {
                let rects = active_panels(
                    egui::vec2(w, h),
                    LayoutOptions {
                        gpu_enabled: gpu,
                        top_bar_enabled: bar,
                        ..Default::default()
                    },
                );
                p0_2_assert_structural_invariants(w, h, gpu, bar, &rects);
                p0_2_assert_core_set_survives(w, h, gpu, bar, &rects);
            }
        }
    }
}
