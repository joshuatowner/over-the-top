//! T32: the v1 disk-blob assigner chain — `EdgeProportional → ErodingRiver
//! → Optimizing` (`src/ts/ui/util/voronoi/clustering/**`) plus the
//! `diskDisplay.tsx` capacity-proportional counts and used-cell marking.
//! v1's `Math.random()` becomes the seeded [`Prng`] so runs reproduce.

use std::collections::{BTreeMap, VecDeque};

use super::adjacency::Adjacency;
use super::analyzer;
use super::diagram::{Cell, Diagram};
use super::prng::Prng;
use super::sites::{Pt, Site};
use crate::disk::PartitionInfo;

/// v1 river sentinel: border cells eroded away from every disk.
pub const RIVER: &str = "river";

/// v1 `OptimizingAssigner` default `numRuns`.
pub const V1_OPTIMIZER_RUNS: usize = 3;

/// One clustered cell (v1 `ClusteredCell` = `VoiCell` + `diskId` + `isUsed`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClusteredCell {
    /// Underlying Voronoi cell (site + polygon).
    pub cell: Cell,
    /// Partition label this cell belongs to, or [`RIVER`].
    pub disk_id: String,
    /// Set by [`mark_used_cells`]: the cell counts as used disk space.
    pub is_used: bool,
}

/// Everything the assigner chain needs (v1 `assignCells` arguments bundled
/// to stay under the workspace `too_many_arguments` lint).
pub struct ClusterRequest<'a> {
    /// Clipped diagram to cluster; `adjacency` indices align with its cells.
    pub diagram: &'a Diagram,
    /// Neighbour graph over `diagram` cell indices.
    pub adjacency: &'a Adjacency,
    /// Partitions to spread over the cells (v1 filters to ≥5 sites first).
    pub partitions: &'a [PartitionInfo],
    /// Site count v1 passes: `filteredDiagram.cells.length`.
    pub num_sites: usize,
    /// Internal-resolution width (v1 `internalResolution`; edge-band center).
    pub width: f64,
    /// Internal-resolution height.
    pub height: f64,
    /// Seed for the per-run PRNG streams (replaces v1 `Math.random()`).
    pub seed: u64,
}

/// Capacity-proportional target cell counts (v1
/// `Math.round(capacity / totalCapacity * numSites)`), in partition order.
/// Zero total capacity degenerates to all-zero targets (v1 would compute
/// NaN, which its `> 0` growth gate also treats as zero).
pub fn target_cell_counts(partitions: &[PartitionInfo], num_sites: usize) -> Vec<(String, usize)> {
    let total: f64 = partitions.iter().map(|p| p.capacity as f64).sum();
    partitions
        .iter()
        .map(|p| {
            let target = if total > 0.0 {
                (p.capacity as f64 / total * num_sites as f64).round() as usize
            } else {
                0
            };
            (p.label.clone(), target)
        })
        .collect()
}

/// v1 `diskDisplay.tsx`: drop partitions whose proportional site share is
/// below `min_sites` (v1 uses 5) so tiny volumes never get a blob; a zero
/// total capacity drops everything (v1's divide-by-zero guard).
pub fn filter_min_proportional_sites(
    partitions: &[PartitionInfo],
    num_sites: usize,
    min_sites: usize,
) -> Vec<PartitionInfo> {
    let total: u64 = partitions.iter().map(|p| p.capacity).sum();
    if total == 0 {
        return Vec::new();
    }
    partitions
        .iter()
        .filter(|p| p.capacity as f64 / total as f64 * num_sites as f64 >= min_sites as f64)
        .cloned()
        .collect()
}

/// Squared distance between two sites (ordering-only comparisons).
fn dist2(a: &Site, b: &Site) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

/// Wrapped angular distance in `[0, π]` (v1's `-PI/PI` angle-wrap handling).
fn angle_diff(a: f64, b: f64) -> f64 {
    let mut d = (a - b).abs();
    if d > std::f64::consts::PI {
        d = std::f64::consts::TAU - d;
    }
    d
}

/// Mutable state of [`edge_proportional_assign`] (v1's closure-captured
/// maps/sets; `BTreeMap`/`VecDeque` keep iteration deterministic).
struct EdgeState {
    assigned: Vec<bool>,
    targets: BTreeMap<String, usize>,
    queues: BTreeMap<String, VecDeque<usize>>,
    /// One slot per diagram cell, filled at assign time: the returned cells
    /// stay index-aligned with `diagram` because [`Adjacency`] (and therefore
    /// erosion, pruning and the analyzer) indexes by diagram position.
    result: Vec<Option<ClusteredCell>>,
}

