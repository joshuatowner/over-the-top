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
//! * **Standard** (`width <= height * 3`): grids ≥24×17 cells run the R5 C4
//!   topology (`c4.rs`: CPU + PING/WEB left column, Memory over NETWORK dotflow
//!   center, full-height Processes ledger right, DISK cartridge bank bottom
//!   band); smaller grids keep the v1 band layout — CPU top-left, Memory fills
//!   the rest of the top row, then Net dotflow (hidden below 14×6 cells),
//!   Ping/Web badges (hidden below 6 cells), Processes list, and Disk.
//! * **Ultra-wide** (`width > height * 3`): single row — full-height CPU,
//!   Memory, optional GPU strip, fixed 10-cell Net lane, 6-cell Ping column,
//!   and a bottom Processes strip.
//!
//! All rects are in points (egui units) relative to the viewport top-left and
//! are guaranteed non-overlapping and in-bounds (≥15px margin) for any input
//! size.
//!
//! **W3 (loop `port-var-c-and-netbar`):** the app dispatches [`active_panels`]
//! — the var_c recipe — as the active layout; the v1 tables remain as pure
//! reference math behind [`Layout::compute`] with their own unit tests.
//!
//! P0.0 line-budget split: the legibility floors live in `min_size`
//! (re-exported here), the v1 band/row reference tables in `v1`, and the
//! C4 topology in `c4`.

use min_size::meets_panel_min_size;
pub use min_size::panel_min_size;
use v1::{cpu_cell_count, standard_panels, ultrawide_panels, Lattice};

/// Lattice spacing in points (v1 `points.ts`: the 50px grid).
pub const LATTICE: f32 = 50.0;
/// Minimum padding around the lattice in points (v1 `points.ts`).
pub const LATTICE_PADDING: f32 = 25.0;

/// Logical panels the layout engine places (the full v1 widget set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// CPU dial widget (top-left of the lattice).
    Cpu,
    /// Memory block-matrix widget (rest of the top row).
    Memory,
    /// Network throughput dotflow lanes (widget lands in T25).
    Network,
    /// Ping / web-request status badges (widget lands in T28).
    PingWeb,
    /// Processes list (widget lands in T25).
    Processes,
    /// Disk usage blobs (widget lands in T31).
    Disk,
    /// GPU/VRAM strip, ultra-wide row only (widget lands in T34).
    Gpu,
    /// BA5: the compact battery horizon card (E06 §4) — placed only while a
    /// battery snapshot exists; a desktop reserves exactly 0px for it.
    Battery,
    /// GN6: the compact embedded Global Network lens — the glanceable
    /// endpoint-count preview with the pop-out trigger; placed only where
    /// the slot clears its legibility floor (cramped screens hide it
    /// cleanly, the min-size gate being the only hide mechanism).
    GlobalNet,
}

/// P0.2/T9/W1b: the title-bar reservation height in points — the 44px
/// chrome band the unified title bar (Round 4 Option C: `user@hostname`
/// title + local clock + borderless alert group + gear/tuck rail) occupies.
/// The rail itself is `widgets::header`'s concern; this is the layout slot
/// it reserves.
pub const TOP_BAR_HEIGHT: f32 = 44.0;

/// P0.2/T9: the `TopBarReservation` — the vertical band the unified title
/// bar occupies: exactly `0.0` when the chrome gate is OFF (zero-gap
/// identity — the bar-free layout is bit-for-bit unchanged) and
/// [`TOP_BAR_HEIGHT`] when ON. The var_c recipe reflows into
/// `viewport height − reservation` and every emitted rect lands below the
/// band, so the chrome never overlaps the panels.
pub fn top_bar_reservation(enabled: bool) -> f32 {
    if enabled {
        TOP_BAR_HEIGHT
    } else {
        0.0
    }
}

