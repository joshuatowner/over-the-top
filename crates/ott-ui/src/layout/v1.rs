//! v1's dot-lattice band/row reference math (v1 `engine/default.tsx` +
//! `engine/row.tsx`): the legacy CPU-size rule, the standard second-band
//! table, the ultra-wide single-row table, and the shared [`Lattice`]
//! point mapping — the pure reference calculators behind
//! [`super::Layout::compute`].
//!
//! The **active** production layout is [`super::active_panels`] (the var_c
//! recipe); these tables remain as pure reference math with their own unit
//! tests in [`super::tests`]. The C4 topology lives in [`super::c4`].

use super::{point_to_pixel, LayoutMode, Panel};

/// Maximum CPU dial size in grid cells (v1 `min(6, H, W)` rule).
pub(super) const MAX_CPU_CELLS: usize = 6;
/// Minimum CPU share of lattice height (v1 raise-to-30% rule).
pub(super) const MIN_CPU_HEIGHT_FRACTION: f32 = 0.3;
/// Gutter between widgets in grid cells (v1 `engine/default.tsx` `padding = 1`).
pub(super) const GUTTER_CELLS: usize = 1;
/// v1 standard net dotflow block minimums (`engine/default.tsx`: hidden
/// unless the block reaches both 14 wide and 6 tall).
pub(super) const NET_MIN_W_CELLS: usize = 14;
pub(super) const NET_MIN_H_CELLS: usize = 6;
/// v1 standard ping/web block: hidden below 6 cells wide (or without the net
/// band, which also gates it in v1).
pub(super) const PINGWEB_MIN_CELLS: usize = 6;
/// v1 processes list minimum footprint on both axes.
pub(super) const MIN_PROCESSES_CELLS: usize = 3;
/// v1 row-engine fixed lane widths (`engine/row.tsx`).
pub(super) const ROW_NET_CELLS: usize = 10;
pub(super) const ROW_PING_CELLS: usize = 6;

/// Lattice-to-pixel mapping for one layout pass: viewport bounds plus the
/// per-axis centering margins (v1 `points.ts` `pointToPixel`).
pub(super) struct Lattice {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) margin_x: f32,
    pub(super) margin_y: f32,
}

impl Lattice {
    /// Pixel rect for the grid-cell span starting at `from`, `cells` per axis.
    pub(super) fn rect(&self, from: (usize, usize), cells: (usize, usize)) -> egui::Rect {
        let min = egui::pos2(
            point_to_pixel(from.0 as f32, self.margin_x),
            point_to_pixel(from.1 as f32, self.margin_y),
        );
        let max = egui::pos2(
            point_to_pixel((from.0 + cells.0) as f32, self.margin_x),
            point_to_pixel((from.1 + cells.1) as f32, self.margin_y),
        );
        egui::Rect::from_two_pos(min, max)
    }

    /// `true` when `rect` stays within the viewport bounds.
    pub(super) fn fits(&self, rect: egui::Rect) -> bool {
        rect.max.x <= self.width && rect.max.y <= self.height
    }
}

/// CPU dial size in grid cells: standard clamps to v1's `min(6, H, W)` and
/// raises it to 30% of the lattice height when that still fits; ultra-wide
/// runs the dial at full grid height (`engine/default.tsx` / `engine/row.tsx`).
pub(super) fn cpu_cell_count(
    mode: LayoutMode,
    grid: (usize, usize),
    w: f32,
    lat: &Lattice,
) -> usize {
    match mode {
        LayoutMode::Standard => {
            let base = MAX_CPU_CELLS.min(grid.1).min(grid.0);
            let raised = (MIN_CPU_HEIGHT_FRACTION * grid.1 as f32).ceil() as usize;
            if (base as f32) / (grid.1 as f32) < MIN_CPU_HEIGHT_FRACTION
                && raised <= grid.0
                && point_to_pixel(raised as f32, lat.margin_x) <= w
            {
                raised
            } else {
                base
            }
        }
        LayoutMode::UltraWide => grid.1,
    }
}

/// Standard-layout panels after the CPU (`engine/default.tsx`): Memory fills
/// the top row, then the second band (see [`standard_band`]).
pub(super) fn standard_panels(
    lat: &Lattice,
    grid: (usize, usize),
    cpu_cells: usize,
) -> Vec<(Panel, egui::Rect)> {
    let full_cpu_cells = cpu_cells + GUTTER_CELLS;
    let mut rects = Vec::new();

    let memory_cells = grid.0.saturating_sub(full_cpu_cells);
    if memory_cells >= 1 {
        let memory_rect = lat.rect((full_cpu_cells, 0), (memory_cells, cpu_cells));
        if lat.fits(memory_rect) {
            rects.push((Panel::Memory, memory_rect));
        }
    }

    rects.extend(standard_band(lat, grid, full_cpu_cells));
    rects
}

