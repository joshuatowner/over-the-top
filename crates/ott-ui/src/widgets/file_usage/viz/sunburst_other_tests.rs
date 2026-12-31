//! Q8 + FI3b unit tests: the sunburst's non-drillable wedge grammar —
//! every thin sibling of a parent ring (sub-4px own-edge arc or sub-1.5°
//! span) collapses into ONE muted-gray, read-only, area-honest rollup
//! closing that parent's span (zero sub-4px comb slivers among the
//! individual slices, exact summed angle/bytes pinned, crisp tooltip
//! grammar verified, rollup exempt from the mesh's sub-pixel drop) — and
//! FI3b's direct large files + `<N> other files` tail tile the rings as
//! non-drillable leaf wedges (merged size-descending with the kid dirs,
//! tooltips + click no-ops pinned).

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
        direct_files: Vec::new(),
        other_files_bytes: 0,
        other_files_count: 0,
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
/// healthy data — the §9 mock, where every ring-0 sibling is wide —
/// draws no rollup.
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
    // FI3b: ring 0 only — at ring 1 the mock's Downloads folds its
    // sub-1.5° godot + tail (pinned in the FI3b tests below).
    let mock = FileUsageState::mock_completed();
    let gm = viz::sunburst::geom(body(), 1);
    assert!(
        viz::sunburst::allocate(&mock, &gm, 1)
            .iter()
            .all(|p| p.aggregate.is_none()),
        "the healthy §9 mock's ring 0 draws no rollup"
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
        loose: None,
    };
    let plain = viz::sunburst::ring_mesh(&g, &[]);
    let with = viz::sunburst::ring_mesh(&g, &[agg_paint]);
    assert!(
        with.vertices.len() > plain.vertices.len(),
        "the rollup always meshes — grouped area never vanishes"
    );
}

/// FI3b: drilling into a ledger-carrying dir tiles ring 0 with its whole
/// loose story — the 5 ledger files + the `1,199 other files` tail,
/// size-descending from 12 o'clock, all non-drillable, θ ∝ v over the
/// dir's full coverage, with the crisp file/tail tooltip grammars.
#[test]
fn direct_files_and_the_tail_tile_a_drilled_directory_ring() {
    let mut st = FileUsageState::mock_completed();
    st.drill_into(9); // Downloads: 5 files + the 0.1 GB / 1,199-file tail
    assert_eq!(st.current(), 9);
    let g = viz::sunburst::geom(body(), 2);
    let paints = viz::sunburst::allocate(&st, &g, 2);
    let ring0: Vec<_> = paints.iter().filter(|p| p.ring == 0).copied().collect();
    assert_eq!(ring0.len(), 6, "5 ledger files + the tail wedge");
    assert!(
        ring0
            .iter()
            .all(|p| p.loose.is_some() && p.aggregate.is_none()),
        "every ring-0 wedge is a non-drillable loose slice"
    );
    assert!(paints.iter().all(|p| p.ring == 0), "files never unroll");
    // Size-descending from 12 o'clock: the ledger order, tail last.
    let names: Vec<String> = ring0
        .iter()
        .map(|p| match p.loose {
            Some(s) if s != viz::sunburst::TAIL_SLOT => st
                .node(p.idx)
                .and_then(|n| n.direct_files.get(s as usize))
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            _ => "TAIL".to_owned(),
        })
        .collect();
    assert_eq!(
        names,
        [
            "ubuntu.iso",
            "fedora-workstation-live.iso",
            "archlinux-live.iso",
            "davinci-resolve.deb",
            "godot-4.3-stable.zip",
            "TAIL"
        ]
    );
    // Area-honest: θ ∝ v over the dir's whole coverage (no floor, no roll).
    let total = st.node(9).map(|n| n.size_bytes).unwrap_or(0) as f64;
    for p in &ring0 {
        let bytes = match p.loose {
            Some(s) if s != viz::sunburst::TAIL_SLOT => st
                .node(p.idx)
                .and_then(|n| n.direct_files.get(s as usize))
                .map(|f| f.size_bytes)
                .unwrap_or(0),
            _ => st.node(p.idx).map(|n| n.other_files_bytes).unwrap_or(0),
        };
        assert!(
            ((p.end - p.start) - TAU * bytes as f64 / total).abs() < 1e-9,
            "the {} wedge is not area-honest",
            p.idx
        );
    }
    // The tooltips: file name over size + share; the tail's count label.
    assert_eq!(
        viz::sunburst::file_tooltip_lines(&st, 9, 0),
        vec!["UBUNTU.ISO".to_owned(), "4.7 GB · 49.0%".to_owned()]
    );
    assert_eq!(
        viz::sunburst::tail_tooltip_lines(&st, 9),
        vec!["1,199 OTHER FILES".to_owned(), "0.1 GB · 1.0%".to_owned()]
    );
    // The hover branch routes each wedge to its own grammar.
    assert_eq!(
        viz::sunburst::hover_lines(&st, &ring0[0]),
        viz::sunburst::file_tooltip_lines(&st, 9, 0)
    );
    assert_eq!(ring0[5].loose, Some(viz::sunburst::TAIL_SLOT));
    assert_eq!(
        viz::sunburst::hover_lines(&st, &ring0[5]),
        viz::sunburst::tail_tooltip_lines(&st, 9)
    );
}

