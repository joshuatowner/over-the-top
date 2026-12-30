//! P1 (CPU_HOTSPOT_PLAN): the static land-mask dot mesh cache. The 2° world
//! land mask (~6–8k `circle_filled` dots at production lens sizes) is static
//! geometry — only the body rect moves it — yet both 2D lenses re-emitted,
//! re-clipped and re-tessellated every dot every frame (the #1 circle symbol
//! in the UI-thread profile). This module tessellates the dots ONCE per
//! `(body rect, pixels_per_point)` into a single `Arc<egui::Mesh>` and rides
//! it as one `Shape::Mesh` add per frame — the O2 memory-grid precedent
//! (`widgets/memory/mod.rs`) applied to the lens dots.
//!
//! Render identity: the cached mesh is tessellated through egui's OWN
//! pipeline — `Context::tessellate` over the exact `circle_filled` shape
//! list the per-frame painters used to emit — with LD1's one deviation:
//! `prerasterized_discs` off for that single tessellation, so the circles
//! fall through to the feathered path fill and every vertex lands on
//! `epaint::WHITE_UV` over the default font-atlas `TextureId` (epaint's
//! documented untextured convention — the atlas's (0,0) texel is always
//! white). The cached mesh therefore carries zero font-atlas UV
//! coordinates and can NEVER squash into horizontal dashes when the live
//! app's font atlas grows/reallocs on later frames (new glyphs/modals).
//! `land_mesh_tests` pins this against a verbatim re-run of the frozen
//! legacy loop under the same flag, the WHITE_UV contract, and the cache
//! hit/invalidation contract on size change.
//!
//! Slots: the pop-out 2D lens and the embedded preview paint with
//! independent body rects (and can be on screen together), so each lens
//! carries its own `ctx.data` slot — a shared slot would thrash (every
//! frame invalidating the other's mesh). Rebuilds happen only on
//! resize/move/DPI change (NM2: + view change — the zoom/pan rides the
//! cache key); steady-state frames pay one shape add, and the zoomed
//! rebuild tessellates only the visible window ([`cull`]).
//!
//! Lattice (V1, embedded_minimap_options opt 1): the 2° mask only stays
//! readable while its screen pitch keeps clear of the dot diameter — at the
//! production embedded body (360px) the 180-column lattice lands at a 2.0px
//! pitch under 2.4px dots and the continents fuse into solid mush. Below a
//! 3.5px pitch [`lattice`] therefore switches the compact lens to the
//! adaptive coarse dot matrix: the same mask resampled onto a clean 4.5px
//! square lattice, a cell drawing a dot when ≥50% of the 2° mask cells it
//! covers are land — 2.1px crisp dark gaps keep the Mediterranean and the
//! coasts readable at 1:1. The large pop-out lens keeps the full 2° density.
//!
//! NC3 (v0137) — dynamic 3-tier dot density: as the pop-out lens zooms
//! 1× → 8× the 2° pitch widens (~34px at 8×) and the coastline freezes into
//! a 2° staircase; the two finer NC2 tiers ([`mask_1deg`] / [`mask_halfdeg`])
//! fade in underneath across the 1.75–2.25× / 3.5–4.5× bands ([`tier_alpha`]),
//! filling the widening gaps at the screen-constant [`DOT_R`]. The fade rides
//! the cached mesh's vertex colors — [`tier_ink`], `LAND_INK`'s monochrome RGB
//! at ramped alpha — so the untextured WHITE_UV tessellation contract holds
//! unchanged, the emission stays windowed (only the visible tier cells
//! tessellate; the 0.5° grid never fully loads), and no hard LOD switch
//! exists anywhere: zero popping at every zoom. The embedded lens never zooms
//! (identity view → both bands dark), so it emits byte-identically.

use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Vec2};

use super::{
    mask, mask_1deg, mask_halfdeg, view, Map2DView, Projection, DOT_R, LAND_INK, LAT_BOT, LAT_TOP,
};

