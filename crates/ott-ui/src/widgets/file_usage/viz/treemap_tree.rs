//! FU4 treemap tree projection: the painter's arena mirror of the value
//! tree the core nested solver consumes — the sized-kids recursion capped
//! at the configured depth, the value-only projection for the solver and
//! the solver knobs. Split out of [`super::treemap`] for the workspace
//! line budget (pure code motion).

use ott_core::{NestedGroup, NestedOpts};

use crate::widgets::file_usage::{viz, FileUsageState};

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
}

/// The painter's tree over the sized kids: each cell's own sized children
/// (the FU4 nesting levels), capped at `depth` levels. `pub(crate)` so the
/// structural tests can pin the nesting without a paint pass.
pub(crate) fn build_tree(
    state: &FileUsageState,
    cells: &[viz::Cell],
    depth: usize,
) -> Vec<TreeNode> {
    cells
        .iter()
        .map(|c| TreeNode {
            idx: c.idx,
            name: c.name.clone(),
            bytes: c.bytes,
            files: c.files,
            dirs: c.dirs,
            skipped: c.skipped,
            kids: kids_of(state, c.idx, depth),
        })
        .collect()
}

/// One node's sized children as tree nodes, one level deeper per call.
fn kids_of(state: &FileUsageState, idx: u32, depth: usize) -> Vec<TreeNode> {
    if depth < 2 {
        return Vec::new();
    }
    viz::sized_kids(state, idx)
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
            }
        })
        .collect()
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
