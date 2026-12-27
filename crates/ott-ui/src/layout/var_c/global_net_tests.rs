//! GN6: var_c embedded-lens slot tests — the standard bottom-band lane
//! (beside the disk, left of the battery lane), the portrait band stacked
//! above the battery/disk stack, the ultra-wide honest drop, and the
//! 0px gate-off identity (the recipe is the pre-GN6 layout verbatim).

use super::super::{active_panels, panel_min_size, LayoutOptions, Panel};
use super::var_c_panels;

use crate::layout::{lattice_margin, point_to_pixel};

fn layout(w: f32, h: f32, gpu: bool, battery: bool, gn: bool) -> Vec<(Panel, egui::Rect)> {
    var_c_panels(
        egui::vec2(w, h),
        LayoutOptions {
            gpu_enabled: gpu,
            battery_enabled: battery,
            global_net_enabled: gn,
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

/// Standard 1440×900 (27×17): the 3c bottom band seats the 8c lens lane at
/// the right edge (battery off — the lens takes the battery's BA5 slot);
/// the disk keeps its 18c remainder over the 615px floor.
#[test]
fn standard_seats_the_lens_lane() {
    let rects = layout(1440.0, 900.0, false, false, true);
    assert_eq!(
        rect_of(&rects, Panel::GlobalNet),
        cells(1440.0, 900.0, (19, 14, 27, 17))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(1440.0, 900.0, (0, 14, 18, 17))
    );
}

/// GN6 0px identity: with the gate off the recipe is the pre-GN6 layout
/// verbatim — the disk keeps the full band and no lens lane exists.
#[test]
fn standard_gate_off_is_pre_gn6_identity() {
    let off = layout(1440.0, 900.0, false, false, false);
    assert!(!has(&off, Panel::GlobalNet));
    assert_eq!(
        rect_of(&off, Panel::Disk),
        cells(1440.0, 900.0, (0, 14, 27, 17))
    );
}

/// The battery keeps its right-edge BA5 slot on the cramped 1440×900 band
/// (27c < the 31c the lens needs beside it): the lens honestly drops and
/// the BA5 split survives unchanged.
#[test]
fn standard_battery_wins_the_cramped_band() {
    let with_gn = layout(1440.0, 900.0, false, true, true);
    let battery_only = layout(1440.0, 900.0, false, true, false);
    assert!(!has(&with_gn, Panel::GlobalNet));
    assert_eq!(with_gn, battery_only);
    assert_eq!(
        rect_of(&with_gn, Panel::Battery),
        cells(1440.0, 900.0, (19, 14, 27, 17))
    );
}

/// Standard 1920×1080 (37×20): the wide band seats all three lanes — the
/// 19c disk, the 8c lens and the 8c battery, one gutter between the lanes
/// (battery innermost at the right edge, the BA5 order).
#[test]
fn standard_wide_seats_disk_lens_and_battery() {
    let rects = layout(1920.0, 1080.0, false, true, true);
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(1920.0, 1080.0, (0, 14, 19, 20))
    );
    assert_eq!(
        rect_of(&rects, Panel::GlobalNet),
        cells(1920.0, 1080.0, (20, 14, 28, 20))
    );
    assert_eq!(
        rect_of(&rects, Panel::Battery),
        cells(1920.0, 1080.0, (29, 14, 37, 20))
    );
}

/// Portrait 900×1800 (17×35, GPU on): the full-width 3c lens band stacks
/// above the battery band above the disk band — every floor keeps (T3: the
/// comfortable 5c dotflow strip shifts the whole tail down two rows).
#[test]
fn portrait_seats_the_lens_band_above_the_stack() {
    let rects = layout(900.0, 1800.0, true, true, true);
    assert_eq!(
        rect_of(&rects, Panel::GlobalNet),
        cells(900.0, 1800.0, (0, 23, 17, 26))
    );
    assert_eq!(
        rect_of(&rects, Panel::Battery),
        cells(900.0, 1800.0, (0, 27, 17, 29))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(900.0, 1800.0, (0, 30, 17, 35))
    );
}

/// Portrait 900×1400 (the accepted table): the tail is exactly full — the
/// lens honestly drops (the BA5-era table is untouched).
#[test]
fn portrait_starved_tail_drops_the_lens() {
    let rects = layout(900.0, 1400.0, true, false, true);
    assert!(!has(&rects, Panel::GlobalNet));
}

/// M2: the ultra-wide regime never places the lens — the 2-tier stacking
/// is fully packed and carving the PROCESS strip would fragment the grammar
/// (the documented honest drop; the pop-out stays reachable elsewhere).
#[test]
fn ultrawide_never_places_the_lens() {
    let rects = layout(2400.0, 600.0, true, false, true);
    assert!(!has(&rects, Panel::GlobalNet));
}

/// The gated choke-point: every emitted lens rect clears the 300×130
/// legibility floor (8c/3c = 400×150px at the anchors) — the M1 contract
/// extended over the GN6 lane.
#[test]
fn gated_lens_lane_clears_the_floor() {
    let size = egui::vec2(1440.0, 900.0);
    let rects = active_panels(
        size,
        LayoutOptions {
            global_net_enabled: true,
            ..Default::default()
        },
    );
    let lens = rect_of(&rects, Panel::GlobalNet);
    let min = panel_min_size(Panel::GlobalNet);
    assert!(lens.width() >= min.x && lens.height() >= min.y);
}
