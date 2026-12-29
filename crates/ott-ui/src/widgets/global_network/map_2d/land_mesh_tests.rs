//! P1 cache contract: the cached land-dot mesh must be vertex-identical to
//! the frozen per-frame `circle_filled` emission (exact vertex/index
//! equality at both scale factors — the O2 memory-grid test pattern), and
//! the `(body, ppp)` cache must hit on unchanged frames and rebuild on a
//! size change. The legacy loop below is a VERBATIM copy of the loop
//! `paint_world` / `paint_dot_matrix` used to run — the independent pin:
//! if `land_mesh`'s builder ever drifts from it, this fails.

use std::sync::Arc;

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::theme;

use super::{land_mesh, mask, Projection, DOT_R, LAND_INK, LAT_BOT, LAT_TOP};

/// A production-ish lens body at an off-origin position (fractional pixel
/// rounding must match too — the memory O2 test's stance).
fn test_body() -> Rect {
    Rect::from_min_size(Pos2::new(24.0, 18.0), Vec2::new(480.0, 270.0))
}

/// A context with the font atlas built (the prerasterized discs must exist
/// before anything tessellates) at `ppp` — the memory O2 test's setup,
/// verbatim: `set_fonts` defers atlas creation to the first pass, and the
/// zoom factor applies at the start of that pass.
fn font_ctx(ppp: f32) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx.set_pixels_per_point(ppp);
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    assert_eq!(ctx.pixels_per_point(), ppp, "the zoom factor must apply");
    ctx
}

fn clipped(body: Rect, shape: egui::Shape) -> egui::epaint::ClippedShape {
    egui::epaint::ClippedShape {
        clip_rect: body,
        shape,
        transform_after_tessellation: egui::epaint::emath::TSTransform::IDENTITY,
    }
}

/// The frozen per-frame emission, re-run verbatim: one `circle_filled` per
/// land dot over the square-pitch resampling of the 2° mask, clipped to the
/// body — exactly the loop the two 2D painters used to run every frame.
fn legacy_shapes(body: Rect) -> Vec<egui::epaint::ClippedShape> {
    let proj = Projection::new(body);
    let mut out = Vec::new();
    let pitch = body.width() / mask::COLS as f32;
    let rows = ((body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / mask::STEP) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if let Some(p) = proj.project(-180.0 + (col as f32 + 0.5) * mask::STEP, lat) {
                if mask::is_land(col, mrow) {
                    out.push(clipped(
                        body,
                        egui::Shape::circle_filled(p, DOT_R, LAND_INK),
                    ));
                }
            }
        }
    }
    out
}

/// P1: the cached mesh rides `Shape::Mesh` instead of ~6k shape adds, and
/// this is the proof — exact vertex/index equality with the individual
/// `circle_filled` emission the tessellator merged into one mesh (the
/// snapshot PNGs stay byte-identical end-to-end).
#[test]
fn cached_land_dots_are_tessellation_identical() {
    for ppp in [1.0, 1.5] {
        let ctx = font_ctx(ppp);
        let body = test_body();

        // (a) the individual `circle_filled` emission the painters used to
        // make — one per land dot, merged by the tessellator into one mesh.
        let legacy = ctx.tessellate(legacy_shapes(body), ppp);
        // (b) the cached mesh the P1 painters submit.
        let mesh = land_mesh::land_dot_mesh(&ctx, egui::Id::unique("land_identity"), body);
        let batched = ctx.tessellate(vec![clipped(body, egui::Shape::Mesh(mesh))], ppp);

        assert_eq!(legacy.len(), 1, "one merged primitive at ppp {ppp}");
        assert_eq!(batched.len(), 1);
        let (egui::epaint::Primitive::Mesh(a), egui::epaint::Primitive::Mesh(b)) =
            (&legacy[0].primitive, &batched[0].primitive)
        else {
            panic!("expected mesh primitives");
        };
        assert!(!a.vertices.is_empty(), "the test body must carry dots");
        assert_eq!(a.vertices, b.vertices, "vertex mismatch at ppp {ppp}");
        assert_eq!(a.indices, b.indices, "index mismatch at ppp {ppp}");
    }
}

/// P1: the cache hits on an unchanged `(body, ppp)` (the same `Arc` rides
/// back — no rebuild) and invalidates on a size change (resize rebuilds;
/// the single-slot cache rebuilds again when the body returns).
#[test]
fn land_dot_cache_hits_and_invalidates_on_size_change() {
    let ctx = font_ctx(1.0);
    let body = test_body();
    let id = egui::Id::unique("land_cache");

    let first = land_mesh::land_dot_mesh(&ctx, id, body);
    assert!(!first.is_empty(), "the test body must carry dots");

    // Same (body, ppp): cache hit — the cached Arc rides back verbatim.
    let hit = land_mesh::land_dot_mesh(&ctx, id, body);
    assert!(
        Arc::ptr_eq(&first, &hit),
        "an unchanged (body, ppp) must hit the cache"
    );

    // Resize: rebuild — a different mesh for the new body.
    let resized_body = Rect::from_min_size(body.min, Vec2::new(640.0, 360.0));
    let resized = land_mesh::land_dot_mesh(&ctx, id, resized_body);
    assert!(!Arc::ptr_eq(&first, &resized), "a resize must rebuild");
    assert!(!resized.is_empty());

    // Back to the original body: the single slot was taken by the resize,
    // so this rebuilds again — and the next identical call hits.
    let back = land_mesh::land_dot_mesh(&ctx, id, body);
    assert!(
        !Arc::ptr_eq(&first, &back),
        "single slot: returning rebuilds"
    );
    let again = land_mesh::land_dot_mesh(&ctx, id, body);
    assert!(Arc::ptr_eq(&back, &again), "the rebuild then hits");
}

/// P1: a degenerate (non-positive) body carries no dots and never panics —
/// the upstream lens guards keep production away from it, the cache stays
/// honest anyway (an empty mesh submits nothing).
#[test]
fn degenerate_body_caches_an_empty_mesh() {
    let ctx = font_ctx(1.0);
    let body = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
    let mesh = land_mesh::land_dot_mesh(&ctx, egui::Id::unique("land_degenerate"), body);
    assert!(mesh.is_empty());
}
