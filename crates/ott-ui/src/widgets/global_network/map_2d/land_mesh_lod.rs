//! F3 (v0139): the nested power-of-2 refinement of the base land-dot
//! lattice — the zoomed lens's LOD tiers as ONE phase-aligned square grid
//! instead of three stacked out-of-phase ones.
//!
//! The NC3 original stacked the 2° base lattice, the 1° equirectangular
//! grid and the 0.5° equirectangular grid on top of each other: the base
//! rows ride the body's square-pitch derivation while the tiers ride
//! geographic cell centres, so the three lattices share no phase —
//! zooming stacked them into vertical striping / moiré. F3 replaces the
//! stack with a single nested lattice: every tier is a power-of-2
//! refinement of the base grid whose slots contain the base dots exactly,
//! so the union at every fade level is one coherent square lattice —
//! zero phase drift, zero moiré, by construction.
//!
//! The algebra — a slot `(k, r)` of a `d`-fold grid sits at map fraction
//! `(k / (d·cols0), r / (d·rows0))`, `cols0 = mask::COLS`, `rows0` the
//! frozen square-pitch row count ([`base_rows`]):
//!
//! - a base dot `(c, r)` sits at fraction `((c + 0.5) / cols0,
//!   (r + 0.5) / rows0)` — exactly the 2× grid's ODD slot `(2c + 1,
//!   2r + 1)`, and the 4× grid's `(4c + 2, 4r + 2)`: base dots land on
//!   exact integer slots of every finer grid;
//! - Tier 1 (1°, `d = 2`) draws every slot except the base-occupied
//!   odd/odd ones — the newly-inserted edge + corner midpoints;
//! - Tier 2 (0.5°, `d = 4`) draws every slot except the even/even ones —
//!   exactly the slots neither the base lattice (which paints the
//!   `(≡2, ≡2) mod 4` ones) nor Tier 1 (which paints every other
//!   even/even one) touches;
//! - the union at full alpha is the complete 4× grid — one lattice, no
//!   interference between layers.
//!
//! Each slot samples its tier's baked mask at the slot's `(lon, lat)`:
//! the column index IS the slot index exactly (the tier lattice's column
//! pitch equals the mask's step — the `mask_lod_tests` pins it), the row
//! index truncates the slot latitude into the mask's row band (always
//! inside the crop). The emission rides the same view transform + cull
//! as the base lattice and fades in over its band ([`DEG1_BAND`] /
//! [`HALFDEG_BAND`]) through the vertex ink ([`tier_ink`]) — the NC3
//! zero-popping contract unchanged. Below the band the tier is empty, so
//! the identity frame (and the embedded lens, which never zooms) emits
//! byte-identically.

use eframe::egui::{self, Color32, Rect};

use super::{
    land_mesh, mask, mask_1deg, mask_halfdeg, view, Map2DView, Projection, DOT_R, LAND_INK,
    LAT_BOT, LAT_TOP,
};

/// NC3: the 1° tier's fade-in band (zoom multiples) — the NC2 bake's
/// zero-popping window around the 2× boundary.
pub(super) const DEG1_BAND: (f32, f32) = (1.75, 2.25);
/// NC3: the 0.5° tier's fade-in band — around the 4× boundary.
pub(super) const HALFDEG_BAND: (f32, f32) = (3.5, 4.5);

/// NC3: a tier's alpha at `zoom` — 0 at/below the band start, 1 at/above
/// the band end, linear in between (the priors' crossfade: the layer ramps
/// over the band instead of popping on at a hard LOD boundary). A pure
/// function of the zoom, so the cache key's quantized view keeps mesh and
/// alpha honest.
pub(super) fn tier_alpha(zoom: f32, band: (f32, f32)) -> f32 {
    ((zoom - band.0) / (band.1 - band.0)).clamp(0.0, 1.0)
}

