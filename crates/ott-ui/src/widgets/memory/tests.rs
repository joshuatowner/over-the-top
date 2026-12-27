//! Unit tests for the memory widget (sibling submodule of `memory/mod.rs`,
//! split out per the 500-line gate): v1 grid math, the deterministic fill
//! shuffle, the binary cell tiers, the O2 batched-mesh tessellation proof and
//! the R3 swap-tier layout math.

use super::*;

const GIB: u64 = 1024 * 1024 * 1024;

#[test]
fn grid_math_matches_v1_reset_grid() {
    // SPEC §5.2: rows = floor(H/12), columns = floor(W/12), centered via
    // (body - (n*12 - 4)) / 2. The 1440×900 memory body is 980×256.
    let m = grid_metrics(Vec2::new(980.0, 256.0));
    assert_eq!(m.rows, 21);
    assert_eq!(m.columns, 81);
    assert_eq!(m.offset.x, (980.0 - (81 * 12 - 4) as f32) / 2.0);
    assert_eq!(m.offset.y, (256.0 - (21 * 12 - 4) as f32) / 2.0);
    assert_eq!(m.offset.x, 6.0);
    assert_eq!(m.offset.y, 4.0);
}

#[test]
fn grid_metrics_center_the_matrix_on_odd_remainders() {
    let m = grid_metrics(Vec2::new(100.0, 100.0));
    assert_eq!((m.rows, m.columns), (8, 8));
    let grid_w = (8 * 12 - 4) as f32;
    assert!((m.offset.x - (100.0 - grid_w) / 2.0).abs() < 1e-3);
    assert!((m.offset.y - (100.0 - grid_w) / 2.0).abs() < 1e-3);
    // The grid always fits inside the body with non-negative margins.
    assert!(m.offset.x >= 0.0 && m.offset.y >= 0.0);
    assert!(m.offset.x + grid_w <= 100.0 && m.offset.y + grid_w <= 100.0);
}

#[test]
fn tiny_rects_fit_no_cells_and_render_header_only() {
    // Less than one 12px pitch on either axis: no cells at all.
    assert_eq!(grid_metrics(Vec2::new(11.0, 11.0)).rows, 0);
    assert_eq!(grid_metrics(Vec2::new(11.0, 11.0)).columns, 0);
    assert_eq!(grid_metrics(Vec2::new(0.0, 500.0)).columns, 0);
    assert_eq!(grid_metrics(Vec2::new(500.0, 0.0)).rows, 0);
    // Exactly one pitch on both axes fits a single cell.
    let m = grid_metrics(Vec2::new(12.0, 12.0));
    assert_eq!((m.rows, m.columns), (1, 1));
    assert_eq!(m.offset, Vec2::new(2.0, 2.0));
}

#[test]
fn shuffle_is_a_deterministic_permutation() {
    let a = shuffled_accessors(60);
    let b = shuffled_accessors(60);
    assert_eq!(a, b, "the fixed seed must replay identically");
    let mut sorted = a.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..60).collect::<Vec<_>>(), "must be a permutation");
    assert_ne!(a, (0..60).collect::<Vec<_>>(), "the shuffle must scramble");
    assert!(shuffled_accessors(0).is_empty());
    assert_eq!(shuffled_accessors(1), vec![0]);
}

#[test]
fn cell_states_partition_into_two_tiers() {
    // T19 / v1 graph.tsx: strictly binary shading — active white, free
    // dark gray. buff/cache bytes never tint a cell (the v1 cache entry
    // is commented out), so a 25%-cache snapshot paints ZERO mid-gray
    // cells: 50 active + 50 free, nothing in between.
    let states = cell_states(100, 50 * GIB, 100 * GIB);
    assert_eq!(
        states.iter().filter(|s| **s == CellState::Active).count(),
        50
    );
    assert_eq!(states.iter().filter(|s| **s == CellState::Free).count(), 50);
    // Tiers fill in accessor order: active first, free last (v1 onUpdate).
    assert_eq!(states[0], CellState::Active);
    assert_eq!(states[99], CellState::Free);

    // buffcache is not even a parameter any more: the fill follows
    // `active / total` alone (v1 `getGridValues` maps only active).
    assert_eq!(
        cell_states(10, 9 * GIB, 10 * GIB)
            .iter()
            .filter(|s| **s == CellState::Active)
            .count(),
        9
    );

    // Degenerate inputs never panic or overflow.
    assert!(cell_states(0, 0, 0).is_empty());
    assert!(cell_states(10, 0, 0).iter().all(|s| *s == CellState::Free));
    // Over-filled snapshots clamp to the grid.
    let full = cell_states(10, 10 * GIB, 10 * GIB);
    assert!(full.iter().all(|s| *s == CellState::Active));
    // The active fraction rounds: 0.56 of 100 cells → 56 white.
    let states = cell_states(100, 56, 100);
    assert_eq!(
        states.iter().filter(|s| **s == CellState::Active).count(),
        56
    );
}

