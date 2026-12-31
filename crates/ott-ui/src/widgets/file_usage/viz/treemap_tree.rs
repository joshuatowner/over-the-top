//! FU4 treemap tree projection: the painter's arena mirror of the value
//! tree the core nested solver consumes — the sized-kids recursion capped
//! at the configured depth, the value-only projection for the solver and
//! the solver knobs. Split out of [`super::treemap`] for the workspace
//! line budget (pure code motion). FI3c: every tile list — the top-level
//! field AND each nested body — tiles its owner's WHOLE `size_bytes`:
//! the sized kid dirs + the bounded loose-file ledger + the
//! `<N> other files` tail, merged size-descending under ONE stable
//! comparator (the sunburst's `files::ring_entries` grammar), so loose
//! files and the tail interleave with dirs exactly like the ledger's
//! FI3a rows.

use ott_core::{NestedGroup, NestedOpts};

use crate::widgets::file_usage::{comma, viz, FileUsageState};

/// FI3c: the non-drillable leaf identity of a tile — a bounded
/// `FileNode::direct_files` ledger slot or the `<N> other files` tail.
/// The tile's [`TreeNode::idx`] stays the OWNING dir's arena index (files
/// are never arena nodes); the ledger caps at `DIRECT_FILES_K` = 8, so a
/// slot never collides with a real arena index in the solver's eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Loose {
    /// A `FileNode::direct_files` ledger slot of the owner.
    File(u32),
    /// The owner's `<N> other files` tail.
    Tail,
}

/// The painter's arena mirror of one treemap tree node: the core solver
/// sees only values, the painter keeps the identity fields for labels,
/// tooltips, chips and drills.
pub(crate) struct TreeNode {
    /// Arena index of the node.
    pub(crate) idx: u32,
    /// Component name.
    pub(crate) name: String,
    /// Inclusive subtree size in bytes.
    pub(crate) bytes: u64,
    /// Subtree file count.
    pub(crate) files: u64,
    /// Subtree directory count.
    pub(crate) dirs: u64,
    /// Unreadable entries in the subtree.
    pub(crate) skipped: u32,
    /// The node's own sized children (the nesting levels).
    pub(crate) kids: Vec<TreeNode>,
    /// FI3c: `None` = an arena-backed dir tile; `Some` = a non-drillable
    /// loose-file tile (a ledger slot or the tail) of the owner in
    /// [`Self::idx`] — `name`/`bytes` carry the file's record, the count
    /// fields stay zero.
    pub(crate) loose: Option<Loose>,
}

/// The painter's tree over the sized kids: each cell's own sized children
/// (the FU4 nesting levels), capped at `depth` levels. FI3c: the root list
/// is the cells + the CURRENT node's loose tiles, and every nested list
/// picks up its own owner's loose tiles too — all merged size-descending
/// under ONE stable comparator (a stable sort by bytes keeps the incoming
/// order on ties: dirs first, ledger slots in ledger order, tail last).
/// `pub(crate)` so the structural tests can pin the nesting without a
/// paint pass.
pub(crate) fn build_tree(
    state: &FileUsageState,
    cells: &[viz::Cell],
    depth: usize,
) -> Vec<TreeNode> {
    let mut nodes: Vec<TreeNode> = cells
        .iter()
        .map(|c| TreeNode {
            idx: c.idx,
            name: c.name.clone(),
            bytes: c.bytes,
            files: c.files,
            dirs: c.dirs,
            skipped: c.skipped,
            kids: kids_of(state, c.idx, depth),
            loose: None,
        })
        .collect();
    nodes.extend(loose_nodes(state, state.current()));
    nodes.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    nodes
}

/// One node's sized children as tree nodes, one level deeper per call —
/// plus the node's own loose tiles (FI3c), merged size-descending.
fn kids_of(state: &FileUsageState, idx: u32, depth: usize) -> Vec<TreeNode> {
    if depth < 2 {
        return Vec::new();
    }
    let mut kids: Vec<TreeNode> = viz::sized_kids(state, idx)
        .iter()
        .map(|&i| {
            let n = state.node(i);
            TreeNode {
                idx: i,
                name: n.map(|n| n.name.clone()).unwrap_or_default(),
                bytes: n.map(|n| n.size_bytes).unwrap_or(0),
                files: n.map(|n| n.file_count).unwrap_or(0),
                dirs: n.map(|n| n.dir_count).unwrap_or(0),
                skipped: n.map(|n| n.skipped).unwrap_or(0),
                kids: kids_of(state, i, depth - 1),
                loose: None,
            }
        })
        .collect();
    kids.extend(loose_nodes(state, idx));
    kids.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    kids
}

/// The owner's loose tiles (FI3c): its bounded `direct_files` ledger in
/// ledger order (size-descending) + the tail — only when the tail carries
/// area (the FI3a show rule; a count-0 tail with bytes still shows). A
/// node with an empty ledger and no tail adds nothing, so the old
/// sized-kids list stays exact.
fn loose_nodes(state: &FileUsageState, idx: u32) -> Vec<TreeNode> {
    let Some(node) = state.node(idx) else {
        return Vec::new();
    };
    let mut out: Vec<TreeNode> = node
        .direct_files
        .iter()
        .enumerate()
        .map(|(slot, f)| loose_node(idx, f.name.clone(), f.size_bytes, Loose::File(slot as u32)))
        .collect();
    if node.other_files_bytes > 0 {
        out.push(loose_node(
            idx,
            tail_label(node.other_files_count),
            node.other_files_bytes,
            Loose::Tail,
        ));
    }
    out
}

/// One non-drillable leaf tile record: the owner's `idx`, the file's name
/// + size, zero counts, no kids (a loose tile is always a leaf).
fn loose_node(idx: u32, name: String, bytes: u64, loose: Loose) -> TreeNode {
    TreeNode {
        idx,
        name,
        bytes,
        files: 0,
        dirs: 0,
        skipped: 0,
        kids: Vec::new(),
        loose: Some(loose),
    }
}

/// The tail tile's label — the ledger row's grammar (`<N> other files`,
/// comma-grouped; the bare `other files` at count 0 is the
/// scanner-unreachable defensive branch). Lower-case: the tile labels
/// upper-case at paint time. Mirrors `ledger::rows::tail_label`.
fn tail_label(count: u64) -> String {
    if count > 0 {
        format!("{} other files", comma(count))
    } else {
        "other files".to_owned()
    }
}

/// The value-only projection the core solver consumes.
pub(crate) fn to_groups(nodes: &[TreeNode]) -> Vec<NestedGroup> {
    nodes
        .iter()
        .map(|n| NestedGroup {
            value: n.bytes as f64,
            children: to_groups(&n.kids),
        })
        .collect()
}

/// The FU4 solver knobs (the UI's pixel decisions).
pub(crate) fn nested_opts() -> NestedOpts {
    NestedOpts {
        header: super::treemap::HEADER_H as f64,
        min_w: super::treemap::NEST_MIN_W as f64,
        min_body_h: super::treemap::NEST_MIN_BODY_H as f64,
    }
}