/// NM2 cull margin: a dot whose centre sits a dot diameter clear of the body
/// can never paint a pixel — the zoomed rebuild tessellates only the visible
/// window (at identity every projection sits inside the body, so the cull is
/// inert and the frozen emission rides verbatim).
fn cull(body: Rect) -> Rect {
    body.expand(DOT_R + 1.0)
}

/// V1 (opt 1): the 2° mask's screen pitch (px) at or above which the dense
/// lattice stays — below it the dots overlap and the coarse matrix takes
/// over (the compact embedded lens sits at ~2.0px, the pop-out at ~4.3px).
pub(super) const COARSE_PITCH_MAX: f32 = 3.5;
/// The coarse matrix's target lattice pitch (px) — opt 1's 4.5px square
/// grid (80×26 cells on the 360×118 embedded body).
pub(super) const COARSE_PITCH: f32 = 4.5;
/// A coarse cell is land when at least this fraction of the 2° mask cells it
/// covers are land — opt 1's ≥50% area rule, the gap-preserving membership.
const COARSE_LAND_FRACTION: f32 = 0.5;

/// The resolved dot lattice for a body rect: the full 2° mask resampling
/// (the pop-out lens) or the adaptive coarse matrix (the compact lens, V1
/// opt 1). The mesh builder and the lattice tests ride this one seam; the
/// mode is a pure function of the body, so the `(body, ppp)` cache key
/// stays honest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Lattice {
    /// Full 2° mask resampling: [`mask::COLS`] columns, square-pitch rows.
    Dense,
    /// Coarse matrix: `cols × rows` cells at the derived screen pitch.
    Coarse {
        cols: usize,
        rows: usize,
        pitch_x: f32,
        pitch_y: f32,
    },
}

/// Resolve the lattice for `body` (the mode switch + the coarse geometry).
pub(super) fn lattice(body: Rect) -> Lattice {
    if !body.is_positive() || body.width() / mask::COLS as f32 >= COARSE_PITCH_MAX {
        return Lattice::Dense;
    }
    let cols = (body.width() / COARSE_PITCH).round().max(1.0) as usize;
    let rows = (body.height() / COARSE_PITCH).round().max(1.0) as usize;
    Lattice::Coarse {
        cols,
        rows,
        pitch_x: body.width() / cols as f32,
        pitch_y: body.height() / rows as f32,
    }
}

/// NC3: the 1° tier's fade-in band (zoom multiples) — the NC2 bake's
/// zero-popping window around the 2× boundary.
pub(super) const DEG1_BAND: (f32, f32) = (1.75, 2.25);
/// NC3: the 0.5° tier's fade-in band — around the 4× boundary.
pub(super) const HALFDEG_BAND: (f32, f32) = (3.5, 4.5);

/// NC3: a tier's alpha at `zoom` — 0 at/below the band start, 1 at/above the
/// band end, linear in between (the priors' crossfade: the layer ramps over
/// the band instead of popping on at a hard LOD boundary). A pure function of
/// the zoom, so the cache key's quantized view keeps mesh and alpha honest.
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

/// NC3: one finer LOD mask tier + its fade-in band — the 1°/0.5° bakes
/// ([`mask_1deg`] / [`mask_halfdeg`]) described uniformly for
/// [`sublayer_shapes`].
struct LodTier {
    bits: &'static [u128],
    cols: usize,
    rows: usize,
    step: f32,
    band: (f32, f32),
}

/// NC3: the 1° mid-zoom tier (fades in across [`DEG1_BAND`]).
const DEG1_TIER: LodTier = LodTier {
    bits: &mask_1deg::LAND_BITS,
    cols: mask_1deg::COLS,
    rows: mask_1deg::ROWS,
    step: mask_1deg::STEP,
    band: DEG1_BAND,
};
/// NC3: the 0.5° deep-zoom tier (fades in across [`HALFDEG_BAND`]).
const HALFDEG_TIER: LodTier = LodTier {
    bits: &mask_halfdeg::LAND_BITS,
    cols: mask_halfdeg::COLS,
    rows: mask_halfdeg::ROWS,
    step: mask_halfdeg::STEP,
    band: HALFDEG_BAND,
};

