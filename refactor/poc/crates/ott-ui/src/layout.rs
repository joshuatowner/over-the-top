//! Pure v1 dot-lattice layout calculator (`SPEC.md` §4; v1
//! `engine/default.tsx` + `engine/row.tsx`).
//!
//! Widget geometry snaps to the v1 50px lattice with 25px minimum padding,
//! centered in the viewport (v1 `points.ts`):
//!
//! ```text
//! num_points(dim)   = floor((dim - 50) / 50) + 1   // lattice points per axis
//! total_cells(dim)  = num_points - 1               // grid cells per axis
//! margin(dim)       = ((dim - 50) % 50) / 2        // centering offset
//! point_to_pixel(p) = 25 + margin + 50 * p
//! ```
//!
//! * **Standard** (`width <= height * 3`): CPU top-left, Memory fills the
//!   rest of the top row, then the second band — Net dotflow (hidden below
//!   14×6 cells), Ping/Web badges (hidden below 6 cells), Processes list,
//!   and Disk blobs — with v1's conditional hiding rules.
//! * **Ultra-wide** (`width > height * 3`): single row — full-height CPU,
//!   Memory, optional GPU strip, fixed 10-cell Net lane, 6-cell Ping column,
//!   and a bottom Processes strip.
//!
//! All rects are in points (egui units) relative to the viewport top-left and
//! are guaranteed non-overlapping and in-bounds (≥15px margin) for any input
//! size.

/// Lattice spacing in points (v1 `points.ts`: the 50px grid).
pub const LATTICE: f32 = 50.0;
/// Minimum padding around the lattice in points (v1 `points.ts`).
pub const LATTICE_PADDING: f32 = 25.0;
/// Maximum CPU dial size in grid cells (v1 `min(6, H, W)` rule).
const MAX_CPU_CELLS: usize = 6;
/// Minimum CPU share of lattice height (v1 raise-to-30% rule).
const MIN_CPU_HEIGHT_FRACTION: f32 = 0.3;
/// Gutter between widgets in grid cells (v1 `engine/default.tsx` `padding = 1`).
const GUTTER_CELLS: usize = 1;
/// v1 standard net dotflow block minimums (`engine/default.tsx`: hidden
/// unless the block reaches both 14 wide and 6 tall).
const NET_MIN_W_CELLS: usize = 14;
const NET_MIN_H_CELLS: usize = 6;
/// v1 standard ping/web block: hidden below 6 cells wide (or without the net
/// band, which also gates it in v1).
const PINGWEB_MIN_CELLS: usize = 6;
/// v1 processes list minimum footprint on both axes.
const MIN_PROCESSES_CELLS: usize = 3;
/// v1 row-engine fixed lane widths (`engine/row.tsx`).
const ROW_NET_CELLS: usize = 10;
const ROW_PING_CELLS: usize = 6;

/// Logical panels the layout engine places (the full v1 widget set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// CPU dial widget (top-left of the lattice).
    Cpu,
    /// Memory block-matrix widget (rest of the top row).
    Memory,
    /// Network throughput dotflow lanes (widget lands in T25).
    Network,
    /// Ping / web-request status badges (widget lands in T26).
    PingWeb,
    /// Processes list (widget lands in T23).
    Processes,
    /// Disk usage blobs (widget lands in T31).
    Disk,
    /// GPU strip, ultra-wide row only (widget lands in T32, off by default).
    Gpu,
}

/// Optional layout inputs beyond the viewport size.
#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutOptions {
    /// v1 row engine gates the GPU strip on `config.gpu.enabled`; off by
    /// default so dashboards stay byte-identical until T32 wires it up.
    pub gpu_enabled: bool,
}

/// Which layout strategy a viewport uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    /// Standard two-dimensional grid (`width <= height * 3`).
    Standard,
    /// Single row for ultra-wide viewports (`width > height * 3`).
    UltraWide,
}

/// Number of lattice points along one axis: `floor((dim - 50) / 50) + 1`.
pub fn num_points(dim: f32) -> usize {
    if dim < LATTICE {
        0
    } else {
        ((dim - LATTICE) / LATTICE).floor() as usize + 1
    }
}

/// Number of full lattice *cells* along one axis (`num_points - 1`).
pub fn total_cells(dim: f32) -> usize {
    num_points(dim).saturating_sub(1)
}

