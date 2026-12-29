//! FU5 unit tests: the shared cell model (sized children, subdivision
//! branch, boundary footnote), the pure sunburst polar math (geom, hit-test,
//! tessellation), the FU3 depth wiring + wrapped-legend containment, the
//! treemap flatten/re-rank + area conservation, the tooltip grammar and the
//! painted interaction parity (click-to-drill + cursor) through the
//! two-pass click harness.

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::widgets::{
    file_usage::{viz, FileUsageState, VizMode},
    testutil::{click_at, cursor_icon_at},
};

/// The FU1 config depths for the paint tests.
fn depths(sunburst: usize, treemap: usize) -> viz::VizDepths {
    viz::VizDepths { sunburst, treemap }
}

const IDX_PROJECTS: u32 = 1;
const IDX_MODELS: u32 = 2;

/// A 640×540 viz body (the r2 left column proportion).
fn body() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 540.0))
}

/// The mock splits into sized kids + the Projects subdivision + the
/// boundary stub; ranks stay size-descending within each group.
#[test]
fn data_splits_kids_sub_and_boundaries() {
    let state = FileUsageState::mock_completed();
    let d = viz::data(&state);
    let kids: Vec<&str> = d.kids.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        kids,
        vec![
            "Projects",
            "Videos",
            ".cache",
            "misc",
            "Downloads",
            "Pictures",
            "Music"
        ]
    );
    assert_eq!(d.boundaries, vec!["/MNT/NAS".to_owned()]);
    let sub = d.sub.as_ref().expect("Projects owns sized kids");
    assert_eq!(sub.idx, IDX_PROJECTS);
    let sub_kids: Vec<&str> = sub.kids.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(sub_kids, vec!["models", "datasets", "over-the-top"]);
    assert!(d.kids.windows(2).all(|w| w[0].bytes >= w[1].bytes));
    assert!(sub.kids.windows(2).all(|w| w[0].bytes >= w[1].bytes));
    assert_eq!(d.kids[0].rank, 0);
    assert_eq!(sub.kids[0].rank, 0);
}

/// Deep drill parity: the ancestor chain lands on the stack exactly like
/// nested breadcrumb jumps; non-descendants are refused.
#[test]
fn drill_into_deep_pushes_the_ancestor_chain() {
    let mut state = FileUsageState::mock_completed();
    state.drill_into_deep(IDX_MODELS);
    assert_eq!(state.drill(), &[IDX_PROJECTS, IDX_MODELS][..]);
    assert_eq!(state.current(), IDX_MODELS);
    assert_eq!(state.path(IDX_MODELS), "~/Projects/models");
    let mut direct = FileUsageState::mock_completed();
    direct.drill_into_deep(IDX_PROJECTS);
    assert_eq!(direct.drill(), &[IDX_PROJECTS][..]);
    let mut root = FileUsageState::mock_completed();
    root.drill_into_deep(0);
    assert!(root.drill().is_empty());
    let mut twice = FileUsageState::mock_completed();
    twice.drill_into_deep(IDX_MODELS);
    twice.drill_into_deep(0);
    assert_eq!(twice.drill().len(), 2);
}

/// The sunburst polar math: ring-0/ring-1 hit-test maps points to cells,
/// hole + outside are dead air, and the tessellation matches the step
/// clamp.
#[test]
fn sunburst_polar_hit_maps_points_to_cells() {
    let plot = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(
            body().width(),
            body().height() - viz::sunburst::legend_height(1),
        ),
    );
    let g = viz::sunburst::geom(plot, 2);
    let state = FileUsageState::mock_completed();
    let paints = viz::sunburst::allocate(&state, &g, 2);
    // Ring 0, mid-band, ~17° clockwise from 12: inside the first arc
    // (Projects, size-desc from 12 o'clock).
    let p = viz::sunburst::point_at(&g, ((g.hole + g.radii[1]) / 2.0) as f64, 0.3);
    assert_eq!(
        viz::sunburst::hit_at(&g, p, &paints).map(|h| h.idx),
        Some(IDX_PROJECTS)
    );
    // The hole and the space outside are dead air.
    assert!(viz::sunburst::hit_at(&g, g.center, &paints).is_none());
    let out = viz::sunburst::point_at(&g, g.outer as f64 + 20.0, 0.3);
    assert!(viz::sunburst::hit_at(&g, out, &paints).is_none());
    // Ring 1: the largest subdivision kid answers inside its parent arc.
    let q = paints
        .iter()
        .find(|q| q.ring == 1)
        .expect("ring 1 allocated");
    let mid = (q.start + q.end) / 2.0;
    let r = (q.inner + q.outer) / 2.0;
    let p1 = viz::sunburst::point_at(&g, r, mid);
    assert_eq!(
        viz::sunburst::hit_at(&g, p1, &paints).map(|h| h.idx),
        Some(IDX_MODELS)
    );
    // Tessellation: segment count honours the step + clamp.
    for q in &paints {
        let quads = viz::sunburst::sector_quads(&g, q);
        assert_eq!(
            quads.len(),
            (((q.end - q.start) / viz::sunburst::ARC_STEP).ceil() as usize)
                .clamp(2, viz::sunburst::MAX_SEGS)
        );
    }
}

