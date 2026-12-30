//! P1 cache contract: the cached land-dot mesh must be vertex-identical to
//! the frozen per-frame `circle_filled` emission (exact vertex/index
//! equality at both scale factors — the O2 memory-grid test pattern), and
//! the `(body, ppp)` cache must hit on unchanged frames and rebuild on a
//! size change. LD1 re-anchors the identity to the untextured
//! tessellation: the builder — and this file's legacy re-run —
//! tessellate with `prerasterized_discs` off, so every cached vertex
//! rides `epaint::WHITE_UV` (zero font-atlas UV dependency, pinned
//! below). The legacy loop below is a VERBATIM copy of the loop
//! `paint_world` / `paint_dot_matrix` used to run — the independent pin:
//! if `land_mesh`'s builder ever drifts from it, this fails.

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
/// lattice; the compact lens's coarse matrix is pinned below.
fn test_body() -> Rect {
    Rect::from_min_size(Pos2::new(24.0, 18.0), Vec2::new(778.0, 551.0))
}

/// The production embedded lens body (the 384×140 widget at 1440×900: the
/// 12px side inset + the 16px identity band + the 6px foot — the opt-1
/// study's 360×118 geometry at an off-origin position).
fn embedded_body() -> Rect {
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
        // LD1: the frozen contract is the untextured tessellation, so the
        // legacy re-run flips `prerasterized_discs` exactly like the builder.
        let prev_discs = ctx.tessellation_options(|o| o.prerasterized_discs);
        ctx.tessellation_options_mut(|o| o.prerasterized_discs = false);
        let legacy = ctx.tessellate(legacy_shapes(body), ppp);
        ctx.tessellation_options_mut(|o| o.prerasterized_discs = prev_discs);
        // (b) the cached mesh the P1 painters submit.
        let mesh = land_mesh::land_dot_mesh(
            &ctx,
            egui::Id::unique("land_identity"),
            body,
            Map2DView::default(),
        );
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

/// NC1: the cache key quantizes the wheel zoom — the identity view sits on
/// the grid (every frozen identity pin rides byte-identically), two views
/// inside one `KEY_ZOOM_STEP` bucket share one mesh (consecutive wheel
/// frames hit instead of re-tessellating the full lattice), a bucket
/// crossing rebuilds, and the mid-bucket view's key IS the bucket view (the
/// stored mesh and its key stay consistent — the mesh was built from the
/// bucket's view).
#[test]
fn land_dot_cache_key_quantizes_the_zoom() {
    let ctx = font_ctx(1.0);
    let body = test_body();
    assert_eq!(
        land_mesh::quantized_view(Map2DView::default()),
        Map2DView::default(),
        "the identity view sits on the quantization grid"
    );
    let id = egui::Id::unique("land_quantum");
    let a = Map2DView::at(2.40, Vec2::splat(0.5));
    let b = Map2DView::at(2.42, Vec2::splat(0.5));
    let mesh_a = land_mesh::land_dot_mesh(&ctx, id, body, a);
    assert!(!mesh_a.is_empty(), "the test body must carry dots");
    // One bucket: the 2.42 frame hits the 2.40 mesh — no re-tessellation.
    let hit = land_mesh::land_dot_mesh(&ctx, id, body, b);
    assert!(
        Arc::ptr_eq(&mesh_a, &hit),
        "one step-bucket shares the mesh"
    );
    // The key rides the bucket: quantizing the mid-bucket view lands exactly
    // on the bucket's view — the mesh `a` built IS the mesh `b`'s key asks
    // for (mesh and key stay consistent).
    assert_eq!(land_mesh::quantized_view(b), a, "the key rides the bucket");
    // A crossing rebuilds.
    let c = Map2DView::at(2.46, Vec2::splat(0.5));
    let mesh_c = land_mesh::land_dot_mesh(&ctx, id, body, c);
    assert!(!Arc::ptr_eq(&mesh_a, &mesh_c), "a bucket crossing rebuilds");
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
/// (no off-window dot rides the mesh), and the emission is far sparser than
/// the full-extent one (the window covers 1/64 of the map area).
#[test]
fn zoomed_land_mesh_culls_off_window_dots() {
    let body = test_body();
    let identity = land_mesh::dot_shapes(body, Map2DView::default());
    // The Bay Area's map fraction (lon −122.1 → 0.161, lat 37.5 → 0.298).
    let zoomed_view = Map2DView::at(8.0, Vec2::new(0.161, 0.298));
    let zoomed = land_mesh::dot_shapes(body, zoomed_view);
    assert!(!zoomed.is_empty(), "the zoomed window still plots land");
    // NM2 + NC3: the windowed 3-tier emission stays far below the full-extent
    // 2° lattice, and the 0.5° grid (86k cells) never fully loads.
    assert!(
        zoomed.len() * 4 < identity.len(),
        "the 8× window ({}) stays sparse vs the full extent ({})",
        zoomed.len(),
        identity.len()
    );
    assert!(
        zoomed.len() < mask_halfdeg::land_dots(),
        "the 0.5° grid never fully loads into the window: {}",
        zoomed.len()
    );
    let cull = body.expand(DOT_R + 1.0);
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

/// NM2 + NC3: the zoomed emission is exactly the frozen lattice re-projected
/// through the view and culled to the window — a test-side copy of the
/// builder's loop (the `legacy_shapes` pattern) re-derives every dot's
/// transformed centre, and the two sets must match exactly (order-insensitive).
/// At 3.0× the 1° tier's band is fully open, so the re-derivation covers the
/// 2° base **and** the 1° sublayer (the 0.5° tier is still below its band).
#[test]
fn zoomed_land_dots_ride_the_view_transform() {
    let body = test_body();
    let view = Map2DView::at(3.0, Vec2::new(0.161, 0.298));
    let pitch = body.width() / mask::COLS as f32;
    let rows = ((body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    let cull = body.expand(DOT_R + 1.0);
    let mut expected: Vec<Pos2> = Vec::new();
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
    // NC3: the 1° tier at full alpha under the same view + crop + cull —
    // the windowed builder set equals this full-grid set under the cull.
    for row in 0..mask_1deg::ROWS {
        let lat = 90.0 - (row as f32 + 0.5) * mask_1deg::STEP;
        if lat > LAT_TOP || lat < LAT_BOT {
            continue;
        }
        for col in 0..mask_1deg::COLS {
            if !mask_1deg::is_land(col, row) {
                continue;
            }
            let lon = -180.0 + (col as f32 + 0.5) * mask_1deg::STEP;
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
        "the zoomed emission must be the frozen lattice under the view"
    );
}

/// NC3: the dynamic dot density crossfades instead of popping — `tier_alpha`
/// ramps 0→1 across each band (zero at/below the start, one at/above the end,
/// no hard LOD switch anywhere); the identity frame emits the frozen 2° ink
/// only (no sublayer rides it); and at the 1° band's midpoint the base lattice
/// stays full-ink while the sublayer rides exactly the ramped-alpha ink.
#[test]
fn lod_tiers_crossfade_without_popping() {
    let d1 = land_mesh::DEG1_BAND;
    assert_eq!(land_mesh::tier_alpha(1.0, d1), 0.0);
    assert_eq!(land_mesh::tier_alpha(1.75, d1), 0.0);
    assert_eq!(land_mesh::tier_alpha(2.0, d1), 0.5);
    assert_eq!(land_mesh::tier_alpha(2.25, d1), 1.0);
    assert_eq!(land_mesh::tier_alpha(8.0, d1), 1.0);
    let h = land_mesh::HALFDEG_BAND;
    assert_eq!(land_mesh::tier_alpha(3.4, h), 0.0);
    assert_eq!(land_mesh::tier_alpha(4.0, h), 0.5);
    assert_eq!(land_mesh::tier_alpha(4.5, h), 1.0);

    // The identity frame: every dot rides the frozen LAND_INK verbatim.
    let body = test_body();
    let ident = land_mesh::dot_shapes(body, Map2DView::default());
    assert!(!ident.is_empty());
    for shape in &ident {
        let egui::Shape::Circle(c) = shape else {
            panic!("land dots are circle_filled");
        };
        assert_eq!(c.fill, LAND_INK, "the identity frame stays verbatim");
    }

    // The 1° band's midpoint (2.0×): base dots stay full-ink, the sublayer
    // rides exactly the half-alpha ink, and nothing else (the 0.5° tier is
    // still below its 3.5× band) — the fade, readable in the vertex colors.
    let mid = land_mesh::dot_shapes(body, Map2DView::at(2.0, Vec2::splat(0.5)));
    let ramped = land_mesh::tier_ink(0.5);
    let mut sub = 0;
    for shape in &mid {
        let egui::Shape::Circle(c) = shape else {
            panic!("land dots are circle_filled");
        };
        assert!(c.fill == LAND_INK || c.fill == ramped);
        sub += (c.fill == ramped) as usize;
    }
    assert!(sub > 100, "the 1° tier must fade in at the midpoint: {sub}");
}
