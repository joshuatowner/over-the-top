//! BA5: the battery-band placement helpers for the var_c recipe — the three
//! regime slots the E06 §4 card occupies while a battery snapshot exists
//! (split out of `var_c.rs` for the 500-line budget). GN6: the standard
//! bottom band also composes the embedded Global Network lens lane (the
//! lens helpers live in [`super::global_net`]).
//!
//! One rule governs all three slots: **off ⇒ 0px reserved gap**. With
//! `battery == false` every helper returns the battery-off geometry verbatim
//! (the recipe is byte-identical to the pre-BA5 layout), and with the band on
//! the slot only lands when it clears [`panel_min_size`](crate::layout::panel_min_size)
//!'s floor and the neighbours keep theirs — a starved slot drops honestly
//! instead of crushing the card.

use eframe::egui;

use super::super::{LayoutOptions, Panel};
use crate::layout::v1::{Lattice, GUTTER_CELLS};

/// BA5: the battery band height in lattice cells (2c = 100px: the widget's
/// 46px header band plus a readable horizon floor).
pub(super) const BATTERY_ROWS: usize = 2;
/// BA5: the standard bottom-band battery lane width in cells (8c = 400px,
/// the r2 card's 420px width minus the lattice gutters).
pub(super) const BATTERY_LANE_CELLS: usize = 8;
/// BA5: the disk floor the standard side-by-side split must preserve — the
/// 615px composite width rounded up to 13 lattice cells (650px). The GN6
/// lens lane honours the same floor ([`super::global_net::lane_fits`]).
pub(super) const SPLIT_DISK_MIN_CELLS: usize = 13;
/// BA5: minimum band width (cells) for the ultrawide center-column slot.
const LANE_MIN_CELLS: usize = 6;

/// BA5 standard + GN6: the bottom band, optionally split — the battery lane
/// rides the right edge beside the disk whenever the disk keeps its 13c
/// floor and the band is at least [`BATTERY_ROWS`] tall; otherwise the disk
/// keeps the full band and the battery honestly drops (battery-off
/// identity). GN6: with the lens gate on, the 8c lens lane seats left of the
/// battery (the battery keeps its right-edge slot) whenever
/// [`super::global_net::lane_fits`] clears the same floors — a cramped band
/// drops the newer lens lane first, so the BA5 split survives every cramp.
pub(super) fn standard_bottom_band(
    lat: &Lattice,
    nx: usize,
    y: usize,
    rows: usize,
    options: &LayoutOptions,
) -> Vec<(Panel, egui::Rect)> {
    let battery = options.battery_enabled;
    let global_net = options.global_net_enabled;
    let mut bat_lane = if battery && rows >= BATTERY_ROWS {
        BATTERY_LANE_CELLS
    } else {
        0
    };
    // The battery's own BA5 fit first: a too-narrow band drops the battery
    // before the disk floor gets crushed (the disk keeps the full band).
    if bat_lane > 0 && nx < BATTERY_LANE_CELLS + GUTTER_CELLS + SPLIT_DISK_MIN_CELLS {
        bat_lane = 0;
    }
    // GN6: the lens lane seats left of the *resolved* battery lane whenever
    // the band clears the same floors — a cramped band drops the newer lens
    // lane first, so the BA5 split survives every cramp.
    let gn_lane = if global_net
        && rows >= super::global_net::GN_ROWS
        && super::global_net::lane_fits(nx, bat_lane)
    {
        super::global_net::GN_LANE_CELLS
    } else {
        0
    };
    // Lane spans hug the right edge: battery innermost, lens beside it, one
    // gutter between the lanes and between the disk and the first lane.
    let bat_x0 = nx - bat_lane;
    let gn_x1 = if bat_lane > 0 {
        bat_x0 - GUTTER_CELLS
    } else {
        nx
    };
    let gn_x0 = gn_x1 - gn_lane;
    let first_lane_x0 = if gn_lane > 0 { gn_x0 } else { bat_x0 };
    let disk_w = if bat_lane > 0 || gn_lane > 0 {
        first_lane_x0 - GUTTER_CELLS
    } else {
        nx
    };
    let mut rects = Vec::new();
    let disk = lat.rect((0, y), (disk_w, rows));
    if lat.fits(disk) {
        rects.push((Panel::Disk, disk));
    }
    if gn_lane > 0 {
        let lens = lat.rect((gn_x0, y), (gn_lane, rows));
        if lat.fits(lens) {
            rects.push((Panel::GlobalNet, lens));
        }
    }
    if bat_lane > 0 {
        let bat = lat.rect((bat_x0, y), (bat_lane, rows));
        if lat.fits(bat) {
            rects.push((Panel::Battery, bat));
        }
    }
    rects
}

/// BA5 portrait: insert the full-width [`BATTERY_ROWS`] battery band above
/// the disk band when the disk can keep its [`DISK_MIN_ROWS`](super::DISK_MIN_ROWS)
/// floor below it; returns the battery rect (`None` = battery-off identity)
/// and the disk band's top row.
pub(super) fn portrait_battery_band(
    lat: &Lattice,
    nx: usize,
    disk_y: usize,
    ny: usize,
    battery: bool,
) -> (Option<egui::Rect>, usize) {
    if battery && ny >= disk_y + BATTERY_ROWS + GUTTER_CELLS + super::DISK_MIN_ROWS {
        let bat = lat.rect((0, disk_y), (nx, BATTERY_ROWS));
        if lat.fits(bat) {
            return (Some(bat), disk_y + BATTERY_ROWS + GUTTER_CELLS);
        }
    }
    (None, disk_y)
}

/// BA5 ultra-wide: reserve the bottom [`BATTERY_ROWS`] of the center-left
/// column for the battery when the column is at least [`LANE_MIN_CELLS`]
/// wide; returns the battery rect (`None` = battery-off identity) and the
/// rows the Memory/GPU stack shrinks by.
pub(super) fn ultrawide_battery_band(
    lat: &Lattice,
    x: usize,
    width: usize,
    ny: usize,
    battery: bool,
) -> (Option<egui::Rect>, usize) {
    if battery && width >= LANE_MIN_CELLS && ny >= BATTERY_ROWS + GUTTER_CELLS {
        let bat = lat.rect((x, ny - BATTERY_ROWS), (width, BATTERY_ROWS));
        if lat.fits(bat) {
            return (Some(bat), BATTERY_ROWS + GUTTER_CELLS);
        }
    }
    (None, 0)
}
