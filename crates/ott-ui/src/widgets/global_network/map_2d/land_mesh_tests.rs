//! P1 cache contract + H2 (v0.13.10) direct emission: the cached mesh is
//! the DIRECT octagon dot emitter — one dot = 9 untextured `WHITE_UV`
//! vertices (center + 8 ring at the exact radius) + 8 triangles in the
//! dot's exact ink, pinned below at both scale factors — and the
//! `(body, ppp, exact view)` cache must hit on unchanged frames and
//! rebuild on a size or view change (no quantization buckets: the dots
//! track the continuously-zoomed arcs/markers 1:1). The legacy loop below
//! is a VERBATIM copy of the frozen per-frame `circle_filled` emission —
//! the independent pin for the resampling lattice's dot counts.

use std::sync::Arc;

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::theme;

use super::{
    land_mesh, mask, mask_1deg, mask_halfdeg, view, Map2DView, Projection, DOT_R, LAND_INK,
    LAT_BOT, LAT_TOP,
};

/// A production-ish pop-out lens body at an off-origin position (fractional
/// pixel rounding must match too — the memory O2 test's stance). The 778px
/// width keeps the 2° pitch at ~4.3px, so the identity test pins the DENSE
/// lattice; the compact lens's coarse matrix is pinned below. Shared with
/// [`super::land_mesh_lod_tests`] (the F3 split).
pub(super) fn test_body() -> Rect {
    Rect::from_min_size(Pos2::new(24.0, 18.0), Vec2::new(778.0, 551.0))
}

/// The production embedded lens body (the 384×140 widget at 1440×900: the
/// 12px side inset + the 16px identity band + the 6px foot — the opt-1
/// study's 360×118 geometry at an off-origin position). Shared with
/// [`super::land_mesh_lod_tests`] (the F3 split).
pub(super) fn embedded_body() -> Rect {
    Rect::from_min_size(Pos2::new(12.0, 16.0), Vec2::new(360.0, 118.0))
}