/// QW8b/M5: the treemap tiles the child-level taxonomy — the same nodes the
/// ledger lists and the sunburst's ring 0 tiles — re-ranked globally
/// size-descending with the total size conserved; the subdivision branch is
/// never flattened in (one breadcrumb, one taxonomy).
#[test]
fn treemap_tiles_the_child_level_taxonomy() {
    let state = FileUsageState::mock_completed();
    let d = viz::data(&state);
    let (flat, ranks) = viz::treemap::draw_cells(&d);
    assert_eq!(flat.len(), d.kids.len());
    assert!(flat.iter().any(|c| c.idx == IDX_PROJECTS));
    assert!(!flat.iter().any(|c| c.idx == IDX_MODELS));
    let pos0 = ranks.iter().position(|&r| r == 0).unwrap();
    assert_eq!(flat[pos0].idx, IDX_PROJECTS); // the largest child leads
    let sum: u64 = flat.iter().map(|c| c.bytes).sum();
    let kids_sum: u64 = d.kids.iter().map(|c| c.bytes).sum();
    assert_eq!(sum, kids_sum);
    let mut order: Vec<usize> = (0..flat.len()).collect();
    order.sort_by_key(|&i| ranks[i]);
    assert!(order
        .windows(2)
        .all(|w| flat[w[0]].bytes >= flat[w[1]].bytes));
}

/// The tooltip readout follows the ledger grammar (name + GB + count meta).
#[test]
fn tooltip_lines_follow_the_ledger_grammar() {
    let state = FileUsageState::mock_completed();
    let lines = viz::tooltip_lines(&state, IDX_PROJECTS);
    assert_eq!(lines[0], "PROJECTS");
    assert_eq!(lines[1], "52.3 GB · 4,812 F · 311 D");
}

/// Painted parity: the container's title strip drills the container, a
/// nested kid drills itself, and hover claims the pointing hand.
#[test]
fn treemap_cell_click_drills_in_parity() {
    let body = body();
    // QW8b/M5: the top-left strip is the largest *child* (Projects); at
    // depth 2 its BG header band (y ≈ 3–19) is the container's drill.
    let mut state = FileUsageState::mock_completed();
    state.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, Pos2::new(40.0, 10.0), |ui| {
        viz::paint(ui, body, &mut state, depths(5, 2))
    });
    assert_eq!(state.current(), IDX_PROJECTS);
    // A nested kid below the header drills itself (models owns the top of
    // the Projects body).
    let mut deep = FileUsageState::mock_completed();
    deep.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, Pos2::new(40.0, 200.0), |ui| {
        viz::paint(ui, body, &mut deep, depths(5, 2))
    });
    assert_eq!(deep.current(), IDX_MODELS);
    let cursor = cursor_icon_at(body, Pos2::new(40.0, 200.0), |ui| {
        let mut st = FileUsageState::mock_completed();
        st.select_mode(Some(VizMode::Treemap.index()));
        viz::paint(ui, body, &mut st, depths(5, 2));
    });
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
}

/// FU4: depth 2 nests the subdivision branch — the §9 mock's only
/// kid-with-kids (Projects) carries its kids inside a body below the
/// header strip, contained and index-aligned; depth 1 stays flat.
#[test]
fn treemap_depth_two_nests_the_subdivision_branch() {
    let state = FileUsageState::mock_completed();
    let d = viz::data(&state);
    let (flat, _) = viz::treemap::draw_cells(&d);
    let field = ott_core::Rect {
        x: 0.0,
        y: 0.0,
        w: 636.0,
        h: 518.0,
    };
    let groups = viz::treemap_tree::to_groups(&viz::treemap_tree::build_tree(&state, &flat, 2));
    let tiles = ott_core::nested_treemap(
        &groups,
        field,
        viz::treemap_tree::nested_opts(),
        viz::treemap::GAP,
        2,
    );
    let nested: Vec<_> = tiles
        .iter()
        .zip(&groups)
        .filter(|(t, _)| !t.kids.is_empty())
        .collect();
    assert_eq!(nested.len(), 1, "only Projects owns sized kids");
    assert_eq!(nested[0].1.children.len(), 3);
    assert_eq!(nested[0].1.value, flat[0].bytes as f64);
    for k in &nested[0].0.kids {
        assert!(
            nested[0].0.rect.contains(k.rect),
            "kid escapes its container"
        );
        assert!(
            k.rect.y >= nested[0].0.rect.y + viz::treemap::HEADER_H as f64 - 1e-9,
            "kid sits above the header strip"
        );
    }
    let flat_tiles = ott_core::nested_treemap(
        &groups,
        field,
        viz::treemap_tree::nested_opts(),
        viz::treemap::GAP,
        1,
    );
    assert!(
        flat_tiles.iter().all(|t| t.kids.is_empty()),
        "depth 1 stays flat"
    );
}

