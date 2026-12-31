//! FU5 unit tests: the shared cell model (sized children, subdivision
//! branch, boundary footnote), the pure sunburst polar math (geom, hit-test,
//! tessellation), the FU3 depth wiring, the FUP1→Q8 sliver rollup + mesh
//! containment, the treemap flatten/re-rank + area conservation, the
//! tooltip grammar and the painted interaction parity (click-to-drill +
//! cursor) through the two-pass click harness. The Q8 `"OTHER"` rollup and
//! the FI3c treemap direct-files merge have their own sibling files
//! ([`super::sunburst_other_tests`], [`super::treemap_tests`]).

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use ott_core::FileNode;

use crate::widgets::{
    file_usage::{viz, FileUsageState, ScanState, VizMode},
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
    // FUP1: the sunburst owns the full body rect (no legend zone).
    let g = viz::sunburst::geom(body(), 2);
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

/// The tooltip readout follows the ledger grammar (name + GB + count
/// meta — FUP3: `files`/`dirs` spelled out).
#[test]
fn tooltip_lines_follow_the_ledger_grammar() {
    let state = FileUsageState::mock_completed();
    let lines = viz::tooltip_lines(&state, IDX_PROJECTS);
    assert_eq!(lines[0], "PROJECTS");
    assert_eq!(lines[1], "52.3 GB · 4,812 files · 311 dirs");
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

/// FU4 + FI3c: depth 2 nests every container that clears the micro-sliver
/// guard — Projects with its 3 dir kids, and the loose-story dirs (Videos
/// 8 files + tail, .cache/misc/Pictures tails, Downloads 5 files + tail)
/// with their merged loose tiles; every kid stays contained under the
/// header strip. Music's 77×34 tile fails the 34px body guard — it stays
/// flat. Depth 1 stays flat.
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
    // FI3c: Projects + the five guard-clearing loose-story containers
    // (size-descending; Music stays flat).
    assert_eq!(nested.len(), 6, "Projects + the loose-story containers");
    assert_eq!(nested[0].1.children.len(), 3, "Projects: dir kids only");
    assert_eq!(nested[0].1.value, flat[0].bytes as f64);
    assert_eq!(nested[1].1.children.len(), 9, "Videos: 8 files + tail");
    assert_eq!(nested[4].1.children.len(), 6, "Downloads: 5 files + tail");
    for (tile, _) in &nested {
        for k in &tile.kids {
            assert!(tile.rect.contains(k.rect), "kid escapes its container");
            assert!(
                k.rect.y >= tile.rect.y + viz::treemap::HEADER_H as f64 - 1e-9,
                "kid sits above the header strip"
            );
        }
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
    // FUP1: the sunburst owns the full body rect (no legend zone).
    let g = viz::sunburst::geom(body, 2);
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
/// the tree depth (the §9 mock bottoms out at ring 2: the Projects
/// kids' count-0 tails); every band rides its sqrt-depth boundary and
/// deeper arcs stay inside their parent ring's arc. FI3b: ring 1 also
/// carries the leaf dirs' loose-file ledger + tail wedges (never
/// unrolled — files are leaves).
#[test]
fn sunburst_depth_wiring_tiles_the_tree() {
    let state = FileUsageState::mock_completed();
    // Depth 5 on the mock tree: the rings stop where the loose tree ends.
    let g5 = viz::sunburst::geom(body(), 5);
    assert_eq!(g5.radii.len(), 6, "five rings carry six boundaries");
    let paints = viz::sunburst::allocate(&state, &g5, 5);
    let ring0: Vec<_> = paints.iter().filter(|p| p.ring == 0).collect();
    let ring1: Vec<_> = paints.iter().filter(|p| p.ring == 1).collect();
    assert_eq!(ring0.len(), 7, "the mock's sized children tile ring 0");
    // Ring 1 = Projects' 3 dir kids + the leaf dirs' loose stories:
    // Videos 8 files + tail, .cache/misc/Pictures/Music tails, Downloads
    // 4 kept files + ONE rollup (the sub-1.5° godot + tail fold).
    assert_eq!(ring1.len(), 21, "dir kids + loose-file/tail wedges");
    // Ring 2 = the Projects kids' count-0 tails (their whole self_bytes
    // ride the tail — the FI2 scripted-counts rule).
    let ring2: Vec<_> = paints.iter().filter(|p| p.ring == 2).collect();
    assert_eq!(ring2.len(), 3, "models/datasets/over-the-top tails");
    assert!(
        paints.iter().all(|p| p.ring <= 2),
        "the sized tree + loose files end at ring 2"
    );
    // The bands ride the sqrt-depth boundaries.
    for p in &paints {
        assert_eq!(p.inner, g5.radii[p.ring] as f64);
        assert_eq!(p.outer, g5.radii[p.ring + 1] as f64);
    }
    // Every arc sits inside its PARENT ring's arc; the θ telescope sums
    // to within float rounding, so a tiny epsilon.
    for p in &paints {
        if p.ring == 0 {
            continue;
        }
        assert!(
            paints.iter().any(|q| {
                q.ring + 1 == p.ring && p.start >= q.start - 1e-9 && p.end <= q.end + 1e-9
            }),
            "ring-{} arc [{}, {}) escaped its parent arc",
            p.ring,
            p.start,
            p.end
        );
    }
    // Depth 1 collapses to the bare ring 0.
    let g1 = viz::sunburst::geom(body(), 1);
    let paints1 = viz::sunburst::allocate(&state, &g1, 1);
    assert_eq!(paints1.len(), 7);
    assert!(paints1.iter().all(|p| p.ring == 0));
}

/// FUP1→Q8: a deep telescoped arc under the rollup gate (here ~0.6 px of
/// own-edge arc: the solver floors a 0.001 GB kid at 0.03 rad inside its
/// 0.57-rad parent wedge, scaled to screen) never draws its own wedge and
/// its subtree never unrolls — the sliver's exact bytes ride its ring's
/// ONE `"OTHER"` aggregate instead, while the wide siblings tile every
/// ring.
#[test]
fn allocate_folds_subpixel_slivers_into_the_other_rollup() {
    const GB: f64 = 1_000_000_000.0;
    let node = |parent: u32, name: &str, size: f64| FileNode {
        parent,
        name: name.to_owned(),
        size_bytes: size as u64,
        self_bytes: size as u64,
        file_count: 1,
        dir_count: 1,
        skipped: 0,
        flags: ott_core::NodeFlags::empty(),
        direct_files: Vec::new(),
        other_files_bytes: 0,
        other_files_count: 0,
    };
    let nodes = vec![
        node(u32::MAX, "root", 0.0),   // 0: the drill root
        node(0, "a", 90.0 * GB),       // 1: ring-0 wedge 5.71 rad
        node(0, "b", 9.0 * GB),        // 2: ring-0 wedge 0.57 rad
        node(2, "b1", 8.999 * GB),     // 3: ring-1, 146 px wide
        node(2, "b2", 0.001 * GB),     // 4: ring-1 sliver (~0.7 px)
        node(4, "b2kid", 0.0005 * GB), // 5: under the sliver
        node(3, "b1kid", 4.0 * GB),    // 6: ring-2 under a wide arc
    ];
    let state = FileUsageState::from_arena("~", nodes, vec![], None, ScanState::Completed);
    let g = viz::sunburst::geom(body(), 3);
    let paints = viz::sunburst::allocate(&state, &g, 3);
    let ids: Vec<u32> = paints.iter().map(|p| p.idx).collect();
    assert!(
        ids.contains(&1) && ids.contains(&2) && ids.contains(&3) && ids.contains(&6),
        "the wide arcs tile every ring: {ids:?}"
    );
    assert!(
        !ids.contains(&4),
        "the 0.6 px sliver never draws its own wedge: {ids:?}"
    );
    assert!(
        !ids.contains(&5),
        "the sliver's subtree never unrolls: {ids:?}"
    );
    let other = paints
        .iter()
        .find(|p| p.aggregate.is_some())
        .expect("the sliver rolls into ONE OTHER wedge");
    assert_eq!(other.idx, viz::sunburst::OTHER_IDX);
    assert_eq!(other.ring, 1);
    let agg = other.aggregate.as_ref().expect("checked above");
    assert_eq!(agg.members, 1);
    assert_eq!(agg.bytes, 1_000_000, "0.001 GB, exact");
    assert_eq!(agg.total, 9_000_000_000, "8.999 + 0.001 GB");
}

/// FUP1: `ring_mesh` drops sub-pixel NON-aggregate slivers (a 0.0001-rad
/// arc ≈ 0.03 px contributes zero vertices) and every remaining vertex is
/// finite and strictly inside `outer + 1.0 px` of the center — the mesh can
/// never spike off-screen the way the old `convex_polygon` feathering did.
/// (The Q8 aggregate exemption has its own pin in
/// [`super::sunburst_other_tests`].)
#[test]
fn ring_mesh_skips_slivers_and_stays_inside_the_disc() {
    let g = viz::sunburst::geom(body(), 2);
    let state = FileUsageState::mock_completed();
    let paints = viz::sunburst::allocate(&state, &g, 2);
    let sliver = viz::sunburst::Paint {
        idx: 99,
        fill: Color32::WHITE,
        ring: 1,
        inner: g.radii[1] as f64,
        outer: g.radii[2] as f64,
        start: 0.5,
        end: 0.5 + 0.0001,
        aggregate: None,
        loose: None,
    };
    let mut with_sliver = paints.clone();
    with_sliver.push(sliver);
    let mesh = viz::sunburst::ring_mesh(&g, &with_sliver);
    let plain = viz::sunburst::ring_mesh(&g, &paints);
    assert!(
        !mesh.is_empty(),
        "the mock arcs still mesh after the sliver drop"
    );
    assert_eq!(
        mesh.vertices.len(),
        plain.vertices.len(),
        "the sliver contributed no vertices"
    );
    assert_eq!(
        mesh.indices.len(),
        6 * paints.iter().map(|q| q.segs()).sum::<usize>(),
        "every kept quad rides the [i0, o0, o1, i0, o1, i1] triangle pair"
    );
    for v in &mesh.vertices {
        assert!(v.pos.is_finite(), "finite vertex {:?}", v.pos);
        let d = (v.pos - g.center).length();
        assert!(
            d <= g.outer + 1.0,
            "vertex escapes the disc by {:.1} px",
            d - g.outer
        );
    }
}
