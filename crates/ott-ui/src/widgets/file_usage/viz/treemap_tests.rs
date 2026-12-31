//! FI3c unit tests: the treemap direct-files + tail merge — the
//! structural tile list (root unchanged; a loose-files-only dir tiles
//! instead of the no-data dead end), the painted non-drillable grammar
//! at the top level and inside a nested container body (the
//! owner-is-an-ancestor click pin, with teeth), and the dirs-with-both
//! interleave the §9 mock cannot show. Sibling file for the workspace
//! 500-line budget on [`super::tests`] (the
//! [`super::sunburst_other_tests`] precedent).

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::{DirectFile, FileNode};

use crate::widgets::{
    file_usage::{viz, FileUsageState, ScanState, VizMode},
    testutil::{click_at, cursor_icon_at},
};

/// The drill target: the mock's Downloads (the 5-file ledger + tail).
const IDX_DOWNLOADS: u32 = 9;

/// A 640×540 viz body (the r2 left column proportion).
fn body() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 540.0))
}

/// The FU1 config depths for the paint tests.
fn depths(sunburst: usize, treemap: usize) -> viz::VizDepths {
    viz::VizDepths { sunburst, treemap }
}

/// The merged tree over the current state (the painter's pipeline input).
fn tree_of(state: &FileUsageState, depth: usize) -> Vec<viz::treemap_tree::TreeNode> {
    viz::treemap_tree::build_tree(state, &viz::treemap::draw_cells(&viz::data(state)).0, depth)
}

/// The solver tiles over the merged tree — the painter's exact pipeline,
/// for click anchors without a paint pass.
fn tiles_of(state: &FileUsageState, depth: usize) -> Vec<ott_core::NestedTile> {
    let field = ott_core::Rect {
        x: 2.0,
        y: 2.0,
        w: 636.0,
        h: 518.0,
    };
    ott_core::nested_treemap(
        &viz::treemap_tree::to_groups(&tree_of(state, depth)),
        field,
        viz::treemap_tree::nested_opts(),
        viz::treemap::GAP,
        depth,
    )
}

/// One tile's center (the click anchor).
fn center(r: ott_core::Rect) -> Pos2 {
    Pos2::new((r.x + r.w / 2.0) as f32, (r.y + r.h / 2.0) as f32)
}

/// FI3c: the treemap merge — the mock root (no ledger/tail) tiles the
/// same 7 dir cells as before, while a drilled dir whose whole story is
/// its loose files tiles them instead of the no-data dead end:
/// Downloads' 5-file ledger + the `1,199 other files` tail,
/// size-descending, all owned by the drilled dir, Σ = `size_bytes`
/// (area-honest).
#[test]
fn treemap_merges_direct_files_and_the_tail() {
    let state = FileUsageState::mock_completed();
    let root = tree_of(&state, 2);
    assert_eq!(root.len(), 7);
    assert!(
        root.iter().all(|t| t.loose.is_none()),
        "root carries no ledger"
    );
    let mut state = FileUsageState::mock_completed();
    state.drill_into(IDX_DOWNLOADS);
    let tree = tree_of(&state, 2);
    let names: Vec<&str> = tree.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "ubuntu.iso",
            "fedora-workstation-live.iso",
            "archlinux-live.iso",
            "davinci-resolve.deb",
            "godot-4.3-stable.zip",
            "1,199 other files"
        ]
    );
    assert!(
        tree.iter().all(|t| t.idx == IDX_DOWNLOADS),
        "loose tiles ride the owner's arena index"
    );
    assert_eq!(
        tree.iter().map(|t| t.bytes).sum::<u64>(),
        state.node(IDX_DOWNLOADS).map(|n| n.size_bytes).unwrap(),
        "Σ entries = size_bytes"
    );
}

