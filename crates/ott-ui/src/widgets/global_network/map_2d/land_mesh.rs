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
//! list the per-frame painters used to emit (same tessellation options,
//! same font-atlas prerasterized discs) — so the vertices are the live
//! path's vertices by construction. `land_mesh_tests` pins this against a
//! verbatim re-run of the frozen legacy loop, plus the cache
//! hit/invalidation contract on size change.
//!
//! Slots: the pop-out 2D lens and the embedded preview paint with
//! independent body rects (and can be on screen together), so each lens
//! carries its own `ctx.data` slot — a shared slot would thrash (every
//! frame invalidating the other's mesh). Rebuilds happen only on
//! resize/move/DPI change; steady-state frames pay one shape add.

use std::sync::Arc;

use eframe::egui::{self, Rect};

use crate::theme;

use super::{mask, Projection, DOT_R, LAT_BOT, LAT_TOP};

/// The pop-out 2D lens's cache slot (`world::paint_world`).
const MAP_2D_SLOT: &str = "gn_map_2d_land_dots";
/// The embedded preview's cache slot (`embedded::paint_dot_matrix`).
const EMBEDDED_SLOT: &str = "gn_embedded_land_dots";

/// Submit the pop-out 2D lens's cached land-dot mesh into `painter` (one
/// shape add; a degenerate body carries no dots and adds nothing).
pub fn paint_map_2d_dots(painter: &egui::Painter, body: Rect) {
    submit(painter, egui::Id::unique(MAP_2D_SLOT), body);
}

/// Submit the embedded preview's cached land-dot mesh into `painter` (the
/// compact lens's own slot — see the module docs).
pub fn paint_embedded_dots(painter: &egui::Painter, body: Rect) {
    submit(painter, egui::Id::unique(EMBEDDED_SLOT), body);
}

/// The slot seam: the cached mesh for `body`, rebuilt only when
/// `(body, pixels_per_point)` changes. `pub(super)` — the cache tests pin
/// hit/invalidation through the same seam the painters use.
pub(super) fn land_dot_mesh(ctx: &egui::Context, id: egui::Id, body: Rect) -> Arc<egui::Mesh> {
    let ppp = ctx.pixels_per_point();
    if let Some(slot) = ctx.data(|d| d.get_temp::<LandDotSlot>(id)) {
        if slot.matches(body, ppp) {
            return slot.mesh;
        }
    }
    let mesh = Arc::new(build_land_dot_mesh(ctx, body));
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            LandDotSlot {
                body,
                ppp,
                mesh: Arc::clone(&mesh),
            },
        )
    });
    mesh
}

fn submit(painter: &egui::Painter, id: egui::Id, body: Rect) {
    let dots = land_dot_mesh(painter.ctx(), id, body);
    if !dots.is_empty() {
        painter.add(egui::Shape::Mesh(dots));
    }
}

/// One cached slot: the `(body, ppp)` key + the tessellated mesh.
#[derive(Clone)]
struct LandDotSlot {
    body: Rect,
    ppp: f32,
    mesh: Arc<egui::Mesh>,
}

impl LandDotSlot {
    fn matches(&self, body: Rect, ppp: f32) -> bool {
        self.body == body && self.ppp == ppp
    }
}

/// The frozen legacy emission, verbatim: one `circle_filled` per land dot
/// over the square-pitch resampling of the 2° mask (the row count derived
/// from the column pitch, the mask rows resampled onto the finer latitude
/// band). The identity test re-runs this loop as an independent regression
/// pin, so this stays private — the mesh is built from it, the test from
/// its own copy.
fn legacy_dot_shapes(body: Rect) -> Vec<egui::Shape> {
    let mut out = Vec::new();
    if !body.is_positive() {
        return out;
    }
    let proj = Projection::new(body);
    let pitch = body.width() / mask::COLS as f32;
    let rows = ((body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / mask::STEP) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if let Some(p) = proj.project(-180.0 + (col as f32 + 0.5) * mask::STEP, lat) {
                if mask::is_land(col, mrow) {
                    out.push(egui::Shape::circle_filled(p, DOT_R, theme::INK_DIM));
                }
            }
        }
    }
    out
}

/// Tessellate the dot shapes once through egui's own pipeline — the same
/// `Context::tessellate` the frame runs (same options, same font-atlas
/// prerasterized discs) — and merge the result into one mesh. Every dot
/// shares one clip rect and one texture (the font atlas), so egui emits a
/// single mesh primitive in practice; the append loop stays honest for any
/// split.
fn build_land_dot_mesh(ctx: &egui::Context, body: Rect) -> egui::Mesh {
    let shapes: Vec<egui::epaint::ClippedShape> = legacy_dot_shapes(body)
        .into_iter()
        .map(|shape| egui::epaint::ClippedShape {
            clip_rect: body,
            shape,
            transform_after_tessellation: egui::epaint::emath::TSTransform::IDENTITY,
        })
        .collect();
    let mut mesh = egui::Mesh::default();
    for prim in ctx.tessellate(shapes, ctx.pixels_per_point()) {
        if let egui::epaint::Primitive::Mesh(part) = prim.primitive {
            mesh.append_ref(&part);
        }
    }
    mesh
}
