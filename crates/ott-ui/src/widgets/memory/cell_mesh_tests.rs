//! P2 cache contract: the cached cell mesh must be exactly what the O2
//! per-frame path builds (the free-then-active merge, vertex/index equality
//! against an independent re-run of the legacy `push_grid` emission — the
//! memory O2 / CO1 land-mesh test pattern), and the `(grid rect, filled
//! cells, pixels_per_point)` cache must hit on unchanged frames and rebuild
//! when the usage or the rect changes.

use std::sync::Arc;

use super::*;

const GIB: u64 = 1024 * 1024 * 1024;

/// A production-ish RAM body at an off-origin position (fractional pixel
/// rounding must match too — the O2 tessellation test's stance). 980×500
/// fits 81×41 = 3321 cells.
fn ram_body() -> Rect {
    Rect::from_min_size(Pos2::new(24.0, 18.0), Vec2::new(980.0, 500.0))
}

/// The 2-row swap band a wide content rect reserves (980px → 81 columns →
/// 162 cells, `2 * 12 - 4 = 20px` tall).
fn swap_band() -> Rect {
    Rect::from_min_size(
        Pos2::new(10.0, 20.0),
        Vec2::new(980.0, SWAP_ROWS as f32 * CELL_PITCH - CELL_SPACING),
    )
}

/// The cache key (`filled`) and the fill ([`cell_states`]) must agree by
/// construction — over a spread of cell counts and usage fractions (zero,
/// partial, full and over-full), `filled_cells` equals the Active count
/// `cell_states` produces, so a cache hit can never serve a stale tier.
#[test]
fn filled_cells_pins_the_lit_count_cell_states_uses() {
    for cells in [0, 1, 10, 162, 3321] {
        for (active, total) in [
            (0, 0),
            (0, 100),
            (50, 100),
            (99, 100),
            (100, 100),
            (250, 100),
        ] {
            let filled = filled_cells(cells, active, total);
            let lit = cell_states(cells, active, total)
                .iter()
                .filter(|s| **s == CellState::Active)
                .count();
            assert_eq!(filled, lit, "cells {cells} at {active}/{total}");
            assert!(filled <= cells, "the lit count never exceeds the grid");
        }
    }
}

/// P2: the RAM slot hits on an unchanged `(body, filled, ppp)` — the same
/// `Arc` rides back (the 1 Hz-tick steady state pays one shape add) — and
/// rebuilds when the usage (a different lit count), the rect (resize/move)
/// or the DPI changes. The key is the lit-cell count, not the byte counts:
/// a different `(active, total)` pair with the same fill still hits.
#[test]
fn cell_mesh_cache_hits_and_invalidates_on_usage_and_rect() {
    let body = ram_body();
    let mut meshes = CellMeshCache::default();
    let ppp = 1.0;

    let first = meshes.ram_mesh(body, 50 * GIB, 100 * GIB, ppp);
    assert!(!first.is_empty(), "the test grid must carry cells");

    // Unchanged frame: cache hit — the cached Arc rides back verbatim.
    let hit = meshes.ram_mesh(body, 50 * GIB, 100 * GIB, ppp);
    assert!(
        Arc::ptr_eq(&first, &hit),
        "an unchanged frame must hit the cache"
    );

    // Same lit count via different bytes (25/50 == 50/100 at 50%): hit.
    let same_fill = meshes.ram_mesh(body, 25 * GIB, 50 * GIB, ppp);
    assert!(
        Arc::ptr_eq(&first, &same_fill),
        "the key is the filled count, not the byte counts"
    );

    // Usage change (a different lit count): rebuild — and the new usage
    // sticks (the next unchanged frame hits it).
    let changed = meshes.ram_mesh(body, 60 * GIB, 100 * GIB, ppp);
    assert!(
        !Arc::ptr_eq(&first, &changed),
        "a usage change must rebuild"
    );
    let again = meshes.ram_mesh(body, 60 * GIB, 100 * GIB, ppp);
    assert!(Arc::ptr_eq(&changed, &again), "the rebuild then hits");

    // Rect change (a move keeps the grid size but shifts every cell):
    // rebuild — the single slot was taken by the new key.
    let moved = Rect::from_min_size(body.min + Vec2::new(3.0, 0.0), body.size());
    let moved_mesh = meshes.ram_mesh(moved, 60 * GIB, 100 * GIB, ppp);
    assert!(
        !Arc::ptr_eq(&changed, &moved_mesh),
        "a rect change must rebuild"
    );

    // DPI change: rebuild (the pixel rounding differs).
    let zoomed = meshes.ram_mesh(body, 60 * GIB, 100 * GIB, 1.5);
    assert!(
        !Arc::ptr_eq(&moved_mesh, &zoomed),
        "a pixels_per_point change must rebuild"
    );
}

