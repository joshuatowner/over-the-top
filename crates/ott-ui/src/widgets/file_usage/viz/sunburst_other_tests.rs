//! Q8 unit tests: the sunburst `"OTHER"` aggregate wedge — every thin
//! sibling of a parent ring (sub-4px own-edge arc or sub-1.5° span)
//! collapses into ONE muted-gray, read-only, area-honest rollup closing
//! that parent's span, with zero sub-4px comb slivers among the individual
//! slices, the exact summed angle/bytes pinned, the crisp tooltip grammar
//! verified, and the rollup exempt from the mesh's sub-pixel drop.

use std::f64::consts::TAU;

use eframe::egui::{Pos2, Rect, Vec2};

use ott_core::FileNode;

use crate::widgets::{
    file_usage::{viz, FileUsageState, ScanState},
    testutil::click_at,
};

/// The FU1 config depths for the paint tests.
fn depths(sunburst: usize, treemap: usize) -> viz::VizDepths {
    viz::VizDepths { sunburst, treemap }
}

/// A 640×540 viz body (the r2 left-column proportion, as `viz::tests`).
fn body() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 540.0))
}

/// One arena node helper (mirrors `viz::tests`' sliver fixture).
fn node(parent: u32, name: &str, size: f64) -> FileNode {
    FileNode {
        parent,
        name: name.to_owned(),
        size_bytes: size as u64,
        self_bytes: size as u64,
        file_count: 1,
        dir_count: 1,
        skipped: 0,
        flags: ott_core::NodeFlags::empty(),
    }
}

/// The Q8 fixture: `b` (8.9 GB) keeps one wide kid `b1` (8.5 GB — which
/// owns `b1kid` at ring 2) plus eight 0.05 GB siblings that telescope to
/// ~0.69 px / 0.18° each — every one rolls into ONE `"OTHER"` wedge.
/// `t1kid` sits under a TINY sibling and must never unroll. All sizes are
/// f64-exact (8.9 + 8.5 + 8×0.05 GB), so the byte pins are exact.
fn q8_state() -> FileUsageState {
    const GB: f64 = 1_000_000_000.0;
    let mut nodes = vec![
        node(u32::MAX, "root", 0.0), // 0: the drill root
        node(0, "a", 90.0 * GB),     // 1: ring-0 wedge ~5.72 rad
        node(0, "b", 8.9 * GB),      // 2: ring-0 wedge ~0.57 rad
        node(2, "b1", 8.5 * GB),     // 3: ring-1 kept (~31°)
        node(3, "b1kid", 4.0 * GB),  // 4: ring-2 under the kept sibling
    ];
    for t in 1..=8 {
        nodes.push(node(2, &format!("t{t}"), 0.05 * GB)); // 5..=12: ring-1 tinies
    }
    nodes.push(node(5, "t1kid", 0.001 * GB)); // 13: under a TINY sibling
    FileUsageState::from_arena("~", nodes, vec![], None, ScanState::Completed)
}

/// The ring-1 sibling values of the fixture (size-descending, as `walk`
/// sees them): `b1` + the eight tinies.
fn ring1_vals() -> Vec<f64> {
    let mut vals = vec![8.5e9];
    vals.extend(std::iter::repeat_n(0.05e9, 8));
    vals
}

/// Q8: the eight thin siblings collapse into ONE `"OTHER"` wedge — exact
/// summed angle (the solver's own spans, scaled like `walk` does), exact
/// summed bytes, the angle-faithful ring total and the muted-gray fill.
#[test]
fn tiny_siblings_collapse_into_one_area_honest_other_wedge() {
    let state = q8_state();
    let g = viz::sunburst::geom(body(), 3);
    let paints = viz::sunburst::allocate(&state, &g, 3);
    let b1 = paints
        .iter()
        .find(|p| p.idx == 3)
        .copied()
        .expect("b1 keeps");
    let others: Vec<_> = paints.iter().filter(|p| p.aggregate.is_some()).collect();
    assert_eq!(others.len(), 1, "ONE rollup per parent, not per sibling");
    let other = *others[0];
    assert_eq!(other.idx, viz::sunburst::OTHER_IDX);
    assert_eq!(other.ring, b1.ring);
    assert_eq!(other.fill, viz::palette::OTHER_FILL);
    assert_eq!(other.inner, g.radii[other.ring] as f64);
    assert_eq!(other.outer, g.radii[other.ring + 1] as f64);
    let agg = other.aggregate.as_ref().expect("checked above");
    assert_eq!(agg.members, 8);
    assert_eq!(agg.bytes, 400_000_000, "8 × 0.05 GB, exact");
    assert_eq!(agg.total, 8_900_000_000, "the ring's whole sized coverage");
    // The EXACT summed angle: the solver's tiny spans, scaled like `walk`.
    let b = paints
        .iter()
        .find(|p| p.idx == 2)
        .copied()
        .expect("b allocates");
    let spans = ott_core::sunburst_spans(&ring1_vals(), viz::sunburst::MIN_ARC);
    let tiny_sum: f64 = spans[1..].iter().map(|a| a.end - a.start).sum();
    let b_span = b.end - b.start;
    assert!(
        ((other.end - other.start) - tiny_sum / TAU * b_span).abs() < 1e-12,
        "the rollup carries the exact summed angle of the grouped siblings"
    );
    // Area-honest in bytes too: kept + rollup == the ring's sibling total.
    assert_eq!(
        state.node(3).map(|n| n.size_bytes).unwrap_or(0) + agg.bytes,
        state.node(2).map(|n| n.size_bytes).unwrap_or(0)
    );
}

