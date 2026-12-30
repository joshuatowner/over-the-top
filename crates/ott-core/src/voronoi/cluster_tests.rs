//! T32 gates (cluster side): capacity-proportional targets, the edge-
//! proportional assigner, eroding-river carving, the optimizer's best-of
//! selection, and used-cell marking.

use super::{
    edge_proportional_assign, eroding_river_assign, evaluate_run, filter_min_proportional_sites,
    mark_used_cells, optimizing_assign, target_cell_counts, ClusterRequest, ClusteredCell, Prng,
    RIVER, V1_OPTIMIZER_RUNS,
};
use crate::disk::PartitionInfo;
use crate::voronoi::{build_adjacency, build_diagram, Adjacency, Bbox, Cell, Diagram, Site};

/// Fixed seed so every clustering in these tests reproduces bit-for-bit.
const SEED: u64 = 0x5EED;

fn part(label: &str, capacity: u64, usage_percent: f32) -> PartitionInfo {
    PartitionInfo {
        label: label.to_owned(),
        // DF1: the clustering pipeline never reads the mount point (it is
        // the row-hover key's second half, UI-side only).
        mount_point: String::new(),
        fs_type: "ext4".to_owned(),
        capacity,
        usage: (capacity as f64 * f64::from(usage_percent) / 100.0) as u64,
        usage_percent,
        inodes_pct: None,
    }
}

/// A cell with only a site (assigners never read polygons; the adjacency is
/// supplied explicitly in synthetic tests).
fn bare(id: usize, x: f64, y: f64, disk_id: &str) -> ClusteredCell {
    ClusteredCell {
        cell: Cell {
            site: Site { id, x, y },
            polygon: Vec::new(),
        },
        disk_id: disk_id.to_owned(),
        is_used: false,
    }
}

/// 12-site 3×4 grid diagram (all cells non-empty) in a 400×400 box.
fn grid_diagram() -> (Diagram, Adjacency) {
    let xs = [80.0, 200.0, 320.0];
    let ys = [60.0, 150.0, 250.0, 340.0];
    let mut sites = Vec::new();
    for (row, &y) in ys.iter().enumerate() {
        for (col, &x) in xs.iter().enumerate() {
            sites.push(Site {
                id: row * 3 + col,
                x,
                y,
            });
        }
    }
    let diagram = build_diagram(&sites, Bbox::new(0.0, 0.0, 400.0, 400.0));
    let adjacency = build_adjacency(&diagram);
    (diagram, adjacency)
}

#[test]
fn target_counts_round_capacity_proportions() {
    let partitions = vec![part("a", 750, 0.0), part("b", 250, 0.0)];
    let targets = target_cell_counts(&partitions, 100);
    assert_eq!(targets, vec![("a".to_owned(), 75), ("b".to_owned(), 25)]);
    // Rounding: 1/3 and 2/3 of 3 sites → 1 and 2 (JS Math.round half-up).
    let partitions = vec![part("a", 1, 0.0), part("b", 2, 0.0)];
    assert_eq!(
        target_cell_counts(&partitions, 3),
        vec![("a".to_owned(), 1), ("b".to_owned(), 2)]
    );
    // Zero total capacity degenerates to zero targets (v1 computes NaN,
    // which its `> 0` growth gate treats the same way).
    let partitions = vec![part("a", 0, 0.0), part("b", 0, 0.0)];
    assert_eq!(
        target_cell_counts(&partitions, 10),
        vec![("a".to_owned(), 0), ("b".to_owned(), 0)]
    );
}

#[test]
fn filter_min_proportional_sites_drops_small_volumes() {
    let partitions = vec![
        part("big", 900, 0.0),
        part("mid", 90, 0.0),
        part("tiny", 10, 0.0),
    ];
    let kept = filter_min_proportional_sites(&partitions, 100, 5);
    assert_eq!(
        kept.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
        ["big", "mid"]
    );
    // v1's divide-by-zero guard: zero total capacity drops everything.
    let zero = vec![part("a", 0, 0.0)];
    assert!(filter_min_proportional_sites(&zero, 100, 5).is_empty());
}

#[test]
fn edge_proportional_assigns_every_cell_once_deterministically() {
    let (diagram, adjacency) = grid_diagram();
    let partitions = vec![part("a", 300, 50.0), part("b", 100, 25.0)];
    let req = ClusterRequest {
        diagram: &diagram,
        adjacency: &adjacency,
        partitions: &partitions,
        num_sites: diagram.cells.len(),
        width: 400.0,
        height: 400.0,
        seed: SEED,
    };
    let run = || {
        let mut rng = Prng::new(req.seed);
        edge_proportional_assign(&req, &mut rng)
    };
    let result = run();
    assert_eq!(result, run(), "same seed must reproduce");
    assert_eq!(result.len(), diagram.cells.len());
    let mut ids: Vec<usize> = result.iter().map(|c| c.cell.site.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), result.len(), "every cell assigned exactly once");
    assert!(result.iter().all(|c| c.disk_id == "a" || c.disk_id == "b"));
    // 3:1 capacities → the large disk must dominate.
    let a_count = result.iter().filter(|c| c.disk_id == "a").count();
    assert!(a_count > result.len() / 2, "a got only {a_count}");
}