/// Optional layout inputs beyond the viewport size.
#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutOptions {
    /// GPU-strip visibility gate — driven by the runtime provider probe
    /// (v1 `gpuPresent()`), not a config toggle: present shows the strip,
    /// absent collapses it cleanly so neighbours reclaim the cells.
    pub gpu_enabled: bool,
    /// BA5: battery-band visibility gate — driven by the E06 §4 provider
    /// probe (`battery_available()`), not a config toggle: a laptop shows
    /// the battery band, a desktop reserves exactly 0px (the layout is then
    /// byte-identical to the battery-off recipe).
    pub battery_enabled: bool,
    /// P0.2/T9: the unified title-bar chrome gate — when true,
    /// [`top_bar_reservation`] px are reserved at the top of the viewport and
    /// the var_c recipe reflows every panel below the band (zero overlap).
    /// Off ⇒ exactly 0px reservation. Only the active recipe consumes this;
    /// the v1 reference calculator ([`Layout::compute_with_options`]) stays
    /// bar-agnostic.
    pub top_bar_enabled: bool,
    /// GN6: the embedded Global Network lens gate — the socket table is a
    /// fundamental OS surface (per-field degrade when it is empty, E15 §3.4),
    /// so the app keeps this true and the [`panel_min_size`] floor plus the
    /// slot fit checks are the only hide mechanisms: cramped screens drop the
    /// lane honestly. Off ⇒ exactly the pre-GN6 recipe (0px reserved gap).
    pub global_net_enabled: bool,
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

        let lat = Lattice {
            width: w,
            height: h,
            margin_x: lattice_margin(w),
            margin_y: lattice_margin(h),
        };

        let mut rects = Vec::new();
        if mode == LayoutMode::Standard && c4::applies(grid) {
            // R5: C4 3-column + bottom-band topology (CPU dial included).
            rects = c4::panels(&lat, grid);
        } else {
            let cpu_cells = cpu_cell_count(mode, grid, w, &lat);
            let cpu_rect = lat.rect((0, 0), (cpu_cells, cpu_cells));
            if cpu_cells >= 1 && lat.fits(cpu_rect) {
                rects.push((Panel::Cpu, cpu_rect));

                match mode {
                    LayoutMode::Standard => rects.extend(standard_panels(&lat, grid, cpu_cells)),
                    LayoutMode::UltraWide => {
                        rects.extend(ultrawide_panels(&lat, grid, cpu_cells, options.gpu_enabled))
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

/// W3: the **active** production layout dispatch — the var_c recipe (loop
/// `port-var-c-and-netbar` W2, the accepted `variation_c` composition) for
/// every real run, replacing the v1 `Layout::compute` topology. The legacy
/// calculators (`c4` + the v1 band/row tables) stay as pure reference math
/// with their own unit tests.
///
/// M1: every emitted rect passes the structural [`panel_min_size`] gate
/// below — panels the recipe starves below their legibility floor are
/// dropped here instead of being painted crushed.
///
/// P0.2: `options.top_bar_enabled` reserves [`top_bar_reservation`] px at the
/// top of the viewport inside the var_c recipe — every rect lands below the
/// band when ON, and the output is exactly the bar-free layout when OFF.
pub fn active_panels(size: egui::Vec2, options: LayoutOptions) -> Vec<(Panel, egui::Rect)> {
    let gated: Vec<(Panel, egui::Rect)> = var_c::var_c_panels(size, options)
        .into_iter()
        .filter(|(panel, rect)| meets_panel_min_size(*panel, *rect))
        .collect();
    debug_assert!(
        gated
            .iter()
            .all(|(panel, rect)| meets_panel_min_size(*panel, *rect)),
        "M1: active_panels emitted a rect below panel_min_size"
    );
    gated
}

mod c4;
/// P0.0: the M1 legibility floors (`panel_min_size` re-exported above).
mod min_size;
/// P0.0: the v1 band/row reference tables behind [`Layout::compute`].
mod v1;
/// W2: the var_c "GPU-Included Complete HUD" recipe (ported from the
/// accepted `layout_preview.rs` `variation_c`), wired as the active layout
/// by loop task W3.
pub mod var_c;

/// FI1: the full multi-resolution integration sweep — the complete gate
/// cross-product (resolutions × GPU × battery × bar × lens).
#[cfg(test)]
mod fi1_sweep_tests;
/// M1: the 15-resolution × GPU-state invariant sweep over the gated
/// [`active_panels`] choke-point.
#[cfg(test)]
mod min_size_sweep_tests;
#[cfg(test)]
mod tests;