/// NC3: a tier's vertex ink — `LAND_INK`'s monochrome RGB at the ramped
/// alpha (the strict-palette fade rides the mesh's vertex colors; the
/// untextured WHITE_UV tessellation is untouched).
pub(super) fn tier_ink(alpha: f32) -> Color32 {
    let a = (LAND_INK.a() as f32 * alpha.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(LAND_INK.r(), LAND_INK.g(), LAND_INK.b(), a)
}

/// F3: the base lattice's row count — the frozen square-pitch derivation
/// ([`super::land_mesh::dense_dot_shapes`]'s `rows`, mirrored verbatim so
/// the tiers nest on the base lattice's exact rows): the 2° column pitch
/// resampled onto the body's height.
pub(super) fn base_rows(body: Rect) -> usize {
    let pitch = body.width() / mask::COLS as f32;
    ((body.height() / pitch).round().max(1.0)) as usize
}

/// F3: one finer LOD tier + its fade-in band — the 1°/0.5° bakes
/// ([`mask_1deg`] / [`mask_halfdeg`]) described uniformly for
/// [`nested_lod_shapes`].
struct LodTier {
    bits: &'static [u128],
    cols: usize,
    rows: usize,
    step: f32,
    band: (f32, f32),
    /// The lattice divisor against the base grid (2 = 1° tier, 4 = 0.5°
    /// tier) — also selects the nested skip rule ([`slot_rides`]).
    divisor: usize,
}

/// F3: the 1° mid-zoom tier (fades in across [`DEG1_BAND`]).
const DEG1_TIER: LodTier = LodTier {
    bits: &mask_1deg::LAND_BITS,
    cols: mask_1deg::COLS,
    rows: mask_1deg::ROWS,
    step: mask_1deg::STEP,
    band: DEG1_BAND,
    divisor: 2,
};
/// F3: the 0.5° deep-zoom tier (fades in across [`HALFDEG_BAND`]).
const HALFDEG_TIER: LodTier = LodTier {
    bits: &mask_halfdeg::LAND_BITS,
    cols: mask_halfdeg::COLS,
    rows: mask_halfdeg::ROWS,
    step: mask_halfdeg::STEP,
    band: HALFDEG_BAND,
    divisor: 4,
};

/// F3: the nested skip rule — a slot of the `divisor`-fold grid rides only
/// when no coarser tier already paints it. Tier 1 (÷2) skips the
/// base-occupied odd/odd slots (the base dots sit there exactly); Tier 2
/// (÷4) skips every even/even slot — Tier 1 paints those (the base dots
/// take the `(≡2, ≡2) mod 4` ones among them), so only the odd-involving
/// slots are newly inserted.
pub(super) fn slot_rides(divisor: usize, col: usize, row: usize) -> bool {
    if divisor == 2 {
        col.is_multiple_of(2) || row.is_multiple_of(2)
    } else {
        !col.is_multiple_of(2) || !row.is_multiple_of(2)
    }
}

/// F3: the nested LOD emission under `view` — the 1° and 0.5° tiers as one
/// power-of-2 refinement of the base lattice ([`super::land_mesh::dense_dot_shapes`]),
/// windowed to the culled view (only the visible tier slots tessellate —
/// the 4× grid never fully loads) and faded in per [`tier_alpha`]. Below
/// both bands (the identity frame, the embedded lens) this is empty and
/// the base emission rides byte-identically.
pub(super) fn nested_lod_shapes(body: Rect, view: Map2DView) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    if !body.is_positive() {
        return out;
    }
    out.extend(tier_shapes(body, &view, &DEG1_TIER));
    out.extend(tier_shapes(body, &view, &HALFDEG_TIER));
    out
}

/// F3: one nested tier's dots — the `divisor`-fold refinement grid's slots
/// that [`slot_rides`] lets through and the tier's mask samples as land,
/// projected through the same view + crop + cull as the base lattice. The
/// iteration window is the cull rect's map-extent bounds in slot indices
/// (a hair wider than the body — the cull margin keeps the edge dots), so
/// the windowed set is exactly the full-grid set under the same cull.
fn tier_shapes(body: Rect, view: &Map2DView, tier: &LodTier) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    let alpha = tier_alpha(view.zoom, tier.band);
    if alpha <= 0.0 {
        return out;
    }
    let ink = tier_ink(alpha);
    let cols = tier.divisor * mask::COLS;
    let rows = tier.divisor * base_rows(body);
    let proj = Projection::with_view(body, *view);
    let cull = land_mesh::cull(body);
    let lo = view::screen_to_map(cull.min, body, view);
    let hi = view::screen_to_map(cull.max, body, view);
    let col0 = ((lo.x * cols as f32).floor() as isize).clamp(0, cols as isize) as usize;
    let col1 = ((hi.x * cols as f32).ceil() as isize).clamp(0, cols as isize) as usize;
    let row0 = ((lo.y * rows as f32).floor() as isize).clamp(0, rows as isize) as usize;
    let row1 = ((hi.y * rows as f32).ceil() as isize).clamp(0, rows as isize) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in row0..row1 {
        // A slot rides the grid VERTEX at `row / rows` — the base dots sit
        // at the odd slots, so the tier's rows bisect the base's exactly.
        let lat = LAT_TOP - row as f32 * dlat;
        let mrow = ((90.0 - lat) / tier.step) as usize;
        for col in col0..col1 {
            if !slot_rides(tier.divisor, col, row) {
                continue;
            }
            if !mask::is_land_in(tier.bits, tier.cols, tier.rows, col, mrow) {
                continue;
            }
            let lon = -180.0 + col as f32 * tier.step;
            // `project` owns the latitude crop (polar cells → `None`).
            if let Some(p) = proj.project(lon, lat) {
                if cull.contains(p) {
                    out.push(egui::Shape::circle_filled(p, DOT_R, ink));
                }
            }
        }
    }
    out
}
