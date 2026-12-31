//! FI3a line-budget split: the ledger's merged row list — the child dirs
//! and the current directory's bounded loose-file ledger
//! (`FileNode::direct_files`) interleaved under the active sort column,
//! plus the single `<N> other files` tail appended last. Moved out of the
//! parent ledger painter and re-exported there so the widget's surface
//! stays put (the `pitch` split's grammar).

use ott_core::FileNode;

use super::super::{comma, FileUsageState, SortCol};

/// One merged ledger row (FI3a): a drillable child dir, or a non-drillable
/// loose-file row — a bounded `direct_files` entry of the current directory
/// or the `<N> other files` tail. `node` carries the display record either
/// way (the dir's arena node, or a synthesized name+size record), so every
/// row paints through the same grid.
pub struct LedgerRow {
    /// The child dir's arena index (the drill target); `None` = a file/tail
    /// row — default cursor, click no-op, never drillable.
    pub idx: Option<u32>,
    /// The row's display record (name + size; the bar/percent/size helpers
    /// read it like any child node).
    pub node: FileNode,
}

impl LedgerRow {
    /// A non-drillable loose-file row: the synthesized record carries the
    /// file's name + size (the tail's label is just another name).
    fn loose(name: String, size_bytes: u64) -> Self {
        Self {
            idx: None,
            node: FileNode {
                name,
                size_bytes,
                self_bytes: size_bytes,
                ..Default::default()
            },
        }
    }
}

/// The ledger's merged row list (FI3a): the child dirs and the current
/// directory's bounded loose-file ledger interleaved under the active sort
/// column (the same comparator as [`FileUsageState::sorted_children`]),
/// and the single `<N> other files` tail appended last (never sorted among
/// the rows). A folder with an empty ledger and no tail renders exactly the
/// old children list.
pub fn ledger_rows(state: &FileUsageState) -> Vec<LedgerRow> {
    let mut rows: Vec<LedgerRow> = state
        .sorted_children()
        .into_iter()
        .filter_map(|i| {
            state.node(i).map(|n| LedgerRow {
                idx: Some(i),
                node: n.clone(),
            })
        })
        .collect();
    let mut tail = None;
    if let Some(node) = state.node(state.current()) {
        rows.extend(
            node.direct_files
                .iter()
                .map(|f| LedgerRow::loose(f.name.clone(), f.size_bytes)),
        );
        // The tail shows only when it carries area — an all-zero-byte tail
        // would be invisible ink (the row-count tooltip still tells it).
        if node.other_files_bytes > 0 {
            tail = Some(LedgerRow::loose(
                tail_label(node.other_files_count),
                node.other_files_bytes,
            ));
        }
    }
    let (asc, col) = (state.sort_asc, state.sort_col);
    rows.sort_by(|a, b| {
        let ord = match col {
            SortCol::Name => a.node.name.cmp(&b.node.name),
            SortCol::Size => a.node.size_bytes.cmp(&b.node.size_bytes),
        };
        let ord = if asc { ord } else { ord.reverse() };
        match col {
            SortCol::Size => ord.then_with(|| a.node.name.cmp(&b.node.name)),
            SortCol::Name => ord,
        }
    });
    rows.extend(tail);
    rows
}

/// The tail row's label (FI3a) — `<N> other files` (comma-grouped count),
/// or the bare `other files` when the count is zero.
fn tail_label(count: u64) -> String {
    if count > 0 {
        format!("{} other files", comma(count))
    } else {
        "other files".to_owned()
    }
}
