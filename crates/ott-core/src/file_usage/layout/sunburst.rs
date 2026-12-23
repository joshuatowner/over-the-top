//! FU3 sunburst ring solver — concentric, area-honest ring allocation
//! (FU1 audit §5.2, verified against the d3-hierarchy sources).
//!
//! Angle convention: radians, `0` at 12 o'clock, **clockwise positive**;
//! arcs are emitted in input order (the UI sorts the arena before
//! calling, so ring 1 reads size-desc from 12 o'clock like R05).
//!
//! - `θ ∝ v`: d3 `partition.js`/`dice.js` telescope child spans to
//!   `θ_node = 2π·v_node/V_root`, so a ring's arcs tile exactly one
//!   full turn (`Σθ = 2π`) and every depth shares the parent's span.
//! - **Sqrt-depth radii** `r_d = √(hole² + (R² − hole²)·d/D)`: constant
//!   `Δ(r²)` per band makes annular-sector area `θ/2·Δ(r²)` exactly
//!   proportional to bytes at every depth (d3's equal-width bands are
//!   *not* area-honest across depths).
//! - **Minimum cutoff**: slices under `min_arc` are floored at it and
//!   the kept slices renormalized proportionally into the remainder
//!   (a uniform proportional steal — monotone size→angle order and
//!   `Σθ = 2π` both survive). When the floor is infeasible for the
//!   circle (too many sub-floor slices), the solver degrades honestly
//!   to raw `θ ∝ v` instead of fabricating angle.

use std::f64::consts::TAU;

/// One allocated arc of a sunburst ring: `[start, end)` radians,
/// clockwise from 12 o'clock. `start == end` marks a zero-value slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunburstArc {
    /// Start angle (radians, clockwise from 12 o'clock).
    pub start: f64,
    /// End angle (radians); `end >= start`.
    pub end: f64,
}

impl SunburstArc {
    /// Angular width of the arc (`>= 0`).
    pub fn span(self) -> f64 {
        (self.end - self.start).max(0.0)
    }
}

/// One concentric ring of a sunburst: the radial band plus its arc
/// allocation (arcs index-aligned with the ring's value slice).
#[derive(Debug, Clone, PartialEq)]
pub struct SunburstRing {
    /// Inner radius of the band (ring `d`'s sqrt-depth boundary).
    pub inner: f64,
    /// Outer radius of the band.
    pub outer: f64,
    /// Arcs tiling the band's full turn.
    pub arcs: Vec<SunburstArc>,
}

/// Allocate one ring of arcs from sibling values: `θ ∝ v` with the
/// minimum-cutoff floor, `Σθ == 2π` whenever any value is positive.
/// Non-positive / non-finite values get zero-width arcs; an all-zero or
/// empty ring degrades to zero-width arcs (or an empty vec).
pub fn sunburst_spans(values: &[f64], min_arc: f64) -> Vec<SunburstArc> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    let clean: Vec<f64> = values
        .iter()
        .copied()
        .map(|v| if v.is_finite() && v > 0.0 { v } else { 0.0 })
        .collect();
    let total: f64 = clean.iter().sum();
    if total <= 0.0 {
        return vec![
            SunburstArc {
                start: 0.0,
                end: 0.0,
            };
            n
        ];
    }
    let raw: Vec<f64> = clean.iter().map(|v| TAU * v / total).collect();
    let mut angles = raw.clone();
    if min_arc > 0.0 {
        // Floor set: positive slices below `min_arc`.
        let floored: Vec<bool> = raw.iter().map(|&r| r > 0.0 && r < min_arc).collect();
        let n_floor = floored.iter().filter(|f| **f).count() as f64;
        let rest = TAU - n_floor * min_arc;
        let kept: f64 = raw
            .iter()
            .zip(&floored)
            .filter(|(_, f)| !**f)
            .map(|(r, _)| *r)
            .sum();
        let smallest_kept = raw
            .iter()
            .zip(&floored)
            .filter(|(r, f)| !*f && **r > 0.0)
            .map(|(r, _)| *r)
            .fold(f64::INFINITY, f64::min);
        // Feasible iff the remainder can lift every kept slice back above
        // the floor; otherwise keep raw θ ∝ v (honest degradation).
        let feasible =
            n_floor > 0.0 && rest > 0.0 && kept > 0.0 && rest / kept * smallest_kept >= min_arc;
        if feasible {
            let steal = rest / kept;
            for ((a, r), f) in angles.iter_mut().zip(&raw).zip(&floored) {
                *a = if *f { min_arc } else { *r * steal };
            }
        }
    }
    let mut start = 0.0;
    let mut out = Vec::with_capacity(n);
    for a in &angles {
        let end = start + *a;
        out.push(SunburstArc { start, end });
        start = end;
    }
    out
}

/// Sqrt-depth ring boundaries `r_0..=r_depth` for `depth` rings spanning
/// `[hole, outer]`: `r_d = √(hole² + (outer² − hole²)·d/depth)`, so each
/// band has constant `Δ(r²)` (area-honest, see module docs). `hole` is
/// clamped into `[0, outer]`; `depth == 0` yields the single `hole`
/// boundary.
pub fn sunburst_ring_radii(outer: f64, hole: f64, depth: usize) -> Vec<f64> {
    let outer = outer.max(0.0);
    let hole = hole.clamp(0.0, outer);
    let div = depth.max(1) as f64;
    (0..=depth)
        .map(|d| {
            let f = d as f64 / div;
            (hole * hole + (outer * outer - hole * hole) * f).sqrt()
        })
        .collect()
}

/// Allocate every ring of a sunburst from per-depth sibling value
/// slices (ring `d` = `per_depth[d]`, e.g. ring 0 = the drilled root's
/// children). Radii come from [`sunburst_ring_radii`]; each ring's arcs
/// from [`sunburst_spans`].
pub fn sunburst_rings(
    per_depth: &[&[f64]],
    outer: f64,
    hole: f64,
    min_arc: f64,
) -> Vec<SunburstRing> {
    let radii = sunburst_ring_radii(outer, hole, per_depth.len());
    per_depth
        .iter()
        .enumerate()
        .map(|(d, vals)| SunburstRing {
            inner: radii[d],
            outer: radii[d + 1],
            arcs: sunburst_spans(vals, min_arc),
        })
        .collect()
}