#[test]
fn tier_colors_are_monochrome_two_tier() {
    assert_eq!(CellState::Free.color(), Color32::from_rgb(50, 50, 50));
    assert_eq!(CellState::Active.color(), Color32::from_rgb(255, 255, 255));
    // Grey-white gradient endpoints and partial (edge) cells.
    assert_eq!(cell_gradient_color(0.0), Color32::from_rgb(50, 50, 50));
    assert_eq!(cell_gradient_color(1.0), Color32::from_rgb(255, 255, 255));
    let mid = cell_gradient_color(0.5);
    assert!((140..=165).contains(&mid.r()), "mid lerp got {mid:?}");
    assert_eq!(cell_gradient_color(-1.0), Color32::from_rgb(50, 50, 50));
    assert_eq!(cell_gradient_color(2.0), Color32::from_rgb(255, 255, 255));
}

#[test]
fn permutation_cache_regenerates_only_on_resize() {
    let mut cache = PermutationCache::default();

    // First request generates the permutation for the grid size.
    let first: Vec<usize> = cache.accessors(21, 81).to_vec();
    assert_eq!(first, shuffled_accessors(21 * 81));

    // Repeated paints at the SAME (rows, cols) reuse the cached slice —
    // pointer-identical, so no per-paint regeneration (T19).
    let p1 = cache.accessors(21, 81).as_ptr();
    let p2 = cache.accessors(21, 81).as_ptr();
    assert_eq!(p1, p2, "same grid size must reuse the cached permutation");

    // A different grid size regenerates (resize).
    let resized: Vec<usize> = cache.accessors(10, 10).to_vec();
    assert_eq!(resized, shuffled_accessors(100));
    assert_eq!(resized.len(), 100);

    // Back to the original size regenerates again (cache is single-slot).
    let restored: Vec<usize> = cache.accessors(21, 81).to_vec();
    assert_eq!(restored, first);

    // The cached permutation is always a valid shuffle of the cell count.
    let mut sorted = restored;
    sorted.sort_unstable();
    assert_eq!(sorted, (0..21 * 81).collect::<Vec<_>>());
}

/// O2: the batched cell mesh must be vertex-identical to what egui's
/// tessellator emits for the same `rect_filled` shapes — `push_cell`
/// reuses the tessellator's own public path pipeline, and this test is
/// the proof (exact vertex/index equality at both scale factors; the
/// snapshot PNGs stay byte-identical end-to-end).
#[test]
fn batched_cells_are_tessellation_identical() {
    for ppp in [1.0, 1.5] {
        let ctx = egui::Context::default();
        // `Context::tessellate` reads the font atlas resolution, but
        // `set_fonts` defers atlas creation to the first pass — run an
        // empty pass first (same run_ui-then-tessellate order as
        // widget_bench) and headlessly drop its font-atlas delta.
        ctx.set_fonts(theme::font_definitions());
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        // Integer + fractional positions: pixel rounding must match too.
        let rects = [
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::splat(CELL_SIZE)),
            Rect::from_min_size(Pos2::new(6.4, 4.2), Vec2::splat(CELL_SIZE)),
            Rect::from_min_size(Pos2::new(100.25, 99.75), Vec2::splat(CELL_SIZE)),
        ];
        let color = CellState::Active.color();

        // (a) the individual `rect_filled` emission the painter used to
        // make — one per cell, merged by the tessellator into one mesh.
        let individual = ctx.tessellate(
            rects
                .iter()
                .map(|r| clipped_shape(egui::Shape::rect_filled(*r, 0.0, color)))
                .collect(),
            ppp,
        );
        // (b) the batched mesh the O2 painter emits.
        let mut mesh = epaint::Mesh::default();
        for r in &rects {
            push_cell(&mut mesh, *r, color, ppp);
        }
        let batched = ctx.tessellate(vec![clipped_shape(epaint::Shape::Mesh(mesh.into()))], ppp);

        assert_eq!(individual.len(), 1, "one merged primitive at ppp {ppp}");
        assert_eq!(batched.len(), 1);
        let (epaint::Primitive::Mesh(a), epaint::Primitive::Mesh(b)) =
            (&individual[0].primitive, &batched[0].primitive)
        else {
            panic!("expected mesh primitives");
        };
        assert_eq!(a.vertices, b.vertices, "vertex mismatch at ppp {ppp}");
        assert_eq!(a.indices, b.indices, "index mismatch at ppp {ppp}");
    }
}

