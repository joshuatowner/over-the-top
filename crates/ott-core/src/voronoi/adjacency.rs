//! Cell adjacency for the T32 clustering chain. v1 walks `cell.halfedges`
//! (one per polygon edge) to find neighbours; our polygon cells recover the
//! same graph by matching shared edges: two cells are neighbours exactly
//! when one contains both endpoints of one of the other's edges. Point-only
//! corner contact (degenerate 4-way vertices) must NOT count, matching v1's
//! edge-level halfedges.

use std::collections::BTreeMap;

use super::diagram::{Cell, Diagram};
use super::sites::Pt;

/// Two vertices closer than this count as the same point (v1's chaining
/// epsilon is 1e-3; 1e-6 only merges float-noise duplicates of one point).
pub(super) const MERGE_EPS: f64 = 1e-6;

/// Undirected neighbour graph over diagram cell indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjacency {
    neighbors: Vec<Vec<usize>>,
}

impl Adjacency {
    /// Graph with `cell_count` isolated cells.
    pub fn isolated(cell_count: usize) -> Self {
        Self {
            neighbors: vec![Vec::new(); cell_count],
        }
    }

    /// Symmetric, deduplicated graph from explicit pairs (test helper).
    pub fn from_pairs(cell_count: usize, pairs: &[(usize, usize)]) -> Self {
        let mut adj = Self::isolated(cell_count);
        for &(a, b) in pairs {
            adj.neighbors[a].push(b);
            adj.neighbors[b].push(a);
        }
        for list in &mut adj.neighbors {
            list.sort_unstable();
            list.dedup();
        }
        adj
    }

    /// Neighbour cell indices of `idx`, ascending (deterministic; v1's
    /// halfedge order is arbitrary, only the graph matters).
    pub fn neighbors(&self, idx: usize) -> &[usize] {
        &self.neighbors[idx]
    }

    /// Add a symmetric edge, ignoring self-links.
    fn link(&mut self, a: usize, b: usize) {
        if a == b {
            return;
        }
        self.neighbors[a].push(b);
        self.neighbors[b].push(a);
    }
}

/// Component-wise point equality within `eps`.
pub(super) fn points_close(a: Pt, b: Pt, eps: f64) -> bool {
    (a.x - b.x).abs() < eps && (a.y - b.y).abs() < eps
}

fn quant(p: Pt) -> (i64, i64) {
    (
        (p.x / MERGE_EPS).round() as i64,
        (p.y / MERGE_EPS).round() as i64,
    )
}

/// Build the adjacency graph of `diagram`: cell `i` neighbours every cell
/// sharing one of its full polygon edges. Empty-polygon cells get none,
/// matching v1's halfedge-less dominated cells.
pub fn build_adjacency(diagram: &Diagram) -> Adjacency {
    // Quantized vertex buckets: shared-edge endpoints land in the same or
    // adjacent buckets (float noise ≪ MERGE_EPS), so a 3x3 probe finds them.
    let mut buckets: BTreeMap<(i64, i64), Vec<(usize, Pt)>> = BTreeMap::new();
    for (ci, cell) in diagram.cells.iter().enumerate() {
        for &p in &cell.polygon {
            buckets.entry(quant(p)).or_default().push((ci, p));
        }
    }
    let mut adj = Adjacency::isolated(diagram.cells.len());
    for (ci, cell) in diagram.cells.iter().enumerate() {
        let n = cell.polygon.len();
        for k in 0..n {
            let from = cell.polygon[k];
            let to = cell.polygon[(k + 1) % n];
            if points_close(from, to, MERGE_EPS) {
                continue; // degenerate zero-length edge
            }
            if let Some(j) = shared_edge_neighbour(&buckets, &diagram.cells, ci, from, to) {
                adj.link(ci, j);
            }
        }
    }
    for list in &mut adj.neighbors {
        list.sort_unstable();
        list.dedup();
    }
    adj
}

/// The cell sharing the full edge `(from, to)` with cell `i`, if any: a
/// candidate must own a vertex near `from` (bucket probe) AND one near `to`.
fn shared_edge_neighbour(
    buckets: &BTreeMap<(i64, i64), Vec<(usize, Pt)>>,
    cells: &[Cell],
    i: usize,
    from: Pt,
    to: Pt,
) -> Option<usize> {
    let (qx, qy) = quant(from);
    for dx in -1..=1 {
        for dy in -1..=1 {
            let Some(entries) = buckets.get(&(qx + dx, qy + dy)) else {
                continue;
            };
            for &(j, v) in entries {
                if j != i
                    && points_close(v, from, MERGE_EPS)
                    && cells[j]
                        .polygon
                        .iter()
                        .any(|w| points_close(*w, to, MERGE_EPS))
                {
                    return Some(j);
                }
            }
        }
    }
    None
}
