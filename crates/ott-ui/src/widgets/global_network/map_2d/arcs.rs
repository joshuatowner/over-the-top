//! QW5b: the 2D lens's pure arc geometry — the bezier bow seam and the
//! containment math that keeps every dot and arc pixel inside the lens body
//! (the compact mini widget's starved rect included). G1 retired the
//! same-country fan-out spiral: deduped destinations land directly on their
//! exact coordinates, one marker per city. Split out of [`super`] for the
//! line budget; [`super`] re-exports the seams verbatim.

use eframe::egui::{Pos2, Rect, Vec2};

/// Arc bow fraction of the home→target distance (clamped below).
pub const BOW_FRAC: f32 = 0.2;
/// Arc bow clamp (px).
pub const BOW_MIN: f32 = 10.0;
pub const BOW_MAX: f32 = 80.0;
/// Bezier tessellation segment count.
pub const BEZIER_STEPS: usize = 24;
/// Endpoint-marker containment pad: ring 3.0 + stroke 0.5 + hairline
/// margin — a contained centre never paints outside `body`.
pub const MARKER_PAD: f32 = 5.0;
/// Home-marker containment pad: the crosshair ticks reach 11px + stroke.
pub const HOME_PAD: f32 = 12.0;
/// Arc containment pad: stroke 1.0 half-width + margin.
pub const ARC_PAD: f32 = 2.0;

/// QW5b containment seam: clamp `at` into `body` shrunk by `pad` — every
/// dot the lens paints passes through here, so zero marker pixels can escape
/// `map_rect` at any body size (degenerate rects collapse to the centre).
pub fn contained(at: Pos2, body: Rect, pad: f32) -> Pos2 {
    let inner = body.shrink(pad);
    if inner.is_positive() {
        Pos2::new(
            at.x.clamp(inner.min.x, inner.max.x),
            at.y.clamp(inner.min.y, inner.max.y),
        )
    } else {
        body.center()
    }
}

/// Cubic-bezier control points for a home→target arc, bowing away from the
/// chord on the upper side (the r2 arcs' great-circle-like sweep; a target
/// straight down bows east). Pure seam for the painter + the tests.
pub fn bow_controls(p0: Pos2, p1: Pos2) -> (Pos2, Pos2) {
    let d = p1 - p0;
    let dist = d.length().max(1.0);
    let mut perp = Vec2::new(-d.y, d.x) / dist;
    let alt = -perp;
    if alt.y < perp.y || (alt.y == perp.y && alt.x > perp.x) {
        perp = alt;
    }
    let off = perp * (dist * BOW_FRAC).clamp(BOW_MIN, BOW_MAX);
    (p0 + d / 3.0 + off, p0 + d * (2.0 / 3.0) + off)
}

/// QW5b containment: the ideal bow's control points pulled back into `body`
/// shrunk by [`ARC_PAD`]. A bezier stays inside the convex hull of its four
/// control points, so fitting the controls fits the whole curve — the bow
/// shrinks (never flips, never disappears: the chord itself always fits)
/// when the lens is too tight for its sweep. Roomy lenses return the ideal
/// controls byte-identically.
pub fn bow_controls_fit(p0: Pos2, p1: Pos2, body: Rect) -> (Pos2, Pos2) {
    let (c0, c1) = bow_controls(p0, p1);
    let inner = body.shrink(ARC_PAD);
    let inner = if inner.is_positive() { inner } else { body };
    // Controls are `base + off` over the chord's thirds; solving the fit
    // interval for `off` per axis keeps the bow's direction and shrinks it.
    let third = (p1 - p0) / 3.0;
    let b0 = p0 + third;
    let b1 = p0 + third * 2.0;
    let off = c0 - b0;
    let lo_x = inner.min.x - c0.x.min(c1.x);
    let hi_x = inner.max.x - c0.x.max(c1.x);
    let lo_y = inner.min.y - c0.y.min(c1.y);
    let hi_y = inner.max.y - c0.y.max(c1.y);
    let fit = |o: f32, lo: f32, hi: f32| {
        if hi >= lo {
            o.clamp(lo, hi)
        } else {
            0.0
        }
    };
    let off = Vec2::new(fit(off.x, lo_x, hi_x), fit(off.y, lo_y, hi_y));
    (b0 + off, b1 + off)
}

/// Tessellate a cubic bezier into a polyline (the `PathShape::line` house
/// idiom; `BEZIER_STEPS` segments).
pub fn bezier_points(p0: Pos2, c0: Pos2, c1: Pos2, p1: Pos2) -> Vec<Pos2> {
    (0..=BEZIER_STEPS)
        .map(|i| {
            let t = i as f32 / BEZIER_STEPS as f32;
            let u = 1.0 - t;
            let v = p0.to_vec2() * (u * u * u)
                + c0.to_vec2() * (3.0 * u * u * t)
                + c1.to_vec2() * (3.0 * u * t * t)
                + p1.to_vec2() * (t * t * t);
            Pos2::new(v.x, v.y)
        })
        .collect()
}
