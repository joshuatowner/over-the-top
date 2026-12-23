//! FI1: the full multi-resolution integration sweep — the complete
//! cross-product of every layout gate (the five task resolutions × GPU ×
//! battery × alerts bar × Global Network lens = 80 combinations) over the
//! gated [`active_panels`] choke-point: zero overlap, `panel_min_size`
//! floors, viewport containment, top-bar band clearance, and the core
//! ledger set at every combination.
//!
//! The per-phase sweeps each pinned one gate in isolation (M1: 15
//! resolutions × GPU × lens; P0.2: bar ON/OFF reservation; BA5: the battery
//! band's three regime slots); this is the final integration pass proving
//! the gates **compose** — no combination starves a floor, overlaps a
//! neighbour, or clips the reserved bar band.

use super::min_size_sweep_tests::{
    p0_2_assert_core_set_survives, p0_2_assert_structural_invariants,
};
use super::{active_panels, LayoutOptions, Panel};

/// FI1: the five task verification resolutions (the P0.2 sweep set): the
/// two desktop anchors, the `HDMI-1` ultrawide, and the hi-dpi pair.
const FI1_RESOLUTIONS: [(f32, f32); 5] = [
    (1440.0, 900.0),
    (1920.0, 1080.0),
    (2560.0, 733.0),
    (3440.0, 1440.0),
    (3840.0, 2160.0),
];

/// FI1: the full gate cross-product — every emitted rect clears its
/// `panel_min_size` floor, stays pairwise disjoint and in-bounds, lands below
/// the reserved band when the bar is ON (zero panel/bar overlap), and the
/// core ledger set survives in every gate state.
#[test]
fn fi1_full_gate_cross_product_invariants() {
    for (w, h) in FI1_RESOLUTIONS {
        for gpu in [false, true] {
            for battery in [false, true] {
                for bar in [false, true] {
                    for gn in [false, true] {
                        let rects = active_panels(
                            egui::vec2(w, h),
                            LayoutOptions {
                                gpu_enabled: gpu,
                                battery_enabled: battery,
                                top_bar_enabled: bar,
                                global_net_enabled: gn,
                            },
                        );
                        p0_2_assert_structural_invariants(w, h, gpu, bar, &rects);
                        p0_2_assert_core_set_survives(w, h, gpu, bar, &rects);
                    }
                }
            }
        }
    }
}

/// FI1: the battery gate contract over the full cross-product — OFF reserves
/// exactly 0px (no Battery rect at any combination, the E06 §4 desktop
/// identity) and ON seats the band at every task anchor in every gate state
/// (all five resolutions keep room for the 2c band / 8c lane beside the
/// disk's 13c floor, or in the ultrawide center-column reserve).
#[test]
fn fi1_battery_gate_contract() {
    for (w, h) in FI1_RESOLUTIONS {
        for gpu in [false, true] {
            for bar in [false, true] {
                for gn in [false, true] {
                    let off = active_panels(
                        egui::vec2(w, h),
                        LayoutOptions {
                            gpu_enabled: gpu,
                            battery_enabled: false,
                            top_bar_enabled: bar,
                            global_net_enabled: gn,
                        },
                    );
                    assert!(
                        !off.iter().any(|(p, _)| *p == Panel::Battery),
                        "battery OFF reserved space at {w}x{h} gpu={gpu} bar={bar} gn={gn}"
                    );
                    let on = active_panels(
                        egui::vec2(w, h),
                        LayoutOptions {
                            gpu_enabled: gpu,
                            battery_enabled: true,
                            top_bar_enabled: bar,
                            global_net_enabled: gn,
                        },
                    );
                    assert!(
                        on.iter().any(|(p, _)| *p == Panel::Battery),
                        "battery ON dropped its band at {w}x{h} gpu={gpu} bar={bar} gn={gn}"
                    );
                }
            }
        }
    }
}
