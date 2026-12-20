//! T32: v1 `DiskAnalyzer` port — per-disk component centroids, border
//! tracing (v1 `getDiskBorders` chains halfedges into SVG paths; we return
//! the vertex chains directly for T33 to render), and border-edge counts
//! (v1 `getDiskBorderHalfedgeCounts`, the optimizer's perimeter measure).

use std::collections::{BTreeMap, BTreeSet};

use super::adjacency::{points_close, Adjacency, MERGE_EPS};
use super::cluster::{ClusteredCell, RIVER};
use super::sites::Pt;

/// v1 chaining tolerance: points closer than this are the same point.
const CHAIN_EPS: f64 = 1e-3;

/// One chained border polyline (v1's SVG path minus the string encoding).
#[derive(Debug, Clone, PartialEq)]
pub struct BorderPath {
    /// Vertex chain in traversal order.
    pub vertices: Vec<Pt>,
    /// True when the chain closes (v1 appends `Z`).
    pub closed: bool,
}

/// A border edge of one cell: the polygon segment plus the owning cell.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BorderSegment {
    cell: usize,
    from: Pt,
    to: Pt,
}

/// Disk-level analysis over clustered cells. `cells[i]` must align with
/// `adjacency` cell index `i` (the clustering pipeline preserves diagram
/// order, unlike v1 which re-keyed by `site.id`).
pub struct DiskAnalyzer<'a> {
    cells: &'a [ClusteredCell],
    adjacency: &'a Adjacency,
}

impl<'a> DiskAnalyzer<'a> {
    /// Bind an analyzer to clustered cells and their adjacency graph.
    pub fn new(cells: &'a [ClusteredCell], adjacency: &'a Adjacency) -> Self {
        Self { cells, adjacency }
    }

    /// v1 `getComponentCentroids`: mean site position of each disk's largest
    /// connected component (v1 averages sites, not areas); disks with no
    /// cells are absent.
    pub fn component_centroids(&self) -> BTreeMap<String, Pt> {
        let mut centroids = BTreeMap::new();
        let disks: BTreeSet<&str> = self
            .cells
            .iter()
            .map(|c| c.disk_id.as_str())
            .filter(|d| *d != RIVER)
            .collect();
        for disk in disks {
            let mut visited = BTreeSet::new();
            let mut largest: Vec<usize> = Vec::new();
            for (i, cell) in self.cells.iter().enumerate() {
                if cell.disk_id != disk || visited.contains(&i) {
                    continue;
                }
                let component = self.flood(i, disk, &mut visited);
                if component.len() > largest.len() {
                    largest = component;
                }
            }
            if !largest.is_empty() {
                centroids.insert(disk.to_owned(), site_centroid(self.cells, &largest));
            }
        }
        centroids
    }

    /// v1 `getDiskBorders`: per disk, border segments chained into
    /// polylines (forward then backward extension from each start segment,
    /// v1 `chainSegmentsIntoPaths`).
    pub fn border_paths(&self) -> BTreeMap<String, Vec<BorderPath>> {
        let mut segments: BTreeMap<String, Vec<(Pt, Pt)>> = BTreeMap::new();
        for seg in border_segments(self.cells, self.adjacency) {
            segments
                .entry(self.cells[seg.cell].disk_id.clone())
                .or_default()
                .push((seg.from, seg.to));
        }
        segments
            .into_iter()
            .map(|(disk, segs)| (disk, chain_segments(&segs)))
            .collect()
    }

    /// v1 `getDiskBorderHalfedgeCounts`: border edges per disk.
    pub fn border_edge_counts(&self) -> BTreeMap<String, usize> {
        border_edge_counts(self.cells, self.adjacency)
    }

    /// Iterative DFS over same-disk, non-river neighbours (v1
    /// `findConnectedComponent` with the disk filter).
    fn flood(&self, start: usize, disk: &str, visited: &mut BTreeSet<usize>) -> Vec<usize> {
        let mut stack = vec![start];
        visited.insert(start);
        let mut component = Vec::new();
        while let Some(cur) = stack.pop() {
            component.push(cur);
            for &n in self.adjacency.neighbors(cur) {
                if self.cells[n].disk_id == disk && !visited.contains(&n) {
                    visited.insert(n);
                    stack.push(n);
                }
            }
        }
        component
    }
}