/// The standard second band below the CPU+Memory row (`engine/default.tsx`):
/// Network (hidden <14×6 cells), PingWeb (hidden <6 wide or without the net
/// band), Processes, and Disk — v1's conditional-hiding minimums, in v1's
/// placement order.
pub(super) fn standard_band(
    lat: &Lattice,
    grid: (usize, usize),
    full_cpu_cells: usize,
) -> Vec<(Panel, egui::Rect)> {
    let network_width = grid.0.min(NET_MIN_W_CELLS);
    let available_network_height = grid.1.saturating_sub(full_cpu_cells);
    let network_height = available_network_height.min(NET_MIN_H_CELLS);
    let network_visible = network_width >= NET_MIN_W_CELLS && network_height >= NET_MIN_H_CELLS;
    let network_total_width = if network_visible {
        GUTTER_CELLS + network_width
    } else {
        0
    };

    let pingweb_width = grid
        .0
        .saturating_sub(GUTTER_CELLS + network_width)
        .min(PINGWEB_MIN_CELLS);
    let pingweb_visible = pingweb_width >= PINGWEB_MIN_CELLS && network_height > 0;
    let pingweb_total_width = if pingweb_visible {
        GUTTER_CELLS + pingweb_width
    } else {
        0
    };

    let mut rects = Vec::new();
    if network_visible {
        rects.push((
            Panel::Network,
            lat.rect((0, full_cpu_cells), (network_width, network_height)),
        ));
    }
    if pingweb_visible {
        rects.push((
            Panel::PingWeb,
            lat.rect(
                (network_width + GUTTER_CELLS, full_cpu_cells + GUTTER_CELLS),
                (
                    pingweb_width,
                    network_height.saturating_sub(GUTTER_CELLS * 2),
                ),
            ),
        ));
    }

    let processes_width = grid
        .0
        .saturating_sub(network_total_width + pingweb_total_width);
    let processes_height = grid.1.saturating_sub(full_cpu_cells);
    if processes_width >= MIN_PROCESSES_CELLS && processes_height >= MIN_PROCESSES_CELLS {
        rects.push((
            Panel::Processes,
            lat.rect(
                (network_total_width + pingweb_total_width, full_cpu_cells),
                (processes_width, processes_height),
            ),
        ));
    }

    // v1's un-gated disk quirk: raw net+ping block width, remaining rows.
    let disk_height = grid
        .1
        .saturating_sub(full_cpu_cells + network_height + GUTTER_CELLS);
    let disk_width = network_width + pingweb_width + GUTTER_CELLS;
    if disk_height > 0 && disk_width > 0 {
        rects.push((
            Panel::Disk,
            lat.rect(
                (0, full_cpu_cells + network_height + GUTTER_CELLS),
                (disk_width, disk_height),
            ),
        ));
    }

    rects
}

/// Ultra-wide row panels after the CPU (`engine/row.tsx`): Memory (minus the
/// fixed net + ping lane columns), an optional 2-cell GPU strip, the net/ping
/// lanes, and the bottom processes strip.
pub(super) fn ultrawide_panels(
    lat: &Lattice,
    grid: (usize, usize),
    cpu_cells: usize,
    gpu_enabled: bool,
) -> Vec<(Panel, egui::Rect)> {
    let full_cpu_cells = cpu_cells + GUTTER_CELLS;
    let memory_height = if gpu_enabled {
        grid.1.saturating_sub(GUTTER_CELLS * 3)
    } else {
        grid.1
    };
    let network_total_cells = ROW_NET_CELLS + GUTTER_CELLS;
    let ping_total_cells = ROW_PING_CELLS + GUTTER_CELLS;
    let memory_width = grid
        .0
        .saturating_sub(full_cpu_cells + network_total_cells + ping_total_cells);
    if memory_width < 1 {
        return Vec::new();
    }

    let mut rects = Vec::new();
    let memory_rect = lat.rect((full_cpu_cells, 0), (memory_width, memory_height));
    if lat.fits(memory_rect) {
        rects.push((Panel::Memory, memory_rect));
    }

    if gpu_enabled {
        let gpu_rect = lat.rect(
            (full_cpu_cells, grid.1.saturating_sub(GUTTER_CELLS * 2)),
            (memory_width, GUTTER_CELLS * 2),
        );
        if lat.fits(gpu_rect) {
            rects.push((Panel::Gpu, gpu_rect));
        }
    }

    let network_x = full_cpu_cells + memory_width + GUTTER_CELLS;
    let status_x = network_x + ROW_NET_CELLS + GUTTER_CELLS;
    let lane_height = grid.1.saturating_sub(GUTTER_CELLS * 4);
    let network_rect = lat.rect((network_x, 0), (ROW_NET_CELLS, lane_height));
    if lat.fits(network_rect) {
        rects.push((Panel::Network, network_rect));
    }
    let ping_rect = lat.rect((status_x, 0), (ROW_PING_CELLS, lane_height));
    if lat.fits(ping_rect) {
        rects.push((Panel::PingWeb, ping_rect));
    }

    let processes_rect = lat.rect(
        (network_x, grid.1.saturating_sub(GUTTER_CELLS * 3)),
        (
            ROW_NET_CELLS + ROW_PING_CELLS + GUTTER_CELLS,
            GUTTER_CELLS * 3,
        ),
    );
    if lat.fits(processes_rect) {
        rects.push((Panel::Processes, processes_rect));
    }

    rects
}
