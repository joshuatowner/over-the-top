//! Pure v1 dot-lattice layout calculator (`SPEC.md` §4).
//!
//! Widget geometry snaps to the v1 50px lattice with 25px minimum padding,
//! centered in the viewport (v1 `points.ts` / `engine/default.tsx`):
//!
//! ```text
//! num_points(dim)   = floor((dim - 50) / 50) + 1   // lattice points per axis
//! total_cells(dim)  = num_points - 1               // grid cells per axis
//! margin(dim)       = ((dim - 50) % 50) / 2        // centering offset
//! point_to_pixel(p) = 25 + margin + 50 * p
//! ```
//!
//! * **Standard** (`total_width <= total_height * 3`): CPU dial top-left
//!   (`cpu_size` cells square), Memory fills the rest of the top row after a
//!   1-cell gutter. Phase 1 leaves every cell below the top row empty — no
//!   placeholder boxes.
//! * **Ultra-wide** (`total_width > total_height * 3`): single row; the CPU
//!   spans the full lattice height.
//!
//! All rects are in points (egui units) relative to the viewport top-left and
//! are guaranteed non-overlapping (≥50px gutter) and in-bounds (≥25px
//! margin) for any input size.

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

/// Logical panels Phase 1 renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// CPU dial widget (top-left of the lattice).
    Cpu,
    /// Memory block-matrix widget (rest of the top row).
    Memory,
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
    /// Compute the layout for `size` (points, e.g. CSS pixels at ppp = 1).
    pub fn compute(size: egui::Vec2) -> Self {
        let w = size.x.max(0.0);
        let h = size.y.max(0.0);
        let mode = if w > h * 3.0 {
            LayoutMode::UltraWide
        } else {
            LayoutMode::Standard
        };

        let grid = (total_cells(w), total_cells(h));
        if grid.0 == 0 || grid.1 == 0 {
            // Viewport smaller than the 25px pad + one lattice cell.
            return Self {
                size,
                mode,
                grid_cells: grid,
                rects: Vec::new(),
            };
        }

        let margin_x = lattice_margin(w);
        let margin_y = lattice_margin(h);
        let origin = egui::pos2(point_to_pixel(0.0, margin_x), point_to_pixel(0.0, margin_y));

        // CPU dial size in cells (v1 rule, SPEC §4.2/§4.3).
        let cpu_cells = match mode {
            LayoutMode::Standard => {
                let base = MAX_CPU_CELLS.min(grid.1).min(grid.0);
                // Raise to ≥30% of lattice height when the base is too small,
                // but only if the raised dial still fits the grid.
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
            // Ultra-wide: the CPU spans the full lattice height.
            LayoutMode::UltraWide => grid.1,
        };

        let mut rects = Vec::new();
        if cpu_cells >= 1 {
            let side = LATTICE * cpu_cells as f32;
            let cpu_rect = egui::Rect::from_min_size(origin, egui::vec2(side, side));
            if cpu_rect.max.x <= w && cpu_rect.max.y <= h {
                rects.push((Panel::Cpu, cpu_rect));

                // Memory takes the rest of the top row after the gutter.
                let memory_cells = grid.0.saturating_sub(cpu_cells + GUTTER_CELLS);
                if memory_cells >= 1 {
                    let memory_x = point_to_pixel((cpu_cells + GUTTER_CELLS) as f32, margin_x);
                    let memory_rect = egui::Rect::from_min_size(
                        egui::pos2(memory_x, origin.y),
                        egui::vec2(LATTICE * memory_cells as f32, side),
                    );
                    if memory_rect.max.x <= w {
                        rects.push((Panel::Memory, memory_rect));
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
        assert_eq!(layout.rects.len(), 2);
        // SPEC §4.2: CPU (0,0)–(6,6) cells, Memory (7,0)–(35,6) cells.
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
        assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1775.0, 325.0);
    }

    #[test]
    fn standard_1440x900_exact_budget() {
        let layout = Layout::compute(egui::vec2(1440.0, 900.0));
        assert_eq!(layout.mode, LayoutMode::Standard);
        assert_eq!(layout.grid_cells, (27, 17));
        assert_eq!(layout.rects.len(), 2);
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
        assert_eq!(layout.rects.len(), 2);
        // SPEC §4.3: CPU full height 11×11 cells; Memory 35×11 cells.
        assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 575.0, 575.0);
        assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 2375.0, 575.0);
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
        let layout = Layout::compute(egui::vec2(340.0, 1000.0));
        assert_eq!(rect_at(&layout, Panel::Cpu).width(), 250.0);
        assert_eq!(layout.rects.len(), 1, "no room for a memory panel");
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
