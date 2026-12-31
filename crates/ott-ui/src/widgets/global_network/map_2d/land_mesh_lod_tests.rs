//! F3 (v0139): the nested power-of-2 lattice pins — the zoom tiers' fade
//! grammar (`tier_alpha` / `tier_ink` ramping across the bands, no hard LOD
//! switch anywhere), the below-band darkness contract (the identity frame —
//! the embedded lens's never-zooming view included — stays verbatim
//! `LAND_INK`), and the base-lattice phase nesting (a base dot's map
//! fraction is an exact integer slot of the 2×/4× grids at every body row
//! count — the moiré's root cause pinned gone). Split out of
//! [`super::land_mesh_tests`] for the line budget (the `hover_tests`
//! precedent); the body fixtures ride the parent file's `pub(super)`
//! helpers.

use eframe::egui::{self, Vec2};

use super::{
    land_mesh, land_mesh_lod,
    land_mesh_tests::{embedded_body, test_body},
    mask, Map2DView, LAND_INK,
};

/// NC3 + F3: the dynamic dot density crossfades instead of popping —
/// `tier_alpha` ramps 0→1 across each band (zero at/below the start, one
/// at/above the end, no hard LOD switch anywhere); the identity frame emits
/// the frozen 2° ink only (no nested tier rides it); and at the 1° band's
/// midpoint the base lattice stays full-ink while the nested tier rides
/// exactly the ramped-alpha ink.
#[test]
fn lod_tiers_crossfade_without_popping() {
    let d1 = land_mesh_lod::DEG1_BAND;
    assert_eq!(land_mesh_lod::tier_alpha(1.0, d1), 0.0);
    assert_eq!(land_mesh_lod::tier_alpha(1.75, d1), 0.0);
    assert_eq!(land_mesh_lod::tier_alpha(2.0, d1), 0.5);
    assert_eq!(land_mesh_lod::tier_alpha(2.25, d1), 1.0);
    assert_eq!(land_mesh_lod::tier_alpha(8.0, d1), 1.0);
    let h = land_mesh_lod::HALFDEG_BAND;
    assert_eq!(land_mesh_lod::tier_alpha(3.4, h), 0.0);
    assert_eq!(land_mesh_lod::tier_alpha(4.0, h), 0.5);
    assert_eq!(land_mesh_lod::tier_alpha(4.5, h), 1.0);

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
    // The 1° band's midpoint (2.0×): base dots stay full-ink, the nested
    // tier rides exactly the half-alpha ink, and nothing else (the 0.5°
    // tier is still below its 3.5× band) — the fade, readable in the
    // vertex colors.
    let mid = land_mesh::dot_shapes(body, Map2DView::at(2.0, Vec2::splat(0.5)));
    let ramped = land_mesh_lod::tier_ink(0.5);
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

/// F3: below the 1° band the nested tiers stay dark — the emission is
/// still the base lattice alone: every dot rides the verbatim `LAND_INK`
/// (no ramped tier ink at any zoom below the band, the embedded lens's
/// never-zooming identity included).
#[test]
fn nested_tiers_stay_dark_below_their_bands() {
    let body = test_body();
    for zoom in [1.0, 1.4, 1.74] {
        let shapes = land_mesh::dot_shapes(body, Map2DView::at(zoom, Vec2::splat(0.5)));
        assert!(!shapes.is_empty(), "zoom {zoom} still plots land");
        for shape in &shapes {
            let egui::Shape::Circle(c) = shape else {
                panic!("land dots are circle_filled");
            };
            assert_eq!(c.fill, LAND_INK, "zoom {zoom}: base lattice only");
        }
    }
}

/// F3: the nested lattice keeps the base lattice's exact phase — a base
/// dot's map fraction IS an integer slot of the 2× grid (the odd slot
/// `(2c+1, 2r+1)`) and of the 4× grid (`(4c+2, 4r+2)`), bit-exactly for
/// every base row count (the tiers double/quadruple the body-derived
/// `rows0`, so the nesting must hold for any of them — no phase drift at
/// any body size, the moiré's root cause gone). Plus the shared row seam:
/// [`land_mesh_lod::base_rows`] mirrors the frozen square-pitch derivation
/// on both production bodies.
#[test]
fn nested_lattice_keeps_the_base_lattice_phase() {
    let cols0 = mask::COLS;
    for rows0 in [1usize, 87, 127, 128] {
        for c in 0..cols0 {
            for r in 0..rows0 {
                // The base dot's fractions (cell centres of the base grid)…
                let bx = (c as f32 + 0.5) / cols0 as f32;
                let by = (r as f32 + 0.5) / rows0 as f32;
                // …are exactly the 2× grid's odd slots (vertex convention:
                // slot k sits at k / grid-cols).
                assert_eq!(bx, (2 * c + 1) as f32 / (2 * cols0) as f32);
                assert_eq!(by, (2 * r + 1) as f32 / (2 * rows0) as f32);
                // …and the 4× grid's slots (the 2× slots double exactly).
                assert_eq!(bx, (4 * c + 2) as f32 / (4 * cols0) as f32);
                assert_eq!(by, (4 * r + 2) as f32 / (4 * rows0) as f32);
                assert_eq!(
                    (2 * c + 1) as f32 / (2 * cols0) as f32,
                    (2 * (2 * c + 1)) as f32 / (4 * cols0) as f32,
                    "the 2× slot nests into the 4× grid"
                );
            }
        }
    }
    // The shared row seam: the frozen square-pitch derivation on the two
    // production bodies (the pop-out's ~4.3px pitch → 127 rows; the
    // embedded's 2.0px pitch → 59).
    assert_eq!(land_mesh_lod::base_rows(test_body()), 127);
    assert_eq!(land_mesh_lod::base_rows(embedded_body()), 59);
}