/// NC3: one LOD sublayer's dots under `view` — the windowed resampling of a
/// finer mask tier at its ramped [`tier_alpha`]. Only the mask cells the
/// culled view window covers are iterated (the 0.5° tier's 86k-cell grid never
/// fully tessellates), cell centres project through the same view + crop +
/// cull as the base lattice, and the vertex ink carries the ramped alpha.
/// Below the band the layer is empty — the identity frame (and the embedded
/// lens) emits byte-identically.
fn sublayer_shapes(body: Rect, view: Map2DView, tier: &LodTier) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    let alpha = tier_alpha(view.zoom, tier.band);
    if alpha <= 0.0 || !body.is_positive() {
        return out;
    }
    let ink = tier_ink(alpha);
    let proj = Projection::with_view(body, view);
    // The iteration window: the cull rect's map-extent bounds (a hair wider
    // than the body — the cull margin keeps the edge-sliver dots), so the
    // windowed set is exactly the full-grid set under the same cull.
    let cull = cull(body);
    let lo = view::screen_to_map(cull.min, body, &view);
    let hi = view::screen_to_map(cull.max, body, &view);
    let col0 = ((lo.x * tier.cols as f32).floor() as isize).clamp(0, tier.cols as isize) as usize;
    let col1 = ((hi.x * tier.cols as f32).ceil() as isize).clamp(0, tier.cols as isize) as usize;
    // The tier grid spans 90..−90° over `rows`; the lens crops to
    // [`LAT_TOP`]..[`LAT_BOT`], so a row's index rides the crop's fraction.
    let y0 = (90.0 - LAT_TOP) / tier.step;
    let yspan = (LAT_TOP - LAT_BOT) / tier.step;
    let row0 = ((y0 + lo.y * yspan).floor() as isize).clamp(0, tier.rows as isize) as usize;
    let row1 = ((y0 + hi.y * yspan).ceil() as isize).clamp(0, tier.rows as isize) as usize;
    for row in row0..row1 {
        let lat = 90.0 - (row as f32 + 0.5) * tier.step;
        for col in col0..col1 {
            if !mask::is_land_in(tier.bits, tier.cols, tier.rows, col, row) {
                continue;
            }
            let lon = -180.0 + (col as f32 + 0.5) * tier.step;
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

/// The pop-out 2D lens's cache slot (`world::paint_world`).
const MAP_2D_SLOT: &str = "gn_map_2d_land_dots";
/// The embedded preview's cache slot (`embedded::paint_dot_matrix`).
const EMBEDDED_SLOT: &str = "gn_embedded_land_dots";

/// NC1: the cache key's zoom-quantization step. Wheel zoom emits continuous
/// f32 (`view::wheel_factor`), so an exact-view key re-tessellates the full
/// 6–8k-dot lattice on every wheel frame at low zoom; snapping the key's zoom
/// to this grid lets consecutive wheel frames inside one step hit the cache
/// instead. The slot stores the quantized view and builds the mesh from it —
/// mesh and key stay consistent — so the decorative dot layer rides a view
/// quantized to `KEY_ZOOM_STEP`: the worst-case drift against the live view
/// is sub-half-step (≤ 0.025 · ½ · body span px), bounded and texture-local,
/// and gone on the next bucket change. The embedded lens never zooms (the
/// identity view is on the grid) and rides byte-identically.
pub(super) const KEY_ZOOM_STEP: f32 = 0.05;

/// NC1: the cache key's view — the zoom snapped to the [`KEY_ZOOM_STEP`]
/// grid (rounded to nearest), the center kept exact (a pan would only trade
/// alignment for churn at any sub-pixel grid). The identity view is on the
/// grid — `20 · 0.05` rounds back to `1.0` bit-exactly — so every frozen
/// identity pin rides verbatim.
pub(super) fn quantized_view(view: Map2DView) -> Map2DView {
    Map2DView {
        zoom: (view.zoom / KEY_ZOOM_STEP).round() * KEY_ZOOM_STEP,
        center: view.center,
    }
}

/// Submit the pop-out 2D lens's cached land-dot mesh into `painter` (one
/// shape add; a degenerate body carries no dots and adds nothing). NM2: the
/// view rides the cache key — a zoom/pan rebuilds, an idle frame hits.
pub fn paint_map_2d_dots(painter: &egui::Painter, body: Rect, view: Map2DView) {
    submit(painter, egui::Id::unique(MAP_2D_SLOT), body, view);
}

/// Submit the embedded preview's cached land-dot mesh into `painter` (the
/// compact lens's own slot — see the module docs; the embedded lens never
/// zooms, so it rides the identity view).
pub fn paint_embedded_dots(painter: &egui::Painter, body: Rect) {
    submit(
        painter,
        egui::Id::unique(EMBEDDED_SLOT),
        body,
        Map2DView::default(),
    );
}

/// The slot seam: the cached mesh for `(body, view)`, rebuilt only when
/// `(body, pixels_per_point, view)` changes. NC1: the view rides the key
/// quantized to [`KEY_ZOOM_STEP`] (`quantized_view`) — a wheel gesture
/// rebuilds at most once per bucket instead of every frame, and the mesh is
/// built from the very view its key carries. `pub(super)` — the cache tests
/// pin hit/invalidation through the same seam the painters use.
pub(super) fn land_dot_mesh(
    ctx: &egui::Context,
    id: egui::Id,
    body: Rect,
    view: Map2DView,
) -> Arc<egui::Mesh> {
    let view = quantized_view(view);
    let ppp = ctx.pixels_per_point();
    if let Some(slot) = ctx.data(|d| d.get_temp::<LandDotSlot>(id)) {
        if slot.matches(body, ppp, view) {
            return slot.mesh;
        }
    }
    let mesh = Arc::new(build_land_dot_mesh(ctx, body, view));
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            LandDotSlot {
                body,
                ppp,
                view,
                mesh: Arc::clone(&mesh),
            },
        )
    });
    mesh
}