/// Mean of member cell site positions (v1 `calculateCentroid`).
fn site_centroid(cells: &[ClusteredCell], idxs: &[usize]) -> Pt {
    let n = idxs.len() as f64;
    let sx: f64 = idxs.iter().map(|&i| cells[i].cell.site.x).sum();
    let sy: f64 = idxs.iter().map(|&i| cells[i].cell.site.y).sum();
    Pt::new(sx / n, sy / n)
}

/// Border edges of every non-river cell (v1 `identifyBorderSegments`): an
/// edge is a border when no neighbour cell shares both its endpoints
/// (diagram-boundary edge, v1's null-`neighborSite` halfedge) or the sharing
/// neighbour belongs to a different disk — river included.
fn border_segments(cells: &[ClusteredCell], adjacency: &Adjacency) -> Vec<BorderSegment> {
    let mut segs = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        if cell.disk_id == RIVER || cell.cell.polygon.len() < 2 {
            continue;
        }
        let n = cell.cell.polygon.len();
        for k in 0..n {
            let from = cell.cell.polygon[k];
            let to = cell.cell.polygon[(k + 1) % n];
            if points_close(from, to, MERGE_EPS) {
                continue; // degenerate zero-length edge
            }
            let is_border = match shared_edge_neighbour(cells, adjacency, i, from, to) {
                None => true,
                Some(j) => cells[j].disk_id != cell.disk_id,
            };
            if is_border {
                segs.push(BorderSegment { cell: i, from, to });
            }
        }
    }
    segs
}

/// The neighbour cell sharing the full edge `(from, to)` with cell `i`, if
/// any. Shared-edge cells share both endpoints as polygon vertices (clip
/// intersections land in both polygons), so checking adjacent cells for both
/// endpoints is exact; point-only corner neighbours fail the second check.
fn shared_edge_neighbour(
    cells: &[ClusteredCell],
    adjacency: &Adjacency,
    i: usize,
    from: Pt,
    to: Pt,
) -> Option<usize> {
    adjacency.neighbors(i).iter().copied().find(|&j| {
        let polygon = &cells[j].cell.polygon;
        polygon.iter().any(|v| points_close(*v, from, MERGE_EPS))
            && polygon.iter().any(|v| points_close(*v, to, MERGE_EPS))
    })
}

/// v1 `getDiskBorderHalfedgeCounts` as a free function (the optimizer needs
/// it without a full [`DiskAnalyzer`]).
pub fn border_edge_counts(
    cells: &[ClusteredCell],
    adjacency: &Adjacency,
) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for seg in border_segments(cells, adjacency) {
        *counts.entry(cells[seg.cell].disk_id.clone()).or_insert(0) += 1;
    }
    counts
}

/// Chain segments into polylines (v1 `chainSegmentsIntoPaths`): from each
/// unvisited start segment, extend forward while an unvisited segment starts
/// at the head, then backward while one ends at the tail; a chain whose ends
/// meet is closed.
fn chain_segments(segments: &[(Pt, Pt)]) -> Vec<BorderPath> {
    let mut paths = Vec::new();
    let mut visited = vec![false; segments.len()];
    for start in 0..segments.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut verts = vec![segments[start].0, segments[start].1];
        // Forward: append while an unvisited segment starts at the head.
        loop {
            let head = *verts.last().unwrap();
            let Some(next) = segments
                .iter()
                .enumerate()
                .find(|(s, (a, _))| !visited[*s] && points_close(*a, head, CHAIN_EPS))
                .map(|(s, _)| s)
            else {
                break;
            };
            visited[next] = true;
            verts.push(segments[next].1);
        }
        // Backward: prepend while an unvisited segment ends at the tail.
        loop {
            let tail = verts[0];
            let Some(prev) = segments
                .iter()
                .enumerate()
                .find(|(s, (_, b))| !visited[*s] && points_close(*b, tail, CHAIN_EPS))
                .map(|(s, _)| s)
            else {
                break;
            };
            visited[prev] = true;
            verts.insert(0, segments[prev].0);
        }
        let closed = points_close(verts[0], *verts.last().unwrap(), CHAIN_EPS);
        paths.push(BorderPath {
            vertices: verts,
            closed,
        });
    }
    paths
}
