//! GN6: the embedded Global Network lens slots for the var_c recipe — the
//! portrait band stacked above the battery/disk stack (split out of
//! `var_c.rs` for the 500-line budget). The standard bottom-band lane is
//! composed by [`super::battery`]'s band helper (which owns the right-edge
//! lane order: battery innermost, lens beside it) and consults
//! [`lane_fits`] here.
//!
//! The rules mirror the BA5 battery slots: the lens only lands when it
//! clears [`panel_min_size`](crate::layout::panel_min_size)'s floor and every
//! neighbour keeps theirs — a starved slot drops honestly instead of crushing
//! the card, and with the gate off the recipe is the pre-GN6 layout verbatim
//! (0px reserved gap). The battery band is never displaced by the newer
//! slot: the portrait fit check reserves its rows up front.
//!
//! **Ultra-wide has no slot (documented honest drop):** the M2 clean 2-tier
//! stacking is fully packed at every aspect ratio in the sweep — the CPU dial
//! fills its column, the Memory/GPU column and the right block (Network +
//! Ping/Web over the PROCESS strip) fill theirs, and every candidate band is
//! already at its floor. Carving the lens out of the PROCESS strip would
//! fragment the M2 grammar and shrink a floored panel, so the regime omits
//! it instead (the pop-out stays reachable on the regimes that place it).

use eframe::egui;

use super::battery::{BATTERY_LANE_CELLS, SPLIT_DISK_MIN_CELLS};
use crate::layout::v1::{Lattice, GUTTER_CELLS};
use crate::layout::LayoutOptions;

/// GN6: the embedded lens band height in lattice cells (3c = 150px: the 28px
/// identity band plus the 90px dot-matrix body floor plus padding — the
/// panel's 130px legibility floor rounded up to the lattice).
pub(super) const GN_ROWS: usize = 3;
/// GN6: the standard bottom-band lens lane width in cells (8c = 400px, the
/// battery lane's width — the dot-matrix preview wants the same glance
/// footprint).
pub(super) const GN_LANE_CELLS: usize = 8;

/// GN6 portrait: insert the full-width [`GN_ROWS`] lens band above the
/// battery/disk stack when the tail seats it **and** the battery's existing
/// fit still holds below (the BA5 band is never displaced by the newer
/// slot). Returns the lens rect (`None` = the gate-off / starved identity)
/// and the tail row the battery/disk helpers continue from.
pub(super) fn portrait_band(
    lat: &Lattice,
    nx: usize,
    stack_y: usize,
    ny: usize,
    options: &LayoutOptions,
) -> (Option<egui::Rect>, usize) {
    let global_net = options.global_net_enabled;
    let battery = options.battery_enabled;
    // The lens lands only when the tail keeps every floor below it: the
    // battery band (+ gutter) when the battery is on — its own helper then
    // always finds its room — else the disk's Voronoi-safe floor.
    let tail_floor = if battery {
        super::battery::BATTERY_ROWS + GUTTER_CELLS + super::DISK_MIN_ROWS
    } else {
        super::DISK_MIN_ROWS
    };
    if global_net && ny >= stack_y + GN_ROWS + GUTTER_CELLS + tail_floor {
        let lens = lat.rect((0, stack_y), (nx, GN_ROWS));
        if lat.fits(lens) {
            return (Some(lens), stack_y + GN_ROWS + GUTTER_CELLS);
        }
    }
    (None, stack_y)
}

/// GN6 standard: whether the bottom band seats the lens lane — the disk's
/// 13c floor + the 8c lens + the battery lane (when present, `bat_lane` is
/// its resolved width) + the gutters between them. Cramped bands drop the
/// newer lens lane first; the battery's own fit is the BA5 split check.
pub(super) fn lane_fits(nx: usize, bat_lane: usize) -> bool {
    let bat = if bat_lane > 0 {
        BATTERY_LANE_CELLS + GUTTER_CELLS
    } else {
        0
    };
    nx >= SPLIT_DISK_MIN_CELLS + GN_LANE_CELLS + GUTTER_CELLS + bat
}