fn submit(painter: &egui::Painter, id: egui::Id, body: Rect, view: Map2DView) {
    let dots = land_dot_mesh(painter.ctx(), id, body, view);
    if !dots.is_empty() {
        painter.add(egui::Shape::Mesh(dots));
    }
}

/// One cached slot: the `(body, ppp, view)` key + the tessellated mesh.
#[derive(Clone)]
struct LandDotSlot {
    body: Rect,
    ppp: f32,
    view: Map2DView,
    mesh: Arc<egui::Mesh>,
}

impl LandDotSlot {
    fn matches(&self, body: Rect, ppp: f32, view: Map2DView) -> bool {
        self.body == body && self.ppp == ppp && self.view == view
    }
}

/// The dot emission for `body` under `view`: the dense 2° resampling or the
/// adaptive coarse matrix per [`lattice`] (V1 opt 1), plus the NC3 LOD
/// sublayers faded in by zoom — the single builder seam both the cached mesh
/// and the lattice tests ride. NM2: every dot centre rides the view transform,
/// and the [`cull`] margin drops the off-window dots the zoomed rebuild would
/// otherwise tessellate in vain.
pub(super) fn dot_shapes(body: Rect, view: Map2DView) -> Vec<egui::Shape> {
    let mut out = match lattice(body) {
        Lattice::Dense => dense_dot_shapes(body, view),
        Lattice::Coarse { cols, rows, .. } => coarse_dot_shapes(body, cols, rows, view),
    };
    out.extend(sublayer_shapes(body, view, &DEG1_TIER));
    out.extend(sublayer_shapes(body, view, &HALFDEG_TIER));
    out
}

/// The dense 2° emission under `view` — the frozen resampling (the row count
/// derived from the column pitch, the mask rows onto the finer latitude
/// band) with the view transform + cull on top. At the identity view the
/// cull is inert and the emission is the frozen loop verbatim — `land_mesh_tests`
/// re-runs it as the independent regression pin.
fn dense_dot_shapes(body: Rect, view: Map2DView) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    if !body.is_positive() {
        return out;
    }
    let proj = Projection::with_view(body, view);
    let pitch = body.width() / mask::COLS as f32;
    let rows = ((body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / mask::STEP) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if let Some(p) = proj.project(-180.0 + (col as f32 + 0.5) * mask::STEP, lat) {
                if mask::is_land(col, mrow) && cull(body).contains(p) {
                    out.push(egui::Shape::circle_filled(p, DOT_R, LAND_INK));
                }
            }
        }
    }
    out
}