/// FI3b: the read-only contract at the pixel level — a painted click on
/// a file wedge or the tail wedge is a structural no-op (the drill stack
/// stays put), exactly like the Q8 rollup.
#[test]
fn file_and_tail_wedges_never_drill() {
    let g = viz::sunburst::geom(body(), 2);
    let mut probe = FileUsageState::mock_completed();
    probe.drill_into(9);
    let paints = viz::sunburst::allocate(&probe, &g, 2);
    for slot in [Some(0u32), Some(viz::sunburst::TAIL_SLOT)] {
        let wedge = *paints
            .iter()
            .find(|p| p.loose == slot)
            .expect("the wedge allocates");
        let mid = viz::sunburst::point_at(
            &g,
            (wedge.inner + wedge.outer) / 2.0,
            (wedge.start + wedge.end) / 2.0,
        );
        let mut st = FileUsageState::mock_completed();
        st.drill_into(9);
        click_at(body(), mid, |ui| {
            viz::paint(ui, body(), &mut st, depths(2, 2))
        });
        assert_eq!(st.drill(), &[9][..], "a {:?} wedge never drills", slot);
        assert_eq!(st.current(), 9);
    }
}

/// FI3b: the Q8 gate applies to the loose story too — under a narrow
/// parent arc, ledger files + tail below the gates draw NO individual
/// wedges: ONE `"OTHER"` rollup closes the ring, carrying the exact
/// summed bytes and the tail's whole honest file count in `members`.
#[test]
fn tiny_files_and_the_tail_roll_into_one_other_wedge() {
    const GB: f64 = 1_000_000_000.0;
    let mut d = node(0, "d", 10.0 * GB);
    d.self_bytes = 4_000_000; // ledger 2 MB + tail 2 MB (the FI2 invariant)
    d.direct_files = vec![
        ott_core::DirectFile {
            name: "tiny-a.bin".to_owned(),
            size_bytes: 1_000_000,
        },
        ott_core::DirectFile {
            name: "tiny-b.bin".to_owned(),
            size_bytes: 1_000_000,
        },
    ];
    d.other_files_bytes = 2_000_000;
    d.other_files_count = 5;
    let k = FileNode {
        parent: 2,
        name: "k".to_owned(),
        size_bytes: 9_996_000_000,
        self_bytes: 9_996_000_000,
        ..Default::default()
    };
    let st = FileUsageState::from_arena(
        "~",
        vec![node(u32::MAX, "root", 0.0), node(0, "a", 90.0 * GB), d, k],
        vec![],
        None,
        ScanState::Completed,
    );
    let g = viz::sunburst::geom(body(), 2);
    let paints = viz::sunburst::allocate(&st, &g, 2);
    let ring0: Vec<_> = paints.iter().filter(|p| p.ring == 0).copied().collect();
    let ring1: Vec<_> = paints.iter().filter(|p| p.ring == 1).copied().collect();
    assert_eq!(ring0.len(), 2, "root tiles a + d");
    assert!(ring0.iter().all(|p| p.loose.is_none()));
    // `k` keeps its wide wedge; the 2 tinies + the tail roll into ONE.
    let kept = ring1.iter().find(|p| p.idx == 3).copied().expect("k keeps");
    assert_eq!(kept.loose, None, "the kid dir stays drillable");
    assert!(
        !paints.iter().any(|p| p.loose.is_some()),
        "no individual file/tail wedge survives the gate"
    );
    let other = *ring1
        .iter()
        .find(|p| p.aggregate.is_some())
        .expect("ONE rollup closes the ring");
    assert_eq!(other.ring, 1);
    assert_eq!(other.fill, viz::palette::OTHER_FILL);
    let agg = other.aggregate.as_ref().expect("checked above");
    assert_eq!(agg.members, 7, "2 tiny files + the tail's 5 files");
    assert_eq!(agg.bytes, 4_000_000, "2 × 1 MB + the 2 MB tail");
    assert_eq!(agg.total, 10_000_000_000, "d's whole ring coverage");
    // The rollup closes the parent's ring-1 span at the kept wedge's tail.
    let d_arc = ring0
        .iter()
        .find(|p| p.idx == 2)
        .copied()
        .expect("d allocates");
    assert!((other.start - kept.end).abs() < 1e-9, "closes after `k`");
    assert!((other.end - d_arc.end).abs() < 1e-9, "closes d's span");
}

