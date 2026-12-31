//! FI3b line-budget split: the sunburst's read-only summary-wedge
//! grammar — the bounded largest-loose-file ledger (`FileNode::
//! direct_files`, FI2) and the `<N> other files` tail as non-drillable
//! ring wedges, the Q8 `"OTHER"` rollup that closes every ring (the tail
//! rolls into it when tiny), the merged ring entry list (kid dirs +
//! ledger files + tail under ONE size-descending comparator — the
//! ledger's merge grammar), and the tooltip readouts. `sunburst.rs`
//! re-exports the public surface so the widget's paths stay put (the
//! `ledger/rows` split's precedent).

use crate::widgets::file_usage::{comma, gb1, viz, FileUsageState};

/// The [`Paint::loose`](super::Paint::loose) sentinel (FI3b): the wedge
/// is the ring's `<N> other files` tail, not a `direct_files` ledger
/// slot — never a real slot (the ledger caps at `DIRECT_FILES_K` = 8).
pub const TAIL_SLOT: u32 = u32::MAX;

/// The Q8 `"OTHER"` aggregate: ONE muted-gray wedge standing in for every
/// thin sibling of one parent ring — area-honest (the exact summed angle
/// and bytes of the grouped siblings, the `<N> other files` tail included
/// when it rolls in), read-only, and never unrolled into sub-rings (the
/// right-hand ledger keeps every item browsable).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aggregate {
    /// Number of grouped siblings.
    pub members: u32,
    /// Summed `size_bytes` of the grouped siblings.
    pub bytes: u64,
    /// The summed size of EVERY sized sibling in the ring — the
    /// angle-faithful denominator of the tooltip's share (`θ ∝ v`).
    pub total: u64,
}

/// The `"OTHER"` aggregate tooltip (Q8): `OTHER · <N> items` over the
/// combined size and its angle-faithful share of the ring's sized
/// coverage (`<X.X> GB · <P.P>%`) — the crisp readout for the rollup.
pub fn other_tooltip_lines(agg: &Aggregate) -> Vec<String> {
    // `max(1)`: the zero-coverage denominator guard (unreachable — the
    // rollup only exists when sized siblings exist).
    let pct = 100.0 * agg.bytes as f64 / agg.total.max(1) as f64;
    vec![
        format!("OTHER · {} items", comma(u64::from(agg.members))),
        format!("{} GB · {:.1}%", gb1(agg.bytes), pct),
    ]
}

/// One merged ring entry (FI3b): a sized kid dir, a bounded ledger slot,
/// or the `<N> other files` tail. Only `Kid` is drillable (and the only
/// kind that unrolls); `File`/`Tail` are non-drillable leaf wedges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    /// Sized child dir (arena index).
    Kid(u32),
    /// A `FileNode::direct_files` slot of the ring's owner.
    File(u32),
    /// The owner's `<N> other files` tail.
    Tail,
}

/// The ring's merged entry list with per-entry bytes (FI3b): sized kid
/// dirs + the node's bounded loose-file ledger + the tail (only when it
/// carries area — the ledger's show rule), size-descending with a name
/// tie-break so loose files interleave with dirs exactly like the
/// ledger's merged rows. A node with an empty ledger and no tail renders
/// exactly the old sized-kids list.
pub(super) fn ring_entries(state: &FileUsageState, idx: u32) -> Vec<(Entry, u64)> {
    let mut out: Vec<(Entry, u64)> = viz::sized_kids(state, idx)
        .into_iter()
        .map(|k| {
            (
                Entry::Kid(k),
                state.node(k).map(|n| n.size_bytes).unwrap_or(0),
            )
        })
        .collect();
    if let Some(node) = state.node(idx) {
        out.extend(
            node.direct_files
                .iter()
                .enumerate()
                .map(|(slot, f)| (Entry::File(slot as u32), f.size_bytes)),
        );
        if node.other_files_bytes > 0 {
            out.push((Entry::Tail, node.other_files_bytes));
        }
    }
    out.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| entry_name(state, idx, a.0).cmp(&entry_name(state, idx, b.0)))
    });
    out
}

/// One entry's display name (the tie-break key): the kid's dir name, the
/// file's ledger name, or `""` for the tail — it sorts first on a size
/// tie, keeping the ring deterministic.
fn entry_name(state: &FileUsageState, idx: u32, e: Entry) -> String {
    match e {
        Entry::Kid(k) => state.node(k).map(|n| n.name.clone()).unwrap_or_default(),
        Entry::File(slot) => state
            .node(idx)
            .and_then(|n| n.direct_files.get(slot as usize))
            .map(|f| f.name.clone())
            .unwrap_or_default(),
        Entry::Tail => String::new(),
    }
}

/// The loose-file wedge tooltip (FI3b): the upper-cased file name over
/// the size + its angle-faithful share of the owning dir's `size_bytes`
/// (the ring's whole coverage — θ ∝ v; a missing slot degrades to the
/// cell grammar's `—`).
pub fn file_tooltip_lines(state: &FileUsageState, owner: u32, slot: u32) -> Vec<String> {
    let Some(node) = state.node(owner) else {
        return vec!["—".to_owned()];
    };
    let Some(file) = node.direct_files.get(slot as usize) else {
        return vec!["—".to_owned()];
    };
    vec![
        file.name.to_uppercase(),
        format!(
            "{} GB · {:.1}%",
            gb1(file.size_bytes),
            share(file.size_bytes, node.size_bytes)
        ),
    ]
}

/// The tail wedge tooltip (FI3b): the `<N> other files` label (the
/// ledger row's grammar, upper-cased; the bare `OTHER FILES` at count 0
/// is the scanner-unreachable defensive branch) over the size + its
/// angle-faithful share of the owning dir's coverage.
pub fn tail_tooltip_lines(state: &FileUsageState, owner: u32) -> Vec<String> {
    let Some(node) = state.node(owner) else {
        return vec!["—".to_owned()];
    };
    let label = if node.other_files_count > 0 {
        format!("{} OTHER FILES", comma(node.other_files_count))
    } else {
        "OTHER FILES".to_owned()
    };
    vec![
        label,
        format!(
            "{} GB · {:.1}%",
            gb1(node.other_files_bytes),
            share(node.other_files_bytes, node.size_bytes)
        ),
    ]
}

/// The tooltip share: percent of the ring's whole coverage (`max(1)` is
/// the zero-coverage denominator guard — unreachable on a sized ring).
fn share(bytes: u64, total: u64) -> f64 {
    100.0 * bytes as f64 / total.max(1) as f64
}
