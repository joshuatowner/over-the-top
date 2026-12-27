//! FU5 unit tests: the shared cell model (sized children, subdivision
//! branch, boundary footnote), the pure sunburst polar math (geom, hit-test,
//! tessellation), the treemap flatten/re-rank + area conservation, the
//! tooltip grammar and the painted interaction parity (click-to-drill +
//! cursor) through the two-pass click harness.

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::widgets::{
    file_usage::{viz, FileUsageState, VizMode},
    testutil::{click_at, cursor_icon_at},
};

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
        Vec2::new(body().width(), body().height() - viz::sunburst::LEGEND_H),
    );
    let g = viz::sunburst::geom(plot);
    let state = FileUsageState::mock_completed();
    let paints = viz::sunburst::allocate(&viz::data(&state), &g);
    // Ring 0, mid-band, ~17° clockwise from 12: inside the first arc
    // (Projects, size-desc from 12 o'clock).
    let p = viz::sunburst::point_at(&g, (g.hole + g.r1) as f64 / 2.0, 0.3);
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
        .find(|q| q.inner == g.r1 as f64)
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

/// Painted parity: a treemap cell click drills into the cell (the largest
/// block owns the top-left strip), and hover claims the pointing hand.
#[test]
fn treemap_cell_click_drills_in_parity() {
    let body = body();
    let mut state = FileUsageState::mock_completed();
    state.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, Pos2::new(40.0, 200.0), |ui| {
        viz::paint(ui, body, &mut state)
    });
    // QW8b/M5: the top-left strip is now the largest *child* (Projects),
    // the taxonomy the ledger and sunburst ring 0 share.
    assert_eq!(state.current(), IDX_PROJECTS);
    let cursor = cursor_icon_at(body, Pos2::new(40.0, 200.0), |ui| {
        let mut st = FileUsageState::mock_completed();
        st.select_mode(Some(VizMode::Treemap.index()));
        viz::paint(ui, body, &mut st);
    });
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
}

/// Painted parity: a sunburst arc click drills into the arc's cell.
#[test]
fn sunburst_arc_click_drills_in_parity() {
    let body = body();
    let plot = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(body.width(), body.height() - viz::sunburst::LEGEND_H),
    );
    let g = viz::sunburst::geom(plot);
    let state = FileUsageState::mock_completed();
    let paints = viz::sunburst::allocate(&viz::data(&state), &g);
    let q = &paints[0]; // ring-0 first arc = Projects
    let p = viz::sunburst::point_at(&g, (q.inner + q.outer) / 2.0, (q.start + q.end) / 2.0);
    let mut st = FileUsageState::mock_completed();
    click_at(body, p, |ui| viz::paint(ui, body, &mut st));
    assert_eq!(st.current(), IDX_PROJECTS);
}

/// The degenerate body paints the no-data note without panicking in either
/// mode (scanning before the first DirFinished).
#[test]
fn empty_state_paints_the_no_data_note() {
    let body = body();
    let mut st = FileUsageState::new("~");
    click_at(body, Pos2::new(150.0, 150.0), |ui| {
        viz::paint(ui, body, &mut st)
    });
    assert!(st.drill().is_empty());
    st.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, Pos2::new(150.0, 150.0), |ui| {
        viz::paint(ui, body, &mut st)
    });
}
