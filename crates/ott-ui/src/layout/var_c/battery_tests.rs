//! BA5: var_c battery-band tests — the three-regime slot tables (standard
//! bottom-band split, portrait band above the disk, ultrawide center-column
//! reserve), the 0px battery-off identity, and the min-size / non-overlap /
//! in-bounds invariants with the band on.

use super::super::{active_panels, panel_min_size, LayoutOptions, Panel};
use super::{battery, var_c_panels};

use crate::layout::{lattice_margin, point_to_pixel};

fn layout(w: f32, h: f32, gpu: bool, battery: bool) -> Vec<(Panel, egui::Rect)> {
    var_c_panels(
        egui::vec2(w, h),
        LayoutOptions {
            gpu_enabled: gpu,
            battery_enabled: battery,
            ..Default::default()
        },
    )
}

fn has(rects: &[(Panel, egui::Rect)], panel: Panel) -> bool {
    rects.iter().any(|(p, _)| *p == panel)
}

fn rect_of(rects: &[(Panel, egui::Rect)], panel: Panel) -> egui::Rect {
    rects
        .iter()
        .find(|(p, _)| *p == panel)
        .unwrap_or_else(|| panic!("{panel:?} missing from var_c layout"))
        .1
}

/// Exact lattice rect for the cell span at a viewport (the production
/// mapping: `25 + margin + 50 * point`).
fn cells(w: f32, h: f32, span: (usize, usize, usize, usize)) -> egui::Rect {
    let (cx0, cy0, cx1, cy1) = span;
    let mx = lattice_margin(w);
    let my = lattice_margin(h);
    egui::Rect::from_min_max(
        egui::pos2(
            point_to_pixel(cx0 as f32, mx),
            point_to_pixel(cy0 as f32, my),
        ),
        egui::pos2(
            point_to_pixel(cx1 as f32, mx),
            point_to_pixel(cy1 as f32, my),
        ),
    )
}

/// Standard 1440×900: the bottom band splits — the battery lane rides the
/// right edge (8c/400px) beside the disk's 18c remainder; every other panel
/// keeps its battery-off rect.
#[test]
fn standard_battery_on_splits_the_bottom_band() {
    let rects = layout(1440.0, 900.0, false, true);
    assert_eq!(
        rect_of(&rects, Panel::Battery),
        cells(1440.0, 900.0, (19, 14, 27, 17))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(1440.0, 900.0, (0, 14, 18, 17))
    );
    let bat = rect_of(&rects, Panel::Battery);
    assert_eq!(bat.width(), battery::BATTERY_LANE_CELLS as f32 * 50.0);
    let off = layout(1440.0, 900.0, false, false);
    for panel in [Panel::Cpu, Panel::Memory, Panel::Network, Panel::Processes] {
        assert_eq!(
            rect_of(&rects, panel),
            rect_of(&off, panel),
            "{panel:?} moved"
        );
    }
}

/// Portrait battery stacking: 900×1500 (17×29) seats the full-width 2c band
/// above the disk band's 3c floor. T3: on the exactly-full 27-row 900×1400
/// tail the comfortable 5c dotflow strip leaves the battery two rows short,
/// so it honestly drops and the disk keeps its 4c band — on and off are
/// byte-identical there.
#[test]
fn portrait_battery_on_stacks_above_the_disk_band() {
    let rects = layout(900.0, 1500.0, true, true);
    assert_eq!(
        rect_of(&rects, Panel::Battery),
        cells(900.0, 1500.0, (0, 23, 17, 25))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(900.0, 1500.0, (0, 26, 17, 29))
    );
    let starved = layout(900.0, 1400.0, true, true);
    assert!(
        !has(&starved, Panel::Battery),
        "the comfortable dotflow strip starves the battery band out"
    );
    assert_eq!(
        rect_of(&starved, Panel::Disk),
        cells(900.0, 1400.0, (0, 23, 17, 27))
    );
}