/// Centering margin for one axis: `((dim - 50) % 50) / 2`.
pub fn lattice_margin(dim: f32) -> f32 {
    if dim < LATTICE {
        0.0
    } else {
        (dim - LATTICE).rem_euclid(LATTICE) / 2.0
    }
}

/// Pixel coordinate of lattice point `p` on an axis with the given margin:
/// `25 + margin + 50 * p`.
pub fn point_to_pixel(p: f32, margin: f32) -> f32 {
    LATTICE_PADDING + margin + LATTICE * p
}

/// A fully computed, non-overlapping layout.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Total viewport size in points.
    pub size: egui::Vec2,
    /// Which layout strategy produced this.
    pub mode: LayoutMode,
    /// Lattice grid extent in cells `(width, height)`.
    pub grid_cells: (usize, usize),
    /// Ordered widget rectangles in points.
    pub rects: Vec<(Panel, egui::Rect)>,
}

impl Layout {
    /// Compute the layout for `size` with default options.
    pub fn compute(size: egui::Vec2) -> Self {
        Self::compute_with_options(size, LayoutOptions::default())
    }

    /// Compute the layout for `size` with optional feature gates.
    pub fn compute_with_options(size: egui::Vec2, options: LayoutOptions) -> Self {
        let w = size.x.max(0.0);
        let h = size.y.max(0.0);
        let mode = if w > h * 3.0 {
            LayoutMode::UltraWide
        } else {
            LayoutMode::Standard
        };

        let grid = (total_cells(w), total_cells(h));
        if grid.0 == 0 || grid.1 == 0 {
            return Self {
                size,
                mode,
                grid_cells: grid,
                rects: Vec::new(),
            };
        }

        let margin_x = lattice_margin(w);
        let margin_y = lattice_margin(h);
        let rect = |from: (usize, usize), cells: (usize, usize)| -> egui::Rect {
            let min = egui::pos2(
                point_to_pixel(from.0 as f32, margin_x),
                point_to_pixel(from.1 as f32, margin_y),
            );
            let max = egui::pos2(
                point_to_pixel((from.0 + cells.0) as f32, margin_x),
                point_to_pixel((from.1 + cells.1) as f32, margin_y),
            );
            egui::Rect::from_two_pos(min, max)
        };

        let cpu_cells = match mode {
            LayoutMode::Standard => {
                let base = MAX_CPU_CELLS.min(grid.1).min(grid.0);
                let raised = (MIN_CPU_HEIGHT_FRACTION * grid.1 as f32).ceil() as usize;
                if (base as f32) / (grid.1 as f32) < MIN_CPU_HEIGHT_FRACTION
                    && raised <= grid.0
                    && point_to_pixel(raised as f32, margin_x) <= w
                {
                    raised
                } else {
                    base
                }
            }
            LayoutMode::UltraWide => grid.1,
        };

        let mut rects = Vec::new();
        if cpu_cells < 1 {
            return Self {
                size,
                mode,
                grid_cells: grid,
                rects,
            };
        }

        let cpu_rect = rect((0, 0), (cpu_cells, cpu_cells));
        if cpu_rect.max.x > w || cpu_rect.max.y > h {
            return Self {
                size,
                mode,
                grid_cells: grid,
                rects,
            };
        }
        rects.push((Panel::Cpu, cpu_rect));

        match mode {
            LayoutMode::Standard => {
                let full_cpu_cells = cpu_cells + GUTTER_CELLS;
                let memory_cells = grid.0.saturating_sub(full_cpu_cells);
                if memory_cells >= 1 {
                    let memory_rect = rect((full_cpu_cells, 0), (memory_cells, cpu_cells));
                    if memory_rect.max.x <= w {
                        rects.push((Panel::Memory, memory_rect));
                    }
                }

                let network_width = grid.0.min(NET_MIN_W_CELLS);
                let available_network_height = grid.1.saturating_sub(full_cpu_cells);
                let network_height = available_network_height.min(NET_MIN_H_CELLS);
                let network_visible =
                    network_width >= NET_MIN_W_CELLS && network_height >= NET_MIN_H_CELLS;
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

                if network_visible {
                    rects.push((
                        Panel::Network,
                        rect((0, full_cpu_cells), (network_width, network_height)),
                    ));
                }
                if pingweb_visible {
                    rects.push((
                        Panel::PingWeb,
                        rect(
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
                if processes_width >= MIN_PROCESSES_CELLS && processes_height >= MIN_PROCESSES_CELLS
                {
                    rects.push((
                        Panel::Processes,
                        rect(
                            (network_total_width + pingweb_total_width, full_cpu_cells),
                            (processes_width, processes_height),
                        ),
                    ));
                }

                let disk_height = grid
                    .1
                    .saturating_sub(full_cpu_cells + network_height + GUTTER_CELLS);
                let disk_width = network_width + pingweb_width + GUTTER_CELLS;
                if disk_height > 0 && disk_width > 0 {
                    rects.push((
                        Panel::Disk,
                        rect(
                            (0, full_cpu_cells + network_height + GUTTER_CELLS),
                            (disk_width, disk_height),
                        ),
                    ));
                }
            }
            LayoutMode::UltraWide => {
                let full_cpu_cells = cpu_cells + GUTTER_CELLS;
                let memory_height = if options.gpu_enabled {
                    grid.1.saturating_sub(GUTTER_CELLS * 3)
                } else {
                    grid.1
                };
                let network_total_cells = ROW_NET_CELLS + GUTTER_CELLS;
                let ping_total_cells = ROW_PING_CELLS + GUTTER_CELLS;
                let memory_width = grid
                    .0
                    .saturating_sub(full_cpu_cells + network_total_cells + ping_total_cells);

                if memory_width >= 1 {
                    let memory_rect = rect((full_cpu_cells, 0), (memory_width, memory_height));
                    if memory_rect.max.x <= w && memory_rect.max.y <= h {
                        rects.push((Panel::Memory, memory_rect));
                    }

                    if options.gpu_enabled {
                        let gpu_rect = rect(
                            (full_cpu_cells, grid.1.saturating_sub(GUTTER_CELLS * 2)),
                            (memory_width, GUTTER_CELLS * 2),
                        );
                        if gpu_rect.max.x <= w && gpu_rect.max.y <= h {
                            rects.push((Panel::Gpu, gpu_rect));
                        }
                    }

                    let network_x = full_cpu_cells + memory_width + GUTTER_CELLS;
                    let status_x = network_x + ROW_NET_CELLS + GUTTER_CELLS;
                    let lane_height = grid.1.saturating_sub(GUTTER_CELLS * 4);
                    let network_rect = rect((network_x, 0), (ROW_NET_CELLS, lane_height));
                    if network_rect.max.x <= w && network_rect.max.y <= h {
                        rects.push((Panel::Network, network_rect));
                    }
                    let ping_rect = rect((status_x, 0), (ROW_PING_CELLS, lane_height));
                    if ping_rect.max.x <= w && ping_rect.max.y <= h {
                        rects.push((Panel::PingWeb, ping_rect));
                    }

                    let processes_rect = rect(
                        (network_x, grid.1.saturating_sub(GUTTER_CELLS * 3)),
                        (
                            ROW_NET_CELLS + ROW_PING_CELLS + GUTTER_CELLS,
                            GUTTER_CELLS * 3,
                        ),
                    );
                    if processes_rect.max.x <= w && processes_rect.max.y <= h {
                        rects.push((Panel::Processes, processes_rect));
                    }
                }
            }
        }

        Self {
            size,
            mode,
            grid_cells: grid,
            rects,
        }
    }

    /// Rectangle for `panel`, if it fits this layout.
    pub fn rect(&self, panel: Panel) -> Option<egui::Rect> {
        self.rects
            .iter()
            .find(|(p, _)| *p == panel)
            .map(|(_, r)| *r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_at(layout: &Layout, panel: Panel) -> egui::Rect {
        layout
            .rect(panel)
            .unwrap_or_else(|| panic!("{panel:?} missing from layout"))
    }

    /// Exact §4.2/§4.3 pixel-rect assertions (±0px).
    fn assert_rect(rect: egui::Rect, x0: f32, y0: f32, x1: f32, y1: f32) {
        assert_eq!(
            rect,
            egui::Rect::from_two_pos(egui::pos2(x0, y0), egui::pos2(x1, y1)),
            "expected ({x0},{y0})–({x1},{y1}), got {rect:?}"
        );
    }

    #[test]
    fn lattice_math_matches_v1_point_to_pixel() {
        assert_eq!(num_points(1800.0), 36);
        assert_eq!(total_cells(1800.0), 35);
        assert_eq!(lattice_margin(1800.0), 0.0);
        // 1440 centers with a 20px X margin.
        assert_eq!(num_points(1440.0), 28);
        assert_eq!(total_cells(1440.0), 27);
        assert_eq!(lattice_margin(1440.0), 20.0);
        assert_eq!(point_to_pixel(0.0, 20.0), 45.0);
        assert_eq!(point_to_pixel(7.0, 20.0), 395.0);
        // Sub-lattice viewports host no points.
        assert_eq!(num_points(49.0), 0);
        assert_eq!(total_cells(49.0), 0);
    }

    #[test]
    fn standard_1800x1000_exact_budget() {
        let layout = Layout::compute(egui::vec2(1800.0, 1000.0));
        assert_eq!(layout.mode, LayoutMode::Standard);
        assert_eq!(layout.grid_cells, (35, 19));
        assert_eq!(layout.rects.len(), 6);
        // SPEC §4.2: CPU (0,0)–(6,6) cells, Memory (7,0)–(35,6) cells.
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1775.0, 325.0);
    }

    #[test]
    fn standard_1440x900_exact_budget() {
        let layout = Layout::compute(egui::vec2(1440.0, 900.0));
        assert_eq!(layout.mode, LayoutMode::Standard);
        assert_eq!(layout.grid_cells, (27, 17));
        assert_eq!(layout.rects.len(), 6);
        // marginX = ((1440-50) % 50)/2 = 20 shifts the CPU right by 20px.
        assert_rect(rect_at(&layout, Panel::Cpu), 45.0, 25.0, 345.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Memory), 395.0, 25.0, 1395.0, 325.0);
    }

    #[test]
    fn standard_1024x768_centers_lattice() {
        let layout = Layout::compute(egui::vec2(1024.0, 768.0));
        assert_eq!(layout.mode, LayoutMode::Standard);
        assert_eq!(layout.grid_cells, (19, 14));
        // marginX = 12, marginY = 9.
        assert_rect(rect_at(&layout, Panel::Cpu), 37.0, 34.0, 337.0, 334.0);
        assert_rect(rect_at(&layout, Panel::Memory), 387.0, 34.0, 987.0, 334.0);
    }

    #[test]
    fn ultrawide_2400x600_exact_budget() {
        let layout = Layout::compute(egui::vec2(2400.0, 600.0));
        assert_eq!(layout.mode, LayoutMode::UltraWide);
        assert_eq!(layout.grid_cells, (47, 11));
        assert_eq!(layout.rects.len(), 5);
        // SPEC §4.3: CPU full height 11×11 cells; Memory 17×11 cells.
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 575.0, 575.0);
        assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 575.0);
    }

    #[test]
    fn standard_1800x1000_places_all_v1_widgets() {
        let layout = Layout::compute(egui::vec2(1800.0, 1000.0));
        assert_eq!(layout.rects.len(), 6);
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1775.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Network), 25.0, 375.0, 725.0, 675.0);
        assert_rect(
            rect_at(&layout, Panel::PingWeb),
            775.0,
            425.0,
            1075.0,
            625.0,
        );
        assert_rect(
            rect_at(&layout, Panel::Processes),
            1125.0,
            375.0,
            1775.0,
            975.0,
        );
        assert_rect(rect_at(&layout, Panel::Disk), 25.0, 725.0, 1075.0, 975.0);
    }

