//! P1 (CPU_HOTSPOT_PLAN): the static land-mask dot mesh cache. The 2° world
//! land mask (~6–8k dots at production lens sizes) is static geometry —
//! only the body rect and the view move it — yet both 2D lenses re-emitted,
//! re-clipped and re-tessellated every dot every frame (the #1 circle
//! symbol in the UI-thread profile). This module builds the dots ONCE per
//! `(body rect, pixels_per_point, exact view)` into a single `Arc<egui::Mesh>`
//! and rides it as one `Shape::Mesh` add per frame — the O2 memory-grid
//! precedent (`widgets/memory/mod.rs`) applied to the lens dots.
//!
//! Render identity (H2, v0.13.10): the cached mesh is emitted DIRECTLY —
//! one 8-sided regular octagon per visible culled dot (center vertex +
//! 8 ring vertices at the exact [`DOT_R`] radius, 8 triangles, the dot's
//! exact vertex color) on `WHITE_UV` vertices (epaint's untextured
//! convention — the font atlas's (0,0) texel is always white). Zero
//! `ctx.tessellate` overhead (a wheel frame's rebuild pays emission only)
//! and zero font-atlas UV dependency — a later atlas growth/realloc (new
//! glyphs/modals) can NEVER squash the dots into horizontal dashes.
//! `land_mesh_tests` pins the octagon contract, the WHITE_UV contract and
//! the cache hit/invalidation contract.
//!
//! Slots: the pop-out 2D lens and the embedded preview paint with
//! independent body rects (and can be on screen together), so each lens
//! carries its own `ctx.data` slot — a shared slot would thrash (every
//! frame invalidating the other's mesh). Rebuilds happen only on
//! resize/move/DPI change or a view change (H2: the wheel zoom rides the
//! cache key at the EXACT view — the old 0.05-step quantization buckets
//! stepped the dots against the continuously-zoomed arcs/markers, the
//! jitter; steady-state frames pay one shape add, and the rebuild emits
//! only the visible window ([`cull`])).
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
//! NC3 (v0137) — dynamic 3-tier dot density, F3 (v0139) re-latticed: as
//! the pop-out lens zooms 1× → 8× the 2° pitch widens (~34px at 8×) and the
//! coastline freezes into a 2° staircase; the two finer tiers fade in
//! underneath across the 1.75–2.25× / 3.5–4.5× bands, filling the widening
//! gaps at the screen-constant [`DOT_R`]. F3 replaced the NC3 stack of three
//! out-of-phase grids (vertical striping / moiré under zoom) with ONE nested
//! power-of-2 square lattice riding the base grid's exact phase —
//! [`land_mesh_lod::nested_lod_shapes`] — so every fade level is a single
//! coherent lattice. The fade rides the cached mesh's vertex colors
//! (`land_mesh_lod::tier_ink`, `LAND_INK`'s monochrome RGB at ramped alpha),
//! the emission stays windowed (only the visible tier slots emit; the
//! 4× grid never fully loads), and no hard LOD switch exists anywhere: zero
//! popping at every zoom. The embedded lens never zooms (identity view →
//! both bands dark), so it emits byte-identically.

use std::sync::Arc;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use super::{land_mesh_lod, mask, view, Map2DView, Projection, DOT_R, LAND_INK, LAT_BOT, LAT_TOP};