/// The dot centres of a `circle_filled` emission (the overlap pins).
fn centers(shapes: &[egui::Shape]) -> Vec<Pos2> {
    shapes
        .iter()
        .map(|s| match s {
            egui::Shape::Circle(c) => {
                assert_eq!(c.radius, DOT_R, "the dot radius stays verbatim");
                c.center
            }
            _ => panic!("land dots are circle_filled"),
        })
        .collect()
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

/// H2: the cached mesh is the direct octagon emission — per dot 9 vertices
/// (the center + the 8 ring vertices at the exact [`DOT_R`] radius) and 8
/// triangles, every vertex untextured `WHITE_UV` in the dot's exact ink,
/// the group centers tracking [`land_mesh::dot_shapes`] 1:1 (no
/// tessellator, no quantization).
#[test]
fn cached_land_dots_are_direct_white_uv_octagons() {
    for ppp in [1.0, 1.5] {
        let ctx = font_ctx(ppp);
        let body = test_body();
        let dots = land_mesh::dot_shapes(body, Map2DView::default());
        let mesh = land_mesh::land_dot_mesh(
            &ctx,
            egui::Id::unique("land_octagons"),
            body,
            Map2DView::default(),
        );
        assert_eq!(mesh.vertices.len(), dots.len() * 9, "9 vertices per dot");
        assert_eq!(mesh.indices.len(), dots.len() * 24, "8 triangles per dot");
        assert_eq!(
            mesh.texture_id,
            egui::epaint::TextureId::default(),
            "the untextured mesh rides the font atlas"
        );
        for (i, shape) in dots.iter().enumerate() {
            let egui::Shape::Circle(c) = shape else {
                panic!("land dots are circle_filled");
            };
            let group = &mesh.vertices[i * 9..i * 9 + 9];
            assert_eq!(group[0].pos, c.center, "the center vertex rides the dot");
            for v in group {
                assert_eq!(v.uv, egui::epaint::WHITE_UV, "untextured vertex");
                assert_eq!(v.color, c.fill, "the dot's exact ink");
            }
            for v in &group[1..] {
                let ring = v.pos - c.center;
                assert!(
                    (ring.length() - DOT_R).abs() < 0.001,
                    "the ring rides the exact radius at ppp {ppp}"
                );
            }
        }
    }
}

/// LD1: zero font-atlas UV dependency — every vertex of the cached mesh
/// (dense and coarse lattices, both scale factors) rides
/// `epaint::WHITE_UV` over the default font-atlas `TextureId`, epaint's
/// documented untextured convention: the atlas's (0,0) texel is always
/// white, so a later atlas growth/realloc (new glyphs/modals re-rastering
/// into a bigger atlas) can never squash the dots into dashes or shift
/// them onto glyph fragments.
#[test]
fn cached_land_dots_carry_zero_font_atlas_uv() {
    for ppp in [1.0, 1.5] {
        let ctx = font_ctx(ppp);
        for body in [test_body(), embedded_body()] {
            let mesh = land_mesh::land_dot_mesh(
                &ctx,
                egui::Id::unique("land_uv"),
                body,
                Map2DView::default(),
            );
            assert!(!mesh.is_empty(), "the bodies must carry dots at ppp {ppp}");
            assert_eq!(
                mesh.texture_id,
                egui::epaint::TextureId::default(),
                "the untextured mesh rides the font atlas at WHITE_UV"
            );
            for vertex in &mesh.vertices {
                assert_eq!(
                    vertex.uv,
                    egui::epaint::WHITE_UV,
                    "every vertex must be untextured at ppp {ppp}"
                );
            }
        }
    }
}

/// P1 + NM2: the cache hits on an unchanged `(body, ppp, view)` (the same
/// `Arc` rides back — no rebuild), invalidates on a size change (resize
/// rebuilds; the single-slot cache rebuilds again when the body returns) and
/// invalidates on a view change (the zoom/pan rides the cache key).
#[test]
fn land_dot_cache_hits_and_invalidates_on_size_change() {
    let ctx = font_ctx(1.0);
    let body = test_body();
    let id = egui::Id::unique("land_cache");
    let identity = Map2DView::default();

    let first = land_mesh::land_dot_mesh(&ctx, id, body, identity);
    assert!(!first.is_empty(), "the test body must carry dots");

    // Same (body, ppp, view): cache hit — the cached Arc rides back verbatim.
    let hit = land_mesh::land_dot_mesh(&ctx, id, body, identity);
    assert!(
        Arc::ptr_eq(&first, &hit),
        "an unchanged (body, ppp, view) must hit the cache"
    );

    // NM2: a view change rebuilds — the same body under a zoom is a
    // different mesh (the dots rode the transform).
    let zoomed = Map2DView::at(2.4, Vec2::splat(0.5));
    let zoom_mesh = land_mesh::land_dot_mesh(&ctx, id, body, zoomed);
    assert!(
        !Arc::ptr_eq(&first, &zoom_mesh),
        "a view change must rebuild"
    );
    assert!(!zoom_mesh.is_empty());

    // Resize: rebuild — a different mesh for the new body.
    let resized_body = Rect::from_min_size(body.min, Vec2::new(640.0, 360.0));
    let resized = land_mesh::land_dot_mesh(&ctx, id, resized_body, identity);
    assert!(!Arc::ptr_eq(&first, &resized), "a resize must rebuild");
    assert!(!resized.is_empty());

    // Back to the original body: the single slot was taken by the resize,
    // so this rebuilds again — and the next identical call hits.
    let back = land_mesh::land_dot_mesh(&ctx, id, body, identity);
    assert!(
        !Arc::ptr_eq(&first, &back),
        "single slot: returning rebuilds"
    );
    let again = land_mesh::land_dot_mesh(&ctx, id, body, identity);
    assert!(Arc::ptr_eq(&back, &again), "the rebuild then hits");
}

/// H2: the cache key rides the EXACT view — an identical `(body, ppp, view)`
/// frame hits the cache (idle frames pay zero), but any wheel step rebuilds
/// (2.40 → 2.42 must NOT share one mesh): the old 0.05-step quantization
/// snapped the dots against the continuously-zoomed arcs/markers (the
/// jitter); the dots now track them 1:1.
#[test]
fn land_dot_cache_key_uses_the_exact_view() {
    let ctx = font_ctx(1.0);
    let body = test_body();
    let id = egui::Id::unique("land_exact_view");
    let a = Map2DView::at(2.40, Vec2::splat(0.5));
    let mesh_a = land_mesh::land_dot_mesh(&ctx, id, body, a);
    assert!(!mesh_a.is_empty(), "the test body must carry dots");
    // An unchanged view hits the cache verbatim.
    let hit = land_mesh::land_dot_mesh(&ctx, id, body, a);
    assert!(Arc::ptr_eq(&mesh_a, &hit), "an unchanged view must hit");
    // A hair-step wheel change rebuilds — no bucket snapping.
    let b = Map2DView::at(2.42, Vec2::splat(0.5));
    let mesh_b = land_mesh::land_dot_mesh(&ctx, id, body, b);
    assert!(
        !Arc::ptr_eq(&mesh_a, &mesh_b),
        "a wheel step must rebuild 1:1"
    );
    // The stored slot rides the exact view: the next identical frame hits.
    let again = land_mesh::land_dot_mesh(&ctx, id, body, b);
    assert!(Arc::ptr_eq(&mesh_b, &again), "the exact view then hits");
}

/// V1 (opt 1): the compact embedded body's 2° pitch (2.0px) fuses the 2.4px
/// dots into solid mush, so its lattice resolves to the coarse matrix —
/// pitch ≥ 4.0px on both axes (the no-overlap floor) and every dot pair at
/// least a dot diameter apart (the 2.1px crisp gaps), strictly fewer dots
/// than the dense resampling would emit at the same body.
#[test]
fn compact_embedded_lattice_keeps_the_dots_crisp() {
    let body = embedded_body();
    let lat = land_mesh::lattice(body);
    let land_mesh::Lattice::Coarse {
        cols,
        rows,
        pitch_x,
        pitch_y,
    } = lat
    else {
        panic!("the 2.0px-pitch embedded body must take the coarse matrix");
    };
    assert_eq!((cols, rows), (80, 26), "the opt-1 lattice at 360×118");
    assert!(
        pitch_x >= 4.0 && pitch_y >= 4.0,
        "pitch {pitch_x}×{pitch_y}"
    );

    let dots = centers(&land_mesh::dot_shapes(body, Map2DView::default()));
    assert!(!dots.is_empty(), "the coarse matrix still plots land");
    for (i, a) in dots.iter().enumerate() {
        for b in &dots[i + 1..] {
            assert!(
                a.distance(*b) >= 2.0 * DOT_R,
                "dots overlap at {a} / {b} — the gaps must stay crisp"
            );
        }
    }
    assert!(
        dots.len() < legacy_shapes(body).len(),
        "the coarse matrix must be sparser than the 2° resampling"
    );
}

/// V1: the large pop-out lens keeps the full 2° density — the dense lattice
/// (not the coarse matrix) and exactly the frozen resampling's dot count.
#[test]
fn popout_rect_keeps_the_full_2deg_density() {
    let body = test_body();
    assert_eq!(land_mesh::lattice(body), land_mesh::Lattice::Dense);
    let dense = land_mesh::dot_shapes(body, Map2DView::default()).len();
    assert_eq!(dense, legacy_shapes(body).len(), "the verbatim 2° lattice");
    assert!(
        dense > 3000,
        "the pop-out lens carries the full mask: {dense}"
    );
}

/// V1: the mode switch rides the 2° pitch threshold — a body at exactly the
/// threshold pitch keeps the dense lattice, one hair below takes the coarse
/// matrix (the compact lens sits far below, the pop-out above).
#[test]
fn lattice_mode_switches_at_the_pitch_threshold() {
    let h = 300.0;
    let at = mask::COLS as f32 * land_mesh::COARSE_PITCH_MAX;
    let dense = land_mesh::lattice(Rect::from_min_size(Pos2::ZERO, Vec2::new(at, h)));
    assert_eq!(
        dense,
        land_mesh::Lattice::Dense,
        "the threshold stays dense"
    );
    let below = land_mesh::lattice(Rect::from_min_size(Pos2::ZERO, Vec2::new(at - 1.0, h)));
    assert!(
        matches!(below, land_mesh::Lattice::Coarse { .. }),
        "one hair below the threshold takes the coarse matrix"
    );
}

/// P1: a degenerate (non-positive) body carries no dots and never panics —
/// the upstream lens guards keep production away from it, the cache stays
/// honest anyway (an empty mesh submits nothing).
#[test]
fn degenerate_body_caches_an_empty_mesh() {
    let ctx = font_ctx(1.0);
    let body = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
    let mesh = land_mesh::land_dot_mesh(
        &ctx,
        egui::Id::unique("land_degenerate"),
        body,
        Map2DView::default(),
    );
    assert!(mesh.is_empty());
}

/// NM2: the zoomed rebuild tessellates only the visible window — every dot
/// centre of an 8×-zoomed emission sits within the cull margin of the body
/// (no off-window dot rides the mesh), and the emission is bounded by the
/// nested lattice's window slots (the F3 skip rules keep the three tiers'
/// slots disjoint on the 4× grid, so the windowed set can never exceed the
/// 4× grid's slots inside the cull window — the 366k-cell grid never fully
/// loads).
#[test]
fn zoomed_land_mesh_culls_off_window_dots() {
    let body = test_body();
    let identity = land_mesh::dot_shapes(body, Map2DView::default());
    // The Bay Area's map fraction (lon −122.1 → 0.161, lat 37.5 → 0.298).
    let zoomed_view = Map2DView::at(8.0, Vec2::new(0.161, 0.298));
    let zoomed = land_mesh::dot_shapes(body, zoomed_view);
    assert!(!zoomed.is_empty(), "the zoomed window still plots land");
    let cull = body.expand(DOT_R + 1.0);
    // F3: the windowed nested emission rides at most the 4× grid's slots
    // inside the cull window (the tiers' slots are disjoint there), and
    // the 0.5° mask's full land budget (86k dots) never loads either.
    let rows0 = ((body.height() / (body.width() / mask::COLS as f32))
        .round()
        .max(1.0)) as usize;
    let span_x = (cull.width() / (body.width() * zoomed_view.zoom)).min(1.0);
    let span_y = (cull.height() / (body.height() * zoomed_view.zoom)).min(1.0);
    let slot_cap = ((span_x * 4.0 * mask::COLS as f32).ceil() as usize + 2)
        * ((span_y * 4.0 * rows0 as f32).ceil() as usize + 2);
    assert!(
        zoomed.len() <= slot_cap,
        "the 8× window ({}) rides at most the 4× grid's {} window slots",
        zoomed.len(),
        slot_cap
    );
    assert!(
        zoomed.len() < mask_halfdeg::land_dots(),
        "the 0.5° grid never fully loads into the window: {}",
        zoomed.len()
    );
    for shape in &zoomed {
        let egui::Shape::Circle(c) = shape else {
            panic!("land dots are circle_filled");
        };
        assert!(
            cull.contains(c.center),
            "the zoomed mesh must not carry off-window dots, got {}",
            c.center
        );
    }
    // The identity emission is untouched by the cull seam (every centre
    // sits inside the body by construction).
    for shape in &identity {
        let egui::Shape::Circle(c) = shape else {
            panic!("land dots are circle_filled");
        };
        assert!(body.contains(c.center), "the identity dots ride the body");
    }
}

/// NM2 + F3: the zoomed emission is exactly the frozen base lattice
/// re-projected through the view + the nested power-of-2 LOD refinement —
/// a test-side copy of the builder's math (the `legacy_shapes` pattern)
/// re-derives every dot's transformed centre under the nested skip rules,
/// and the two sets must match exactly (order-insensitive). At 3.0× the
/// 1° band is fully open and the 0.5° band is still dark, so the
/// re-derivation covers the 2° base **and** the 1° nested tier.
#[test]
fn zoomed_land_dots_ride_the_view_transform() {
    let body = test_body();
    let view = Map2DView::at(3.0, Vec2::new(0.161, 0.298));
    let cull = body.expand(DOT_R + 1.0);
    let mut expected: Vec<Pos2> = Vec::new();
    // Tier 0: the frozen 2° base lattice (the verbatim legacy derivation).
    let pitch = body.width() / mask::COLS as f32;
    let rows = ((body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / mask::STEP) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if !mask::is_land(col, mrow) {
                continue;
            }
            let lon = -180.0 + (col as f32 + 0.5) * mask::STEP;
            let m = Vec2::new((lon + 180.0) / 360.0, (LAT_TOP - lat) / (LAT_TOP - LAT_BOT));
            let p_z = view::map_to_screen(m, body, &view);
            if cull.contains(p_z) {
                expected.push(p_z);
            }
        }
    }
    // F3: the 1° nested tier at full alpha under the same view + crop +
    // cull — the 2× lattice's slots minus the base-occupied odd/odd ones,
    // sampling `mask_1deg` at each slot's (lon, lat); the full-grid set
    // equals the windowed builder set under the cull.
    let cols1 = 2 * mask::COLS;
    let rows1 = 2 * rows;
    let dlat1 = (LAT_TOP - LAT_BOT) / rows1 as f32;
    for row in 0..rows1 {
        let lat = LAT_TOP - row as f32 * dlat1;
        let mrow = ((90.0 - lat) / mask_1deg::STEP) as usize;
        for col in 0..cols1 {
            // The nested skip rule: the odd/odd slots are the base dots'
            // exact positions — Tier 0 paints them, Tier 1 never doubles.
            if col % 2 == 1 && row % 2 == 1 {
                continue;
            }
            if !mask_1deg::is_land(col, mrow) {
                continue;
            }
            let lon = -180.0 + col as f32 * mask_1deg::STEP;
            let m = Vec2::new((lon + 180.0) / 360.0, (LAT_TOP - lat) / (LAT_TOP - LAT_BOT));
            let p_z = view::map_to_screen(m, body, &view);
            if cull.contains(p_z) {
                expected.push(p_z);
            }
        }
    }
    let mut actual = centers(&land_mesh::dot_shapes(body, view));
    expected.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    actual.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    assert!(!expected.is_empty(), "the window must carry dots");
    assert_eq!(
        actual, expected,
        "the zoomed emission must be the nested lattice under the view"
    );
}