/// Ultra-wide HDMI-1 2560×733: the battery reserves the center-left
/// column's bottom 2c; Memory shrinks and the GPU strip rides above it.
#[test]
fn ultrawide_battery_on_reserves_the_center_column() {
    let rects = layout(2560.0, 733.0, true, true);
    assert_eq!(
        rect_of(&rects, Panel::Battery),
        cells(2560.0, 733.0, (14, 11, 34, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Gpu),
        cells(2560.0, 733.0, (14, 7, 34, 10))
    );
    assert_eq!(
        rect_of(&rects, Panel::Memory),
        cells(2560.0, 733.0, (14, 0, 34, 6))
    );
    let off = layout(2560.0, 733.0, true, false);
    assert_eq!(
        rect_of(&off, Panel::Memory),
        cells(2560.0, 733.0, (14, 0, 34, 9))
    );
    assert_eq!(
        rect_of(&off, Panel::Gpu),
        cells(2560.0, 733.0, (14, 10, 34, 13))
    );
}

/// The 0px reserved gap: with the band off no regime emits a Battery rect at
/// any GPU state (the layout is the pre-BA5 recipe verbatim).
#[test]
fn battery_off_is_the_zero_gap_identity() {
    for (w, h) in [
        (900.0f32, 1400.0f32),
        (1440.0, 900.0),
        (1920.0, 1080.0),
        (2560.0, 733.0),
    ] {
        for gpu in [false, true] {
            let rects = layout(w, h, gpu, false);
            assert!(
                !has(&rects, Panel::Battery),
                "{w}x{h} gpu={gpu} reserved battery space"
            );
        }
    }
}

/// A starved canvas drops the band honestly: at 1100×600 the standard bottom
/// band cannot seat the 8c lane beside the disk's 13c floor, so the disk
/// keeps the full band and no Battery rect lands (== battery-off identity).
#[test]
fn battery_drops_when_it_cannot_clear_the_floors() {
    let on = layout(1100.0, 600.0, false, true);
    let off = layout(1100.0, 600.0, false, false);
    assert!(
        !has(&on, Panel::Battery),
        "a 11c band must not crush the disk floor"
    );
    assert_eq!(rect_of(&on, Panel::Disk), rect_of(&off, Panel::Disk));
}

/// Every emitted battery rect clears the `panel_min_size` floor, stays
/// pairwise disjoint and in-bounds across the sweep resolutions × GPU states.
#[test]
fn battery_on_sweep_clears_floors_and_invariants() {
    for (w, h) in [
        (900.0f32, 1400.0f32),
        (1440.0, 900.0),
        (1920.0, 1080.0),
        (2560.0, 733.0),
        (3840.0, 2160.0),
    ] {
        for gpu in [false, true] {
            let rects = active_panels(
                egui::vec2(w, h),
                LayoutOptions {
                    gpu_enabled: gpu,
                    battery_enabled: true,
                    ..Default::default()
                },
            );
            let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h));
            for (panel, r) in &rects {
                let min = panel_min_size(*panel);
                assert!(
                    r.width() >= min.x && r.height() >= min.y,
                    "{panel:?} {r:?} below its {min:?} floor at {w}x{h} gpu={gpu}"
                );
                assert!(
                    screen.contains_rect(*r),
                    "{panel:?} {r:?} escapes {screen:?} at {w}x{h} gpu={gpu}"
                );
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    assert!(
                        !rects[i].1.intersect(rects[j].1).is_positive(),
                        "{:?}/{:?} overlap at {w}x{h} gpu={gpu}",
                        rects[i].0,
                        rects[j].0
                    );
                }
            }
        }
    }
    // The three task regimes all seat the band when enabled (the portrait
    // regime at 900×1500 — T3's comfortable 5c dotflow strip starves the
    // battery out of the exactly-full 27-row 900×1400 tail, see
    // `portrait_battery_on_stacks_above_the_disk_band`).
    assert!(has(&layout(1440.0, 900.0, false, true), Panel::Battery));
    assert!(has(&layout(900.0, 1500.0, false, true), Panel::Battery));
    assert!(has(&layout(2560.0, 733.0, false, true), Panel::Battery));
}