/// NM2 cull margin: a dot whose centre sits a dot diameter clear of the body
/// can never paint a pixel — the zoomed rebuild emits only the visible
/// window (at identity every projection sits inside the body, so the cull is
/// inert and the frozen emission rides verbatim).
pub(super) fn cull(body: Rect) -> Rect {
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

/// The pop-out 2D lens's cache slot (`world::paint_world`).
const MAP_2D_SLOT: &str = "gn_map_2d_land_dots";
/// The embedded preview's cache slot (`embedded::paint_dot_matrix`).
const EMBEDDED_SLOT: &str = "gn_embedded_land_dots";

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
/// `(body, pixels_per_point, view)` changes. H2 (v0.13.10): the view rides
/// the key EXACTLY — the old 0.05-step quantization buckets snapped the
/// dots against the continuously-zoomed arcs/markers (the jitter), so a
/// wheel frame now rebuilds through the direct emitter and an idle frame
/// hits. `pub(super)` — the cache tests pin hit/invalidation through the
/// same seam the painters use.
pub(super) fn land_dot_mesh(
    ctx: &egui::Context,
    id: egui::Id,
    body: Rect,
    view: Map2DView,
) -> Arc<egui::Mesh> {
    let ppp = ctx.pixels_per_point();
    if let Some(slot) = ctx.data(|d| d.get_temp::<LandDotSlot>(id)) {
        if slot.matches(body, ppp, view) {
            return slot.mesh;
        }
    }
    let mesh = Arc::new(build_land_dot_mesh(body, view));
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

/// One cached slot: the `(body, ppp, view)` key + the emitted mesh.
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
/// adaptive coarse matrix per [`lattice`] (V1 opt 1), plus the F3 nested
/// power-of-2 LOD refinement faded in by zoom — the single builder seam both
/// the cached mesh and the lattice tests ride. NM2: every dot centre rides
/// the view transform, and the [`cull`] margin drops the off-window dots the
/// zoomed rebuild would otherwise emit in vain.
pub(super) fn dot_shapes(body: Rect, view: Map2DView) -> Vec<egui::Shape> {
    let mut out = match lattice(body) {
        Lattice::Dense => dense_dot_shapes(body, view),
        Lattice::Coarse { cols, rows, .. } => coarse_dot_shapes(body, cols, rows, view),
    };
    out.extend(land_mesh_lod::nested_lod_shapes(body, view));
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

/// H2 (v0.13.10): the octagon's side count — an 8-sided regular polygon
/// reads as a circle at the [`DOT_R`] dot size while emitting 9 vertices +
/// 8 triangles per dot with zero tessellator overhead.
const OCTAGON_SIDES: usize = 8;

/// H2: one dot as an 8-sided regular octagon — the center vertex +
/// [`OCTAGON_SIDES`] ring vertices at the exact `radius`, the
/// [`OCTAGON_SIDES`] fan triangles, all on untextured `WHITE_UV` vertices
/// ([`egui::Mesh::colored_vertex`]) in the dot's exact `color`.
fn push_octagon_dot(mesh: &mut egui::Mesh, center: Pos2, radius: f32, color: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, color);
    for k in 0..OCTAGON_SIDES {
        let angle = k as f32 * std::f32::consts::TAU / OCTAGON_SIDES as f32;
        mesh.colored_vertex(
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            ),
            color,
        );
    }
    for k in 0..OCTAGON_SIDES as u32 {
        mesh.add_triangle(
            base,
            base + 1 + k,
            base + 1 + (k + 1) % OCTAGON_SIDES as u32,
        );
    }
}

/// H2 (v0.13.10): the direct dot-mesh builder — the [`dot_shapes`] emission
/// merged straight into ONE [`egui::Mesh`] (9 vertices + 8 triangles per
/// visible culled dot via [`push_octagon_dot`]), replacing the old
/// `ctx.tessellate` run over thousands of `circle_filled` shapes: zero
/// tessellator overhead on the wheel-gesture rebuild, zero font-atlas UV
/// dependency (every vertex rides `WHITE_UV`, so a later atlas
/// growth/realloc can never squash the dots), and the octagon IS the
/// circle at [`DOT_R`]. The cached mesh the painters submit rides this.
fn build_land_dot_mesh(body: Rect, view: Map2DView) -> egui::Mesh {
    let shapes = dot_shapes(body, view);
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(shapes.len() * (OCTAGON_SIDES + 1));
    mesh.reserve_triangles(shapes.len() * OCTAGON_SIDES);
    for shape in shapes {
        if let egui::Shape::Circle(dot) = shape {
            push_octagon_dot(&mut mesh, dot.center, dot.radius, dot.fill);
        }
    }
    mesh
}