/// The adaptive coarse dot matrix (V1 opt 1): one dot per coarse cell whose
/// 2° mask coverage clears [`COARSE_LAND_FRACTION`], centred on the cell —
/// the square-pitch resampling the opt-1 study ran over its 0.25° fine
/// raster, here over the production 2° mask (the same data the dense
/// lattice resamples). The derived cell pitch keeps the dots ≥4px apart, so
/// the 2.4px dots ride ≥2px crisp dark gaps and the coasts stay readable.
fn coarse_dot_shapes(body: Rect, cols: usize, rows: usize, view: Map2DView) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    let dlon = 360.0 / cols as f32;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat_hi = LAT_TOP - row as f32 * dlat;
        let lat_lo = lat_hi - dlat;
        let j0 = (((90.0 - lat_hi) / mask::STEP) as usize).min(mask::ROWS);
        let j1 = (((90.0 - lat_lo) / mask::STEP).ceil() as usize).min(mask::ROWS);
        for col in 0..cols {
            let lon_lo = -180.0 + col as f32 * dlon;
            let i0 = (((lon_lo + 180.0) / mask::STEP) as usize).min(mask::COLS);
            let i1 = (((lon_lo + dlon + 180.0) / mask::STEP).ceil() as usize).min(mask::COLS);
            if i0 >= i1 || j0 >= j1 {
                continue;
            }
            let mut land = 0usize;
            for mrow in j0..j1 {
                for mcol in i0..i1 {
                    land += mask::is_land(mcol, mrow) as usize;
                }
            }
            let covered = (i1 - i0) * (j1 - j0);
            if (land as f32) / covered as f32 >= COARSE_LAND_FRACTION {
                // NM2: the cell centre rides the view transform (the
                // fraction form — the pitch form is the identity collapse).
                let center = view::map_to_screen(
                    Vec2::new(
                        (col as f32 + 0.5) / cols as f32,
                        (row as f32 + 0.5) / rows as f32,
                    ),
                    body,
                    &view,
                );
                if cull(body).contains(center) {
                    out.push(egui::Shape::circle_filled(center, DOT_R, LAND_INK));
                }
            }
        }
    }
    out
}

/// Tessellate the dot shapes once through egui's own pipeline — the same
/// `Context::tessellate` the frame runs — and merge the result into one
/// mesh. LD1: `prerasterized_discs` is flipped off for this single
/// tessellation (restored right after), so the `circle_filled` dots fall
/// through to the feathered path fill instead of sampling the font atlas's
/// prerasterized disc texels: every vertex lands on `epaint::WHITE_UV`
/// over the default font-atlas `TextureId`. The cached mesh then carries
/// zero font-atlas UV coordinates, so a later atlas growth/realloc can
/// never squash the dots into dashes or shift them onto glyph fragments.
/// Every dot shares one clip rect and one texture, so egui emits a single
/// mesh primitive in practice; the append loop stays honest for any split.
fn build_land_dot_mesh(ctx: &egui::Context, body: Rect, view: Map2DView) -> egui::Mesh {
    let shapes: Vec<egui::epaint::ClippedShape> = dot_shapes(body, view)
        .into_iter()
        .map(|shape| egui::epaint::ClippedShape {
            clip_rect: body,
            shape,
            transform_after_tessellation: egui::epaint::emath::TSTransform::IDENTITY,
        })
        .collect();
    let ppp = ctx.pixels_per_point();
    let prev_discs = ctx.tessellation_options(|o| o.prerasterized_discs);
    ctx.tessellation_options_mut(|o| o.prerasterized_discs = false);
    let prims = ctx.tessellate(shapes, ppp);
    ctx.tessellation_options_mut(|o| o.prerasterized_discs = prev_discs);
    let mut mesh = egui::Mesh::default();
    for prim in prims {
        if let egui::epaint::Primitive::Mesh(part) = prim.primitive {
            mesh.append_ref(&part);
        }
    }
    mesh
}