impl EdgeState {
    fn new(req: &ClusterRequest) -> Self {
        let mut targets = BTreeMap::new();
        let mut queues = BTreeMap::new();
        for (label, count) in target_cell_counts(req.partitions, req.num_sites) {
            targets.insert(label.clone(), count);
            queues.insert(label, VecDeque::new());
        }
        Self {
            assigned: vec![false; req.diagram.cells.len()],
            targets,
            queues,
            result: vec![None; req.diagram.cells.len()],
        }
    }

    fn remaining(&self) -> usize {
        self.assigned.iter().filter(|&&a| !a).count()
    }

    /// Assign cell `ci` to `disk_id` (v1 assigns at dequeue time), spend one
    /// target, and queue its still-unassigned neighbours for later growth.
    fn assign(&mut self, req: &ClusterRequest, ci: usize, disk_id: &str) {
        self.assigned[ci] = true;
        if let Some(t) = self.targets.get_mut(disk_id) {
            *t = t.saturating_sub(1);
        }
        self.result[ci] = Some(ClusteredCell {
            cell: req.diagram.cells[ci].clone(),
            disk_id: disk_id.to_owned(),
            is_used: false,
        });
        if let Some(queue) = self.queues.get_mut(disk_id) {
            for &n in req.adjacency.neighbors(ci) {
                if !self.assigned[n] {
                    queue.push_back(n);
                }
            }
        }
    }
}

/// Sites in the outer 80–100% radius band, sorted by angle (v1
/// `identifyEdgeCells`; the stable sort keeps diagram order on angle ties).
fn identify_edge_cells(req: &ClusterRequest) -> Vec<(usize, f64)> {
    let center = Pt::new(req.width / 2.0, req.height / 2.0);
    let radius = req.width.min(req.height) / 2.0;
    let mut edge: Vec<(usize, f64)> = req
        .diagram
        .cells
        .iter()
        .enumerate()
        .filter_map(|(i, cell)| {
            let dx = cell.site.x - center.x;
            let dy = cell.site.y - center.y;
            let d = (dx * dx + dy * dy).sqrt();
            (d >= radius * 0.8 && d <= radius).then(|| (i, dy.atan2(dx)))
        })
        .collect();
    edge.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    edge
}

/// Seed each partition's growth queue near its capacity-proportional arc
/// (v1 `placeSeedCells`: starts at `-PI`, candidates within π/8 of the arc
/// center, seeded uniform pick, fallback = closest unassigned edge cell).
fn place_seed_cells(
    req: &ClusterRequest,
    edge_cells: &[(usize, f64)],
    rng: &mut Prng,
    state: &mut EdgeState,
) {
    let total: f64 = req.partitions.iter().map(|p| p.capacity as f64).sum();
    if total <= 0.0 {
        return; // v1: NaN spans select no candidates → no seeds
    }
    let mut current_angle = -std::f64::consts::PI;
    for p in req.partitions {
        if state.remaining() == 0 {
            return;
        }
        let span = p.capacity as f64 / total * std::f64::consts::TAU;
        let target_angle = current_angle + span / 2.0;
        if let Some(ci) = pick_seed_cell(edge_cells, target_angle, &state.assigned, rng) {
            if let Some(queue) = state.queues.get_mut(&p.label) {
                queue.push_back(ci);
            }
        }
        current_angle += span;
    }
}