#[test]
fn edge_proportional_empty_partitions_assigns_nothing() {
    let (diagram, adjacency) = grid_diagram();
    let req = ClusterRequest {
        diagram: &diagram,
        adjacency: &adjacency,
        partitions: &[],
        num_sites: diagram.cells.len(),
        width: 400.0,
        height: 400.0,
        seed: SEED,
    };
    let mut rng = Prng::new(SEED);
    assert!(edge_proportional_assign(&req, &mut rng).is_empty());
}

#[test]
fn eroding_river_carves_borders_then_prunes_islands() {
    // Two chains a: 0-1-2-3 and b: 4-5-6-7 with a shared border column
    // 1-5 / 2-6: erosion turns {1,2,5,6} to river, splitting each disk into
    // islands; only the first-found largest survives per disk (v1 `>`).
    let adjacency = Adjacency::from_pairs(
        8,
        &[
            (0, 1),
            (1, 2),
            (2, 3),
            (4, 5),
            (5, 6),
            (6, 7),
            (1, 5),
            (2, 6),
        ],
    );
    let mut cells: Vec<ClusteredCell> = (0..4)
        .map(|i| bare(i, i as f64 * 10.0, 0.0, "a"))
        .chain((4..8).map(|i| bare(i, i as f64 * 10.0, 10.0, "b")))
        .collect();
    eroding_river_assign(&mut cells, &adjacency);
    let disks: Vec<&str> = cells.iter().map(|c| c.disk_id.as_str()).collect();
    assert_eq!(
        disks,
        ["a", "river", "river", "river", "b", "river", "river", "river"]
    );

    // No borders at all: the smaller island still becomes river.
    let adjacency = Adjacency::from_pairs(5, &[(0, 1), (1, 2), (3, 4)]);
    let mut cells: Vec<ClusteredCell> = (0..5).map(|i| bare(i, 0.0, 0.0, "a")).collect();
    eroding_river_assign(&mut cells, &adjacency);
    let disks: Vec<&str> = cells.iter().map(|c| c.disk_id.as_str()).collect();
    assert_eq!(disks, ["a", "a", "a", "river", "river"]);
}

#[test]
fn optimizing_result_matches_the_best_of_its_runs() {
    let (diagram, adjacency) = grid_diagram();
    let partitions = vec![part("a", 300, 50.0), part("b", 100, 25.0)];
    let req = ClusterRequest {
        diagram: &diagram,
        adjacency: &adjacency,
        partitions: &partitions,
        num_sites: diagram.cells.len(),
        width: 400.0,
        height: 400.0,
        seed: SEED,
    };
    let result = optimizing_assign(&req, V1_OPTIMIZER_RUNS);
    assert_eq!(result.len(), diagram.cells.len());

    // Reproduce each run's seeded chain and compare scores: the optimizer
    // must return the lexicographically best (proportionality, blobbiness).
    let mut scores: Vec<(f64, f64)> = Vec::new();
    for run in 0..V1_OPTIMIZER_RUNS {
        let mut rng = Prng::new(req.seed.wrapping_add(1 + run as u64));
        let mut cells = edge_proportional_assign(&req, &mut rng);
        eroding_river_assign(&mut cells, req.adjacency);
        scores.push(evaluate_run(
            &cells,
            req.adjacency,
            req.partitions,
            req.num_sites,
        ));
    }
    let best = scores
        .iter()
        .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .copied()
        .unwrap();
    let result_score = evaluate_run(&result, req.adjacency, req.partitions, req.num_sites);
    assert_eq!(result_score, best);
}

#[test]
fn mark_used_cells_floor_percent_and_determinism() {
    let mut cells: Vec<ClusteredCell> = (0..10)
        .map(|i| bare(i, 0.0, 0.0, "a"))
        .chain((10..14).map(|i| bare(i, 0.0, 0.0, "b")))
        .chain((14..16).map(|i| bare(i, 0.0, 0.0, RIVER)))
        .chain([bare(16, 0.0, 0.0, "c")])
        .collect();
    let partitions = vec![part("a", 100, 55.0), part("b", 100, 100.0)];
    mark_used_cells(&mut cells, &partitions, &mut Prng::new(7));
    let used = |disk: &str| {
        cells
            .iter()
            .filter(|c| c.disk_id == disk && c.is_used)
            .count()
    };
    assert_eq!(used("a"), 5, "floor(10 · 55%) = 5");
    assert_eq!(used("b"), 4, "100% marks every cell");
    assert_eq!(used("c"), 0, "disk without a partition counts as 0%");
    assert!(cells[14..16].iter().all(|c| !c.is_used), "river never used");

    // Same seed → identical used pattern; different seeds diverge (a 5-of-10
    // subset drawn from a shuffle is seed-sensitive with overwhelming odds).
    let pattern = |seed: u64| {
        let mut cells: Vec<ClusteredCell> = (0..10).map(|i| bare(i, 0.0, 0.0, "a")).collect();
        mark_used_cells(&mut cells, &partitions, &mut Prng::new(seed));
        cells.iter().map(|c| c.is_used).collect::<Vec<_>>()
    };
    assert_eq!(pattern(1), pattern(1));
    assert!(
        (2..8).any(|s| pattern(s) != pattern(1)),
        "shuffled used sets must vary across seeds"
    );
}
