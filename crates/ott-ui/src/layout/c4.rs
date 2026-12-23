//! R5: the C4 "Technical Drafting Sheet" standard topology — three columns
//! over a full-width bottom band, snapped to the 50px dot lattice:
//!
//! ```text
//! ┌────────┬──────────────────────────┬────────┐
//! │ CPU    │ MEMORY (+SWAP)           │ PROCESS│
//! ├────────┼──────────────────────────┤ ledger │
//! │PING/WEB│ NETWORK scatter dotflow  │ (full  │
//! │        │                          │ height)│
//! ├──────────────────────────────────┴────────┤
//! │ DISK cartridge bank (full width)          │
//! └───────────────────────────────────────────┘
//! ```
//!
//! Left column: CPU dial with PING/WEB probes below; center column: Memory
//! over the true scatter NETWORK dotflow; right column: the PROCESS ledger at
//! full height above the band; the bottom band carries the Disk Cartridge
//! Bank. Smaller standard grids fall back to the v1 band layout
//! (see [`super::v1::standard_panels`]).

use super::v1::{Lattice, NET_MIN_H_CELLS};
use super::Panel;

/// Left column width in lattice cells (the 6-cell CPU dial column).
const LEFT_CELLS: usize = 6;
/// Right ledger column width in lattice cells.
const RIGHT_CELLS: usize = 6;
/// Bottom DISK band floor in lattice cells (the crisp 150px strip).
const DISK_ROWS: usize = 3;
/// Tallest bottom DISK band: 8 cells (400px) so the Voronoi chart reaches
/// its 360px cap on tall/4K sheets.
const DISK_ROWS_MAX: usize = 8;
/// The probe column is capped so spare lattice stays breathing room
/// (C4 sheet: empty sheet space below PROBES), never a stretched widget.
const PINGWEB_MAX_ROWS: usize = 8;
/// Below this the probe badge pair cannot read.
const PINGWEB_MIN_ROWS: usize = 3;
/// Smallest grid that carries the C4 composition: 6+1+10+1+6 columns and
/// 6+1+6+1+3 rows. Smaller standard grids keep the v1 layout.
const MIN_GRID_CELLS: (usize, usize) = (24, 17);

/// `true` when `grid` is large enough for the C4 3-column + bottom-band
/// topology (the standard-layout gate in [`super::Layout::compute_with_options`]).
pub fn applies(grid: (usize, usize)) -> bool {
    grid.0 >= MIN_GRID_CELLS.0 && grid.1 >= MIN_GRID_CELLS.1
}

/// V4 bottom-band height: the 3-cell floor on the smallest C4 grid plus one
/// row per lattice row above the C4 minimum (capped at [`DISK_ROWS_MAX`]),
/// so the Voronoi disk chart gains room on tall/4K sheets. The network keeps
/// its 6-cell minimum at every size (`rows_top - cpu - 1 >= NET_MIN_H_CELLS`).
fn disk_rows(grid: (usize, usize)) -> usize {
    DISK_ROWS
        + grid
            .1
            .saturating_sub(MIN_GRID_CELLS.1)
            .min(DISK_ROWS_MAX - DISK_ROWS)
}

/// The complete C4 standard layout (CPU dial included) for a fitting grid.
/// Every span snaps to the lattice with 1-cell gutters; rects that cannot fit
/// are dropped gracefully, never overlapping.
pub fn panels(lat: &Lattice, grid: (usize, usize)) -> Vec<(Panel, egui::Rect)> {
    let cpu = LEFT_CELLS.min(grid.0).min(grid.1);
    let mut rects = Vec::new();
    let cpu_rect = lat.rect((0, 0), (cpu, cpu));
    if cpu < 1 || !lat.fits(cpu_rect) {
        return rects;
    }
    rects.push((Panel::Cpu, cpu_rect));

    // Column band: everything above the disk band minus one gutter row.
    let disk_rows = disk_rows(grid);
    let rows_top = grid.1.saturating_sub(disk_rows + 1);
    let center_x = LEFT_CELLS + 1;
    let center_w = grid.0.saturating_sub(LEFT_CELLS + RIGHT_CELLS + 2);
    let right_x = grid.0.saturating_sub(RIGHT_CELLS);

    // Center column: MEMORY over the NETWORK dotflow.
    let memory = lat.rect((center_x, 0), (center_w, cpu));
    if lat.fits(memory) {
        rects.push((Panel::Memory, memory));
    }
    let net_rows = rows_top.saturating_sub(cpu + 1);
    if net_rows >= NET_MIN_H_CELLS {
        let network = lat.rect((center_x, cpu + 1), (center_w, net_rows));
        if lat.fits(network) {
            rects.push((Panel::Network, network));
        }
    }

    // Left column: PING/WEB probes below the dial, capped height.
    let ping_rows = net_rows.min(PINGWEB_MAX_ROWS);
    if ping_rows >= PINGWEB_MIN_ROWS {
        let pingweb = lat.rect((0, cpu + 1), (LEFT_CELLS, ping_rows));
        if lat.fits(pingweb) {
            rects.push((Panel::PingWeb, pingweb));
        }
    }

    // Right column: the PROCESS ledger at full column-band height.
    let processes = lat.rect((right_x, 0), (RIGHT_CELLS, rows_top));
    if lat.fits(processes) {
        rects.push((Panel::Processes, processes));
    }

    // Bottom band: the full-width DISK cartridge bank.
    let disk = lat.rect((0, rows_top + 1), (grid.0, disk_rows));
    if lat.fits(disk) {
        rects.push((Panel::Disk, disk));
    }

    rects
}