/// P2 render identity: the cached mesh must be exactly the O2 free/active
/// pair merged free-then-active — an independent re-run of the legacy
/// per-frame path (`cell_states` + the cached shuffle + `push_grid`, merged
/// by hand) must match the cache vertex-for-vertex and index-for-index.
#[test]
fn cached_ram_mesh_is_the_o2_merge_of_the_two_tiers() {
    let body = ram_body();
    let metrics = grid_metrics(body.size());

    // The legacy per-frame emission, re-run independently of the cache.
    let states = cell_states(metrics.rows * metrics.columns, 50 * GIB, 100 * GIB);
    let accessors = shuffled_accessors(states.len());
    let mut legacy = CellMeshes::default();
    push_grid(
        &mut legacy,
        &CellGrid {
            origin: body.min + metrics.offset,
            rows: metrics.rows,
            columns: metrics.columns,
            states: &states,
            accessors: &accessors,
        },
        1.0,
    );
    let mut expected = legacy.free;
    expected.append_ref(&legacy.active);
    assert!(
        !expected.vertices.is_empty(),
        "the test grid must carry cells"
    );

    let mut meshes = CellMeshCache::default();
    let cached = meshes.ram_mesh(body, 50 * GIB, 100 * GIB, 1.0);

    assert_eq!(expected.vertices, cached.vertices, "vertex mismatch");
    assert_eq!(expected.indices, cached.indices, "index mismatch");
}

/// P2: the swap band follows the same `(band, filled, ppp)` contract — hit
/// on unchanged frames (including a same-fill byte change), rebuild on a
/// usage change and on a rect change (a wider band fits another column).
#[test]
fn swap_mesh_cache_hits_and_invalidates() {
    let band = swap_band();
    let mut meshes = CellMeshCache::default();

    let first = meshes.swap_mesh(band, 50 * GIB, 100 * GIB, 1.0);
    assert!(!first.is_empty(), "the test band must carry cells");

    // Unchanged frame: cache hit.
    let hit = meshes.swap_mesh(band, 50 * GIB, 100 * GIB, 1.0);
    assert!(
        Arc::ptr_eq(&first, &hit),
        "an unchanged frame must hit the cache"
    );

    // Same lit count via different bytes (1/2 == 50/100 at 50%): hit.
    let same_fill = meshes.swap_mesh(band, GIB, 2 * GIB, 1.0);
    assert!(Arc::ptr_eq(&first, &same_fill));

    // Usage change: rebuild.
    let changed = meshes.swap_mesh(band, 70 * GIB, 100 * GIB, 1.0);
    assert!(
        !Arc::ptr_eq(&first, &changed),
        "a usage change must rebuild"
    );

    // Rect change (one more column fits): rebuild.
    let wider = Rect::from_min_size(
        band.min,
        Vec2::new(band.width() + CELL_PITCH, band.height()),
    );
    let resized = meshes.swap_mesh(wider, 70 * GIB, 100 * GIB, 1.0);
    assert!(
        !Arc::ptr_eq(&changed, &resized),
        "a rect change must rebuild"
    );
}

/// P2: a degenerate grid (less than one cell pitch on an axis) carries no
/// cells and never panics — the `paint()` guard keeps production away from
/// it, the cache stays honest anyway (an empty mesh submits nothing).
#[test]
fn degenerate_grids_carry_empty_meshes() {
    let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(11.0, 11.0));
    let mut meshes = CellMeshCache::default();
    assert!(meshes.ram_mesh(tiny, 50 * GIB, 100 * GIB, 1.0).is_empty());
    assert!(meshes.swap_mesh(tiny, 50 * GIB, 100 * GIB, 1.0).is_empty());
}