fn clipped_shape(shape: epaint::Shape) -> epaint::ClippedShape {
    epaint::ClippedShape {
        clip_rect: egui::Rect::EVERYTHING,
        shape,
        transform_after_tessellation: epaint::emath::TSTransform::IDENTITY,
    }
}

/// R3 / C3 (`swap_alt1_refined`): with swap present the 276px content rect
/// splits into RAM body + crisp hairline + 16px `SWAP` sub-header + 4px air +
/// a 2-row block band with a 7px bottom margin — every tier inside the
/// content box, and the 980px-wide band still fits the full 81-column cell
/// language.
#[test]
fn swap_band_splits_content_with_two_row_band() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 276.0));
    let band = swap_band_layout(content, 4 * GIB).expect("swap present");
    // 2-row band: 2 * 12 - 4 = 20px tall, 7px of air below it.
    assert_eq!(
        band.band.height(),
        SWAP_ROWS as f32 * CELL_PITCH - CELL_SPACING
    );
    assert!((content.max.y - band.band.max.y - 7.0).abs() < 1e-3);
    // Sub-header: 16px, with the shared title-bar air between it and the
    // band (T4: the rule rides the header centre, so rule → band is
    // `TITLE_CONTENT_GAP`).
    assert_eq!(band.header.height(), 16.0);
    assert!((band.header.max.y + SWAP_GAP_BAND - band.band.min.y).abs() < 1e-3);
    assert!((band.band.min.y - band.rule_y - (framing::TITLE_CONTENT_GAP - 0.5)).abs() < 1e-3);
    // QW2a: the sub-header tag rule rides through the header band's
    // vertical centre (the shared framing grammar — text centred on the
    // rule), not along its top edge.
    assert_eq!(band.rule_y, band.header.center().y.round() + 0.5);
    // The RAM body spans the reserved header band down to the tier air,
    // stopping a full SWAP_AIR_TOP above the sub-header band top.
    assert_eq!(band.ram_body.min.y, HEADER_HEIGHT);
    assert_eq!(
        band.ram_body.max.y,
        band.header.min.y.round() - SWAP_AIR_TOP
    );
    assert!(band.ram_body.max.y < band.rule_y);
    // Nothing escapes the content box.
    assert!(content.contains_rect(band.header) && content.contains_rect(band.band));
    // Grid math: 980px fits 81 columns; a 25%-used 2×81 band paints 41 white.
    let columns = (band.band.width() / CELL_PITCH).floor() as usize;
    assert_eq!(columns, 81);
    let states = cell_states(SWAP_ROWS * columns, 25, 100);
    assert_eq!(
        states.iter().filter(|s| **s == CellState::Active).count(),
        41
    );
}

/// T4: the title-bar rhythm — the RAM grid body starts exactly
/// [`framing::TITLE_CONTENT_GAP`] below the panel's top tag rule (the §4.2
/// content inset plus the reserved band sum to the shared gap), replacing
/// the old 20px R2 reserve that left the MEMORY gap nearly triple the SWAP
/// one.
#[test]
fn ram_grid_starts_on_the_shared_title_gap() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 300.0));
    let content = content_rect(rect);
    assert_eq!(content.min.y + HEADER_HEIGHT, framing::TITLE_CONTENT_GAP);
    // The reserved band is a sane positive remainder of the shared gap after
    // the §4.2 content inset (const-time contract).
    const {
        assert!(HEADER_HEIGHT < framing::TITLE_CONTENT_GAP);
        assert!(HEADER_HEIGHT >= 0.0);
    };
}

/// R3: zero swap omits the band gracefully (the RAM matrix keeps the full
/// height), and a content rect too short to reserve the band without
/// starving the RAM matrix degrades the same way.
#[test]
fn zero_swap_or_tiny_content_omits_the_band() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 276.0));
    assert!(swap_band_layout(content, 0).is_none(), "no swap, no band");
    // 20px header + 20px band + margins leave under one cell pitch of RAM.
    let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 40.0));
    assert!(
        swap_band_layout(tiny, 4 * GIB).is_none(),
        "starved RAM wins"
    );
}