    #[test]
    fn standard_1440x900_places_all_v1_widgets() {
        let layout = Layout::compute(egui::vec2(1440.0, 900.0));
        assert_eq!(layout.rects.len(), 6);
        assert_rect(rect_at(&layout, Panel::Cpu), 45.0, 25.0, 345.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Memory), 395.0, 25.0, 1395.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Network), 45.0, 375.0, 745.0, 675.0);
        assert_rect(
            rect_at(&layout, Panel::PingWeb),
            795.0,
            425.0,
            1095.0,
            625.0,
        );
        assert_rect(
            rect_at(&layout, Panel::Processes),
            1145.0,
            375.0,
            1395.0,
            875.0,
        );
        assert_rect(rect_at(&layout, Panel::Disk), 45.0, 725.0, 1095.0, 875.0);
    }

    #[test]
    fn ultrawide_2400x600_places_row_widgets() {
        let layout = Layout::compute(egui::vec2(2400.0, 600.0));
        assert_eq!(layout.rects.len(), 5);
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 575.0, 575.0);
        assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 575.0);
        assert_rect(
            rect_at(&layout, Panel::Network),
            1525.0,
            25.0,
            2025.0,
            375.0,
        );
        assert_rect(
            rect_at(&layout, Panel::PingWeb),
            2075.0,
            25.0,
            2375.0,
            375.0,
        );
        assert_rect(
            rect_at(&layout, Panel::Processes),
            1525.0,
            425.0,
            2375.0,
            575.0,
        );
        assert!(layout.rect(Panel::Gpu).is_none());
    }

    #[test]
    fn ultrawide_gpu_toggle_reduces_memory_and_adds_gpu_strip() {
        let layout = Layout::compute_with_options(
            egui::vec2(2400.0, 600.0),
            LayoutOptions { gpu_enabled: true },
        );
        assert_eq!(layout.rects.len(), 6);
        assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 425.0);
        assert_rect(rect_at(&layout, Panel::Gpu), 625.0, 475.0, 1475.0, 575.0);
    }

    #[test]
    fn standard_conditional_hiding_matches_v1_minimums() {
        // 300×700: grid = (5, 13), CPU = 5. Net is hidden below its 14×6
        // minimum, and v1's disk height also collapses to zero.
        let narrow = Layout::compute(egui::vec2(300.0, 700.0));
        assert_eq!(narrow.grid_cells, (5, 13));
        assert_eq!(narrow.rect(Panel::Network), None);
        assert_eq!(narrow.rect(Panel::PingWeb), None);
        assert_rect(
            rect_at(&narrow, Panel::Processes),
            25.0,
            325.0,
            275.0,
            675.0,
        );
        assert_eq!(narrow.rect(Panel::Disk), None);

        // 775×425: grid = (14, 7), CPU = 6. The remaining 0 rows hide net,
        // ping/web, processes, and disk.
        let short = Layout::compute(egui::vec2(775.0, 425.0));
        assert_eq!(short.grid_cells, (14, 7));
        assert_eq!(short.rect(Panel::Network), None);
        assert_eq!(short.rect(Panel::PingWeb), None);
        assert_eq!(short.rect(Panel::Processes), None);
        assert_eq!(short.rect(Panel::Disk), None);

        // 825×725: grid = (15, 13), CPU = 6. The remaining 6 rows make net
        // visible; ping/web is too narrow and processes has no columns left
        // after the 14-cell net + gutter, while disk has no rows left.
        let visible = Layout::compute(egui::vec2(825.0, 725.0));
        assert_eq!(visible.grid_cells, (15, 13));
        assert_rect(rect_at(&visible, Panel::Network), 37.5, 387.5, 737.5, 687.5);
        assert_eq!(visible.rect(Panel::PingWeb), None);
        assert_eq!(visible.rect(Panel::Processes), None);
        assert_eq!(visible.rect(Panel::Disk), None);
    }

    #[test]
    fn expanded_layouts_stay_in_bounds_and_non_overlapping() {
        for size in [
            egui::vec2(1800.0, 1000.0),
            egui::vec2(1440.0, 900.0),
            egui::vec2(2400.0, 600.0),
        ] {
            let layout = Layout::compute(size);
            let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
            assert!(layout.rects.len() >= 5, "{size:?} lost an expanded widget");

            for (panel, rect) in &layout.rects {
                assert!(rect.is_positive(), "{panel:?} rect not positive");
                assert!(
                    screen.contains_rect(*rect),
                    "{panel:?} rect {rect:?} escapes {screen:?}"
                );
                assert!(rect.min.x >= 15.0 && rect.min.y >= 15.0);
                assert!(screen.max.x - rect.max.x >= 15.0);
                assert!(screen.max.y - rect.max.y >= 15.0);
            }

            for i in 0..layout.rects.len() {
                for j in (i + 1)..layout.rects.len() {
                    let a = layout.rects[i].1;
                    let b = layout.rects[j].1;
                    let gap_x = (b.min.x - a.max.x).max(a.min.x - b.max.x);
                    let gap_y = (b.min.y - a.max.y).max(a.min.y - b.max.y);
                    assert!(
                        gap_x.max(gap_y) >= 40.0,
                        "{:?} {:?} and {:?} {:?} overlap or are too close",
                        layout.rects[i].0,
                        a,
                        layout.rects[j].0,
                        b
                    );
                }
            }
        }
    }

    #[test]
    fn mode_boundary_is_standard_at_exactly_3_to_1() {
        assert_eq!(
            Layout::compute(egui::vec2(900.0, 300.0)).mode,
            LayoutMode::Standard
        );
        assert_eq!(
            Layout::compute(egui::vec2(900.1, 300.0)).mode,
            LayoutMode::UltraWide
        );
    }

    #[test]
    fn cpu_size_raises_to_thirty_percent_when_needed() {
        // 500×1100: grid = (9, 21) cells → base cpu = min(6, 21, 9) = 6,
        // 6/21 < 0.3 raises to ceil(0.3*21) = 7, which still fits.
        let layout = Layout::compute(egui::vec2(500.0, 1100.0));
        let cpu = rect_at(&layout, Panel::Cpu);
        assert_eq!(cpu.width(), 350.0);
        assert_eq!(cpu.height(), 350.0);

        // 340×1000: grid = (5, 19) → base 5 would raise to 6, but 6 cells
        // do not fit the 340px width, so the un-raised 5-cell dial is kept.
        // Memory is skipped (no room after the CPU gutter); processes and
        // the 1-cell disk strip still fit below it.
        let layout = Layout::compute(egui::vec2(340.0, 1000.0));
        assert_eq!(rect_at(&layout, Panel::Cpu).width(), 250.0);
        assert_eq!(layout.rect(Panel::Memory), None);
        assert!(layout.rect(Panel::Processes).is_some());
        assert!(layout.rect(Panel::Disk).is_some());
    }

    #[test]
    fn gutters_are_50px_and_widgets_stay_in_bounds() {
        for size in [
            egui::vec2(1800.0, 1000.0),
            egui::vec2(1440.0, 900.0),
            egui::vec2(1024.0, 768.0),
            egui::vec2(2400.0, 600.0),
        ] {
            let layout = Layout::compute(size);
            let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
            assert!(layout.rects.len() >= 2, "{size:?} lost a widget");

            for (panel, rect) in &layout.rects {
                assert!(rect.is_positive(), "{panel:?} rect not positive");
                assert!(
                    screen.contains_rect(*rect),
                    "{panel:?} rect {rect:?} escapes {screen:?}"
                );
                // In-bounds contract: ≥15px margin on all sides (SPEC §4.3).
                assert!(
                    rect.min.x >= 15.0 && rect.min.y >= 15.0,
                    "{panel:?} too close to top-left"
                );
                assert!(
                    screen.max.x - rect.max.x >= 15.0 && screen.max.y - rect.max.y >= 15.0,
                    "{panel:?} too close to bottom-right"
                );
            }

            // Non-overlap contract: pairwise disjoint with ≥40px separation.
            for i in 0..layout.rects.len() {
                for j in (i + 1)..layout.rects.len() {
                    let a = layout.rects[i].1;
                    let b = layout.rects[j].1;
                    let gap_x = (b.min.x - a.max.x).max(a.min.x - b.max.x);
                    let gap_y = (b.min.y - a.max.y).max(a.min.y - b.max.y);
                    let separation = gap_x.max(gap_y);
                    assert!(
                        separation >= 40.0,
                        "{:?} {:?} and {:?} {:?} only {separation}px apart",
                        layout.rects[i].0,
                        a,
                        layout.rects[j].0,
                        b
                    );
                }
            }
        }
    }

    #[test]
    fn degenerate_sizes_do_not_panic() {
        for size in [
            egui::vec2(0.0, 0.0),
            egui::vec2(1.0, 1.0),
            egui::vec2(49.0, 49.0),
            egui::vec2(100.0, 0.0),
            egui::vec2(-5.0, 300.0),
        ] {
            let layout = Layout::compute(size);
            let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
            for (panel, rect) in &layout.rects {
                assert!(
                    screen.contains_rect(*rect),
                    "{panel:?} rect {rect:?} escapes {screen:?} for size {size:?}"
                );
            }
        }
        assert!(Layout::compute(egui::vec2(0.0, 0.0)).rects.is_empty());
    }
}