/// Q8: the rollup closes its parent's span at the tail (right after the
/// last kept wedge) and never unrolls — the tiny sibling's subtree stays
/// rolled up, and no deeper arc lives inside the rollup's wedge.
#[test]
fn the_other_rollup_closes_its_parent_span_and_never_unrolls() {
    let state = q8_state();
    let g = viz::sunburst::geom(body(), 3);
    let paints = viz::sunburst::allocate(&state, &g, 3);
    let b = paints
        .iter()
        .find(|p| p.idx == 2)
        .copied()
        .expect("b allocates");
    let b1 = paints
        .iter()
        .find(|p| p.idx == 3)
        .copied()
        .expect("b1 keeps");
    let other = *paints
        .iter()
        .find(|p| p.aggregate.is_some())
        .expect("the rollup allocates");
    assert!(
        (other.start - b1.end).abs() < 1e-9,
        "sits at the span's tail"
    );
    assert!((other.end - b.end).abs() < 1e-9, "closes the parent's span");
    let ids: Vec<u32> = paints.iter().map(|p| p.idx).collect();
    assert!(
        !ids.contains(&13),
        "the tiny sibling's subtree stays rolled"
    );
    assert!(
        !paints.iter().any(|p| p.ring > other.ring
            && p.start >= other.start - 1e-9
            && p.end <= other.end + 1e-9),
        "no sub-ring unrolls under the rollup"
    );
}

/// Q8: among the INDIVIDUAL slices nothing is a sub-4px/sub-1.5° comb
/// sliver any more (the gate holds by construction at every ring), and
/// healthy data — the §9 mock, where every sibling is wide — draws no
/// rollup at all.
#[test]
fn no_individual_slice_is_a_sub_4px_comb_sliver() {
    let state = q8_state();
    let g = viz::sunburst::geom(body(), 3);
    let paints = viz::sunburst::allocate(&state, &g, 3);
    for p in paints.iter().filter(|p| p.aggregate.is_none()) {
        let own = g.radii[p.ring + 1] as f64;
        assert!(
            (p.end - p.start) * own >= viz::sunburst::OTHER_MIN_PX,
            "idx {} draws a {:.2} px comb sliver",
            p.idx,
            (p.end - p.start) * own
        );
        assert!(
            p.end - p.start >= viz::sunburst::OTHER_MIN_RAD,
            "idx {} draws a sub-1.5° sliver",
            p.idx
        );
    }
    let mock = FileUsageState::mock_completed();
    let gm = viz::sunburst::geom(body(), 2);
    assert!(
        viz::sunburst::allocate(&mock, &gm, 2)
            .iter()
            .all(|p| p.aggregate.is_none()),
        "the healthy §9 mock draws no rollup"
    );
}

/// Q8: the rollup's read-only contract — the crisp tooltip grammar
/// (`OTHER · <N> items` over `<X.X> GB · <P.P>%`), the hover-line branch
/// (rollup vs ledger-grammar cell), and a painted click that never drills.
#[test]
fn other_wedge_is_read_only_with_the_crisp_tooltip_grammar() {
    let state = q8_state();
    let g = viz::sunburst::geom(body(), 3);
    let paints = viz::sunburst::allocate(&state, &g, 3);
    let other = *paints
        .iter()
        .find(|p| p.aggregate.is_some())
        .expect("the rollup allocates");
    let agg = other.aggregate.as_ref().expect("checked above");
    assert_eq!(
        viz::sunburst::other_tooltip_lines(agg),
        vec![
            "OTHER · 8 items".to_owned(),
            "0.4 GB · 4.5%".to_owned() // 0.4/8.9 GB, one decimal
        ]
    );
    // The hover branch: the rollup rides the rollup grammar, a real cell
    // rides the ledger grammar.
    assert_eq!(
        viz::sunburst::hover_lines(&state, &other),
        viz::sunburst::other_tooltip_lines(agg)
    );
    let b1 = *paints.iter().find(|p| p.idx == 3).expect("b1 keeps");
    assert_eq!(
        viz::sunburst::hover_lines(&state, &b1),
        viz::tooltip_lines(&state, 3)
    );
    // Painted parity: a click on the rollup's mid-band never drills.
    let mid = viz::sunburst::point_at(
        &g,
        (other.inner + other.outer) / 2.0,
        (other.start + other.end) / 2.0,
    );
    let mut st = q8_state();
    click_at(body(), mid, |ui| {
        viz::paint(ui, body(), &mut st, depths(3, 3))
    });
    assert!(st.drill().is_empty(), "the rollup is not a drill target");
    assert_eq!(st.current(), 0);
}

/// Q8: an `"OTHER"` aggregate whose honest summed angle falls below the
/// mesh's sub-pixel gate still meshes (grouped area never silently
/// vanishes at the pixel level) — the non-aggregate drop stays pinned in
/// `viz::tests`.
#[test]
fn aggregate_meshes_even_below_the_sliver_gate() {
    let g = viz::sunburst::geom(body(), 2);
    let agg_paint = viz::sunburst::Paint {
        idx: viz::sunburst::OTHER_IDX,
        fill: viz::palette::OTHER_FILL,
        ring: 1,
        inner: g.radii[1] as f64,
        outer: g.radii[2] as f64,
        start: 0.5,
        end: 0.5 + 0.0001, // ≈ 0.03 px: far below MIN_ARC_PX
        aggregate: Some(viz::sunburst::Aggregate {
            members: 3,
            bytes: 1_234,
            total: 9_999,
        }),
    };
    let plain = viz::sunburst::ring_mesh(&g, &[]);
    let with = viz::sunburst::ring_mesh(&g, &[agg_paint]);
    assert!(
        with.vertices.len() > plain.vertices.len(),
        "the rollup always meshes — grouped area never vanishes"
    );
}