/// One seed cell for a partition arc: uniform candidate pick (seeded) or the
/// closest unassigned edge cell by wrapped angular distance.
fn pick_seed_cell(
    edge_cells: &[(usize, f64)],
    target_angle: f64,
    assigned: &[bool],
    rng: &mut Prng,
) -> Option<usize> {
    let tolerance = std::f64::consts::PI / 8.0;
    let candidates: Vec<usize> = edge_cells
        .iter()
        .filter(|(ci, angle)| !assigned[*ci] && angle_diff(*angle, target_angle) <= tolerance)
        .map(|(ci, _)| *ci)
        .collect();
    if !candidates.is_empty() {
        let idx = (rng.next_f64() * candidates.len() as f64) as usize;
        return candidates.get(idx).copied();
    }
    edge_cells
        .iter()
        .filter(|(ci, _)| !assigned[*ci])
        .min_by(|a, b| {
            angle_diff(a.1, target_angle)
                .partial_cmp(&angle_diff(b.1, target_angle))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(ci, _)| *ci)
}

/// Round-robin BFS growth (v1 `growPartitions`): one dequeue per partition
/// per pass while a queue is non-empty and its target is unspent; cells
/// claimed by another partition in the meantime are skipped.
fn grow_partitions(req: &ClusterRequest, state: &mut EdgeState) {
    loop {
        let mut grew = false;
        for p in req.partitions {
            if state.targets.get(&p.label).copied().unwrap_or(0) == 0 {
                continue;
            }
            let queue_ready = state.queues.get(&p.label).is_some_and(|q| !q.is_empty());
            if !queue_ready {
                continue;
            }
            grew = true; // v1 `stillGrowing` set before the dequeue check
            if let Some(ci) = state.queues.get_mut(&p.label).and_then(VecDeque::pop_front) {
                if !state.assigned[ci] {
                    state.assign(req, ci, &p.label);
                }
            }
        }
        if !grew || state.remaining() == 0 {
            break;
        }
    }
}

/// Sweep unassigned cells to the disk of their closest assigned cell (v1
/// `handleRemainingUnassignedCells`; `assignedCells` grows during the sweep,
/// so later cells see earlier results — and `min_by` keeps first-on-tie like
/// v1's strict `<`).
fn handle_remaining(req: &ClusterRequest, state: &mut EdgeState) {
    let fallback = req.partitions[0].label.clone();
    for ci in 0..req.diagram.cells.len() {
        if state.assigned[ci] {
            continue;
        }
        let site = &req.diagram.cells[ci].site;
        let disk_id = state
            .result
            .iter()
            .flatten()
            .min_by(|a, b| {
                dist2(&a.cell.site, site)
                    .partial_cmp(&dist2(&b.cell.site, site))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map_or_else(|| fallback.clone(), |a| a.disk_id.clone());
        state.result[ci] = Some(ClusteredCell {
            cell: req.diagram.cells[ci].clone(),
            disk_id,
            is_used: false,
        });
        state.assigned[ci] = true;
    }
}

/// Stage 1 (v1 `EdgeProportionalAssigner`): seed growth queues on the
/// outer edge band per capacity-proportional arc, flood-grow them toward
/// their rounded target counts, then assign leftovers by proximity. Every
/// cell is assigned exactly once (empty partitions → empty result, matching
/// v1 dropping cells with no disk to fall back to).
pub fn edge_proportional_assign(req: &ClusterRequest, rng: &mut Prng) -> Vec<ClusteredCell> {
    if req.partitions.is_empty() {
        return Vec::new();
    }
    let mut state = EdgeState::new(req);
    let edge_cells = identify_edge_cells(req);
    place_seed_cells(req, &edge_cells, rng, &mut state);
    grow_partitions(req, &mut state);
    handle_remaining(req, &mut state);
    state.result.into_iter().flatten().collect()
}

/// Stage 2 (v1 `ErodingRiverAssigner`): turn cells on a disk border into
/// [`RIVER`] (2-cell-wide river, both sides), then demote every disk's
/// non-largest connected component to river as well.
pub fn eroding_river_assign(cells: &mut [ClusteredCell], adjacency: &Adjacency) {
    erode_borders(cells, adjacency);
    prune_to_largest_component(cells, adjacency);
}

/// Mark both sides of every between-disk border as river (v1: neighbors of
/// a different, non-river disk flag the pair; already-river cells are skip).
fn erode_borders(cells: &mut [ClusteredCell], adjacency: &Adjacency) {
    let mut to_erode = std::collections::BTreeSet::new();
    for (i, cell) in cells.iter().enumerate() {
        if cell.disk_id == RIVER {
            continue;
        }
        for &n in adjacency.neighbors(i) {
            if cells[n].disk_id != RIVER && cells[n].disk_id != cell.disk_id {
                to_erode.insert(i);
                to_erode.insert(n);
            }
        }
    }
    for i in to_erode {
        cells[i].disk_id = RIVER.to_owned();
    }
}

/// Keep only each disk's largest same-disk connected component; the rest
/// becomes river (v1's per-disk component sweep; strict `>` keeps the first
/// largest on ties, and cell order is the deterministic scan order).
fn prune_to_largest_component(cells: &mut [ClusteredCell], adjacency: &Adjacency) {
    let disks: std::collections::BTreeSet<String> = cells
        .iter()
        .map(|c| c.disk_id.clone())
        .filter(|d| d != RIVER)
        .collect();
    for disk in disks {
        let mut visited = std::collections::BTreeSet::new();
        let mut largest: Vec<usize> = Vec::new();
        for (i, cell) in cells.iter().enumerate() {
            if cell.disk_id != disk || visited.contains(&i) {
                continue;
            }
            let component = flood_component(cells, adjacency, i, &disk, &mut visited);
            if component.len() > largest.len() {
                largest = component;
            }
        }
        let keep: std::collections::BTreeSet<usize> = largest.into_iter().collect();
        for (i, cell) in cells.iter_mut().enumerate() {
            if cell.disk_id == disk && !keep.contains(&i) {
                cell.disk_id = RIVER.to_owned();
            }
        }
    }
}

/// Iterative DFS over same-disk neighbours (v1 `findConnectedComponent`).
fn flood_component(
    cells: &[ClusteredCell],
    adjacency: &Adjacency,
    start: usize,
    disk: &str,
    visited: &mut std::collections::BTreeSet<usize>,
) -> Vec<usize> {
    let mut stack = vec![start];
    visited.insert(start);
    let mut component = Vec::new();
    while let Some(cur) = stack.pop() {
        component.push(cur);
        for &n in adjacency.neighbors(cur) {
            if cells[n].disk_id == disk && !visited.contains(&n) {
                visited.insert(n);
                stack.push(n);
            }
        }
    }
    component
}

/// v1 `RunEvaluation`'s score: `(proportionalityError, blobbinessScore)`.
/// Proportionality error is the sum of squared `(actual - target)` cell
/// counts; blobbiness sums `perimeter / √area` per disk (border halfedge
/// count over cell count) and penalizes empty disks with `INFINITY`.
pub fn evaluate_run(
    cells: &[ClusteredCell],
    adjacency: &Adjacency,
    partitions: &[PartitionInfo],
    num_sites: usize,
) -> (f64, f64) {
    let targets = target_cell_counts(partitions, num_sites);
    let mut actual: BTreeMap<&str, usize> = BTreeMap::new();
    for cell in cells {
        if cell.disk_id != RIVER {
            *actual.entry(cell.disk_id.as_str()).or_insert(0) += 1;
        }
    }
    let proportionality_error: f64 = targets
        .iter()
        .map(|(label, target)| {
            let diff = *actual.get(label.as_str()).unwrap_or(&0) as f64 - *target as f64;
            diff * diff
        })
        .sum();
    let borders = analyzer::border_edge_counts(cells, adjacency);
    let blobbiness: f64 = targets
        .iter()
        .map(|(label, _)| {
            let area = *actual.get(label.as_str()).unwrap_or(&0);
            if area > 0 {
                *borders.get(label.as_str()).unwrap_or(&0) as f64 / (area as f64).sqrt()
            } else {
                f64::INFINITY
            }
        })
        .sum();
    (proportionality_error, blobbiness)
}

/// Stage 3 (v1 `OptimizingAssigner`): run the wrapped chain
/// (`EdgeProportional → ErodingRiver`) `num_runs` times with independent
/// seeded RNG streams and keep the run with the lowest
/// `(proportionalityError, blobbinessScore)` (v1 sorts then takes `[0]`;
/// the strict `<` below keeps the first best on ties, like JS stable sort).
/// `num_runs == 0` yields an empty result (v1 would index `runResults[0]`).
pub fn optimizing_assign(req: &ClusterRequest, num_runs: usize) -> Vec<ClusteredCell> {
    let mut best: Option<((f64, f64), Vec<ClusteredCell>)> = None;
    for run in 0..num_runs {
        let mut rng = Prng::new(req.seed.wrapping_add(1 + run as u64));
        let mut cells = edge_proportional_assign(req, &mut rng);
        eroding_river_assign(&mut cells, req.adjacency);
        let score = evaluate_run(&cells, req.adjacency, req.partitions, req.num_sites);
        let keep = match &best {
            None => true,
            Some((best_score, _)) => score < *best_score,
        };
        if keep {
            best = Some((score, cells));
        }
    }
    best.map_or_else(Vec::new, |(_, cells)| cells)
}

/// v1 `diskDisplay.tsx` used-cell pass: per disk, deterministically shuffle
/// the cells (seeded Fisher–Yates, v1 `shuffleArray`) and mark the first
/// `floor(count · usagePercent / 100)` as used. River cells are skipped;
/// disks without a matching partition count as 0% used.
pub fn mark_used_cells(cells: &mut [ClusteredCell], partitions: &[PartitionInfo], rng: &mut Prng) {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, cell) in cells.iter().enumerate() {
        if cell.disk_id != RIVER {
            groups.entry(cell.disk_id.clone()).or_default().push(i);
        }
    }
    for (label, mut idxs) in groups {
        shuffle_indices(&mut idxs, rng);
        let percent = partitions
            .iter()
            .find(|p| p.label == label)
            .map_or(0.0, |p| f64::from(p.usage_percent));
        let active = (idxs.len() as f64 * percent / 100.0).floor() as usize;
        for &i in idxs.iter().take(active) {
            cells[i].is_used = true;
        }
    }
}

/// Seeded Fisher–Yates in v1 `shuffleArray` order (`i` descending,
/// `j = floor(rand · (i + 1))`).
fn shuffle_indices(idxs: &mut [usize], rng: &mut Prng) {
    for i in (1..idxs.len()).rev() {
        let j = (rng.next_f64() * (i + 1) as f64) as usize;
        idxs.swap(i, j);
    }
}