/// Painted parity: a sunburst arc click drills into the arc's cell.
#[test]
fn sunburst_arc_click_drills_in_parity() {
    let body = body();
    let plot = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(
            body.width(),
            body.height() - viz::sunburst::legend_height(1),
        ),
    );
    let g = viz::sunburst::geom(plot, 2);
    let state = FileUsageState::mock_completed();
    let paints = viz::sunburst::allocate(&state, &g, 2);
    let q = &paints[0]; // ring-0 first arc = Projects
    let p = viz::sunburst::point_at(&g, (q.inner + q.outer) / 2.0, (q.start + q.end) / 2.0);
    let mut st = FileUsageState::mock_completed();
    click_at(body, p, |ui| viz::paint(ui, body, &mut st, depths(2, 2)));
    assert_eq!(st.current(), IDX_PROJECTS);
}

/// The degenerate body paints the no-data note without panicking in either
/// mode (scanning before the first DirFinished).
#[test]
fn empty_state_paints_the_no_data_note() {
    let body = body();
    let mut st = FileUsageState::new("~");
    click_at(body, Pos2::new(150.0, 150.0), |ui| {
        viz::paint(ui, body, &mut st, depths(5, 5))
    });
    assert!(st.drill().is_empty());
    st.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, Pos2::new(150.0, 150.0), |ui| {
        viz::paint(ui, body, &mut st, depths(5, 5))
    });
}

/// FU3: the depth wiring — `allocate` emits rings hub-outward capped by
/// the sized tree depth (the §9 mock bottoms out at ring 1); every band
/// rides its sqrt-depth boundary and deeper arcs stay inside their
/// parent's ring-0 arc.
#[test]
fn sunburst_depth_wiring_tiles_the_tree() {
    let state = FileUsageState::mock_completed();
    // Depth 5 on the mock tree: the rings stop where the sized tree ends.
    let g5 = viz::sunburst::geom(body(), 5);
    assert_eq!(g5.radii.len(), 6, "five rings carry six boundaries");
    let paints = viz::sunburst::allocate(&state, &g5, 5);
    let ring0: Vec<_> = paints.iter().filter(|p| p.ring == 0).collect();
    let ring1: Vec<_> = paints.iter().filter(|p| p.ring == 1).collect();
    assert_eq!(ring0.len(), 7, "the mock's sized children tile ring 0");
    assert_eq!(ring1.len(), 3, "Projects' sized kids tile ring 1");
    assert!(
        paints.iter().all(|p| p.ring <= 1),
        "the sized tree ends at ring 1"
    );
    // The bands ride the sqrt-depth boundaries.
    for p in &paints {
        assert_eq!(p.inner, g5.radii[p.ring] as f64);
        assert_eq!(p.outer, g5.radii[p.ring + 1] as f64);
    }
    // Every ring-1 arc sits inside its ring-0 parent's arc (Projects
    // leads); the θ telescope sums to within float rounding, so the
    // containment check rides a tiny epsilon.
    let projects = ring0[0];
    for p in &ring1 {
        assert!(
            p.start >= projects.start - 1e-9 && p.end <= projects.end + 1e-9,
            "ring-1 arc [{}, {}) escaped the parent arc [{}, {})",
            p.start,
            p.end,
            projects.start,
            projects.end
        );
    }
    // Depth 1 collapses to the bare ring 0.
    let g1 = viz::sunburst::geom(body(), 1);
    let paints1 = viz::sunburst::allocate(&state, &g1, 1);
    assert_eq!(paints1.len(), 7);
    assert!(paints1.iter().all(|p| p.ring == 0));
}

/// FU3: the wrapped legend — entries wrap into rows that fit the pane
/// width (every row inside the side padding, nothing dropped when the
/// pane is wide), and the row cap drops the overflow honestly on a
/// narrow pane.
#[test]
fn legend_wraps_inside_the_pane_and_caps_honestly() {
    let state = FileUsageState::mock_completed();
    let data = viz::data(&state);
    let body = body();
    let avail = body.width() - 2.0 * viz::sunburst::LEGEND_PAD_X;
    // Wide pane: all 7 entries kept, rows within the cap + padding.
    let mut wide = Vec::new();
    click_at(body, Pos2::new(4.0, 4.0), |ui| {
        wide = viz::sunburst::legend_layout(ui, body.width(), &data);
    });
    assert!(!wide.is_empty());
    assert!(wide.len() <= viz::sunburst::LEGEND_MAX_ROWS);
    assert!(wide.iter().all(|r| r.total <= avail));
    let kept: usize = wide.iter().map(|r| r.items.len()).sum();
    assert_eq!(kept, data.kids.len(), "a wide pane drops nothing");
    // Narrow pane: one entry per row, capped — the overflow drops.
    let mut narrow = Vec::new();
    click_at(body, Pos2::new(4.0, 4.0), |ui| {
        narrow = viz::sunburst::legend_layout(ui, 150.0, &data);
    });
    assert_eq!(narrow.len(), viz::sunburst::LEGEND_MAX_ROWS);
    assert!(narrow
        .iter()
        .all(|r| r.total <= 150.0 - 2.0 * viz::sunburst::LEGEND_PAD_X));
    let kept: usize = narrow.iter().map(|r| r.items.len()).sum();
    assert!(kept < data.kids.len(), "the row cap drops overflow");
}