/// FI3c: painted loose tiles are never drilled — a click on the drilled
/// Downloads' file tile leaves the stack put and the cursor stays
/// Default (the root's dir tiles claim the pointing hand in the parity
/// test in [`super::tests`]).
#[test]
fn treemap_loose_tiles_never_drill() {
    let body = body();
    let mut state = FileUsageState::mock_completed();
    state.drill_into(IDX_DOWNLOADS);
    state.select_mode(Some(VizMode::Treemap.index()));
    let p = center(tiles_of(&state, 2)[0].rect); // ubuntu.iso, the largest
    click_at(body, p, |ui| viz::paint(ui, body, &mut state, depths(5, 2)));
    assert_eq!(state.current(), IDX_DOWNLOADS, "file tiles never drill");
    let cursor = cursor_icon_at(body, p, |ui| {
        let mut st = FileUsageState::mock_completed();
        st.drill_into(IDX_DOWNLOADS);
        st.select_mode(Some(VizMode::Treemap.index()));
        viz::paint(ui, body, &mut st, depths(5, 2));
    });
    assert_eq!(cursor, egui::CursorIcon::Default);
}

/// FI3c: a container body merges its owner's loose ledger + tail
/// alongside the sized kids — the mock's Videos body tiles its 9 loose
/// entries size-descending (the 3.3 GB / 134-file tail interleaves at
/// its size rank, never last) and area-honest; the nested file tile
/// never drills (its owner is an ancestor — a mistaken drill would
/// re-root, so this pin has teeth).
#[test]
fn treemap_nests_loose_files_inside_a_container_body() {
    let state = FileUsageState::mock_completed();
    let videos = tree_of(&state, 2)
        .into_iter()
        .find(|t| t.name == "Videos")
        .expect("Videos in the root field");
    let kids = &videos.kids;
    let names: Vec<&str> = kids.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "keynote-4k.mov",
            "footage-broll.mkv",
            "interview-master.mov",
            "ubuntu.iso",
            "134 other files",
            "outtakes.mp4",
            "screenrec-2026-11.mp4",
            "timelapse-harbor.mkv",
            "wedding-cut.mp4"
        ]
    );
    assert!(
        kids.iter().all(|k| k.loose.is_some()),
        "Videos owns no kids — its body is all loose"
    );
    assert_eq!(
        kids.iter().map(|k| k.bytes).sum::<u64>(),
        videos.bytes,
        "Σ loose = the dir's size_bytes"
    );
    // Painted: the body's 2nd tile (footage-broll.mkv) never drills.
    let body = body();
    let p = center(tiles_of(&state, 2)[1].kids[1].rect);
    let mut st = FileUsageState::mock_completed();
    st.select_mode(Some(VizMode::Treemap.index()));
    click_at(body, p, |ui| viz::paint(ui, body, &mut st, depths(5, 2)));
    assert_eq!(st.current(), 0, "nested file tiles never drill");
}

/// FI3c: the dirs-with-both interleave the §9 mock cannot show — a dir
/// owning sized kids AND a loose ledger + tail merges all of it under
/// ONE size-descending comparator (dirs and files together, the tail at
/// its size rank), area-honest, with the loose identity flags exact.
#[test]
fn treemap_interleaves_dirs_and_files_under_one_comparator() {
    const GB: u64 = 1_000_000_000;
    let nodes = vec![
        FileNode {
            parent: u32::MAX,
            name: "root".into(),
            size_bytes: 27 * GB,
            ..Default::default()
        },
        FileNode {
            parent: 0,
            name: "a".into(),
            size_bytes: 25 * GB,
            self_bytes: 7 * GB,
            direct_files: vec![DirectFile {
                name: "x.iso".into(),
                size_bytes: 5 * GB,
            }],
            other_files_bytes: 2 * GB,
            other_files_count: 7,
            ..Default::default()
        },
        FileNode {
            parent: 1,
            name: "b1".into(),
            size_bytes: 10 * GB,
            ..Default::default()
        },
        FileNode {
            parent: 1,
            name: "b2".into(),
            size_bytes: 8 * GB,
            ..Default::default()
        },
    ];
    let state = FileUsageState::from_arena("~", nodes, vec![], None, ScanState::Completed);
    let kids = &tree_of(&state, 2)[0].kids;
    let names: Vec<&str> = kids.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, vec!["b1", "b2", "x.iso", "7 other files"]);
    assert_eq!(kids[0].loose, None);
    assert_eq!(kids[1].loose, None);
    assert_eq!(
        kids[2].loose,
        Some(viz::treemap_tree::Loose::File(0)),
        "the ledger slot keeps its slot index"
    );
    assert_eq!(kids[3].loose, Some(viz::treemap_tree::Loose::Tail));
    assert_eq!(kids.iter().map(|k| k.bytes).sum::<u64>(), 25 * GB);
}