/// FI3b: deeper rings tile the leaf dirs' loose stories as non-drillable
/// leaf wedges — Videos' full 8-file ledger + tail land inside Videos'
/// ring-0 arc at ring 1, nothing unrolls past it, and the mock's one
/// honest fold (Downloads' sub-1.5° godot + tail) rides the `"OTHER"`
/// grammar with the tail's whole file count.
#[test]
fn deeper_rings_draw_direct_files_as_non_drillable_leaf_wedges() {
    let state = FileUsageState::mock_completed();
    let g = viz::sunburst::geom(body(), 2);
    let paints = viz::sunburst::allocate(&state, &g, 2);
    let ring0: Vec<_> = paints.iter().filter(|p| p.ring == 0).copied().collect();
    let ring1: Vec<_> = paints.iter().filter(|p| p.ring == 1).copied().collect();
    assert!(
        ring0.iter().all(|p| p.loose.is_none()),
        "the root has no loose ledger"
    );
    assert!(paints.iter().all(|p| p.ring <= 1), "files never unroll");
    // Videos (arena 5) tiles its full ledger + tail inside its own arc.
    let videos = ring0.iter().find(|p| p.idx == 5).copied().expect("Videos");
    let vfiles: Vec<_> = ring1.iter().filter(|p| p.idx == 5).collect();
    assert_eq!(vfiles.len(), 9, "8 ledger files + the tail wedge");
    assert!(vfiles.iter().all(|p| p.loose.is_some()));
    assert!(
        vfiles
            .iter()
            .all(|p| p.start >= videos.start - 1e-9 && p.end <= videos.end + 1e-9),
        "the loose wedges stay inside Videos' arc"
    );
    // The mock's ONE fold: Downloads' ring-1 godot (sub-1.5°) + tail.
    let folds: Vec<_> = ring1.iter().filter(|p| p.aggregate.is_some()).collect();
    assert_eq!(folds.len(), 1, "only Downloads' tinies fold");
    let agg = folds[0].aggregate.as_ref().expect("checked above");
    assert_eq!(agg.members, 1_200, "godot + the 1,199-file tail");
    assert_eq!(agg.bytes, 500_000_000, "0.4 GB godot + 0.1 GB tail");
    assert_eq!(agg.total, 9_600_000_000, "Downloads' whole ring");
}
