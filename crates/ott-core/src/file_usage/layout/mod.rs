//! FU3: UI-free layout solvers for the file-usage calculator (E12 §5.6,
//! FU1 audit §5).
//!
//! Two clean-room solvers, both pure `&[f64] → geometry` functions with
//! **index-aligned outputs** (output `i` describes input `i`, so the UI
//! can zip results straight onto its `u32` arena): no egui, no `String`,
//! deterministic given the same input order.
//!
//! - [`squarified_treemap`]: Bruls/Huizing/van Wijk squarified treemap
//!   (VIS 2000, <https://www.win.tue.nl/~vanwijk/stm.pdf>), greedy
//!   worst-aspect row building plus the R05 sheet's `2 px gaps` variant
//!   (FU1 §5.1). Non-positive values degrade to zero-area rects.
//! - [`sunburst_spans`] / [`sunburst_ring_radii`] / [`sunburst_rings`]:
//!   concentric-ring sunburst allocation. Angular span ∝ value — the
//!   d3-hierarchy `partition.js`/`dice.js` scheme telescopes to
//!   `θ = 2π·v/V` at every depth — combined with **sqrt-depth ring
//!   spacing** `r_d = √(hole² + (R² − hole²)·d/D)` so every band has
//!   constant `Δ(r²)` and annular-sector area `θ/2·Δ(r²)` is exactly
//!   proportional to bytes at every depth (the area-honest variant,
//!   FU1 §5.2; d3's equal-width bands under-represent inner rings by
//!   the 1:3:5 odd-number factor). The minimum cutoff floors sub-`θ_min`
//!   slices at `θ_min` and renormalizes the kept slices proportionally
//!   into the remainder; when the floor is infeasible for the circle the
//!   solver degrades honestly to raw `θ ∝ v`.
//!
//! Invariants pinned by `tests.rs` / `sunburst_tests.rs`: non-overlap,
//! bounds containment, total-size conservation (`Σ` rect areas == rect
//! area at gap 0; `Σθ == 2π`), and monotone size→angle order.

mod sunburst;
mod treemap;

pub use sunburst::{
    sunburst_ring_radii, sunburst_rings, sunburst_spans, SunburstArc, SunburstRing,
};
pub use treemap::{nested_treemap, squarified_treemap, NestedGroup, NestedOpts, NestedTile};

/// Containment tolerance for floating-point layout dust (FU3 tests and
/// [`Rect::contains`]).
pub const EPS: f64 = 1e-9;

/// Axis-aligned layout rect in solver space (f64, y-down like every
/// raster target). Deliberately local: `ott-core` is UI-free, so egui's
/// `Rect` never crosses this boundary — the UI converts at the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width (may be `0.0` for degenerate rects; never negative).
    pub w: f64,
    /// Height (may be `0.0` for degenerate rects; never negative).
    pub h: f64,
}

impl Rect {
    /// Rect area, clamping negative extents to zero.
    pub fn area(self) -> f64 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    /// Shrink every side by `d`, saturating extents at zero. Used by the
    /// treemap gap variant (`d = gap / 2` puts exactly `gap` between
    /// neighbours and `gap / 2` against the outer border).
    pub fn inset(self, d: f64) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }

    /// Whether `other` lies inside this rect, within [`EPS`] tolerance.
    pub fn contains(self, other: Rect) -> bool {
        other.x >= self.x - EPS
            && other.y >= self.y - EPS
            && other.x + other.w <= self.x + self.w + EPS
            && other.y + other.h <= self.y + self.h + EPS
    }
}

#[cfg(test)]
mod sunburst_tests;
#[cfg(test)]
mod tests;
