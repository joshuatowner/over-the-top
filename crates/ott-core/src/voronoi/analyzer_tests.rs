//! T32 gates (analyzer side): edge-level adjacency, component centroids,
//! border tracing/chaining, and the full v1-scale clustering pipeline.

use super::{
    border_edge_counts, build_adjacency, build_diagram, clip_to_disk, generate_sites,
    lloyd_relaxation, mark_used_cells, optimizing_assign, v1_disk_site_config, Adjacency, Bbox,
    Cell, ClusterRequest, ClusteredCell, Diagram, DiskAnalyzer, Prng, Site, RIVER,
    V1_OPTIMIZER_RUNS, V1_RELAXATION_ITERATIONS, V1_VISIBLE_RADIUS,
};

/// Fixed seed so every diagram in these tests reproduces bit-for-bit.
const SEED: u64 = 0x0DEAD;

/// Four quadrant cells (sites at the quadrant centers) in a 400×400 box.
fn quadrant_diagram() -> Diagram {
    let sites = [
        Site {
            id: 0,
            x: 100.0,
            y: 100.0,
        },
        Site {
            id: 1,
            x: 300.0,
            y: 100.0,
        },
        Site {
            id: 2,
            x: 100.0,
            y: 300.0,
        },
        Site {
            id: 3,
            x: 300.0,
            y: 300.0,
        },
    ];
    build_diagram(&sites, Bbox::new(0.0, 0.0, 400.0, 400.0))
}

fn clustered(diagram: &Diagram, disks: &[&str]) -> Vec<ClusteredCell> {
    diagram
        .cells
        .iter()
        .zip(disks)
        .map(|(cell, disk)| ClusteredCell {
            cell: cell.clone(),
            disk_id: (*disk).to_owned(),
            is_used: false,
        })
        .collect()
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn adjacency_links_shared_edges_not_corner_contacts() {
    // The four quadrants meet at the center point, but only the four
    // orthogonal pairs share a full edge — v1's halfedge graph has exactly
    // those links (point-only 4-way contact must not connect diagonals).
    let diagram = quadrant_diagram();
    let adjacency = build_adjacency(&diagram);
    let links = |a: usize, b: usize| adjacency.neighbors(a).contains(&b);
    assert!(links(0, 1) && links(1, 0), "adjacency is symmetric");
    assert!(links(0, 2) && links(1, 3) && links(2, 3));
    assert!(!links(0, 3) && !links(1, 2), "diagonal point-contact only");
    assert_eq!(adjacency.neighbors(0), [1, 2]);

    // The explicit-pairs helper matches the built graph on the same input.
    let manual = Adjacency::from_pairs(4, &[(0, 1), (0, 2), (1, 3), (2, 3)]);
    assert_eq!(manual, adjacency);
}

#[test]
fn component_centroids_average_largest_component_sites() {
    // Disk "a": connected triangle {0,1,2} plus an isolated cell {3}; the
    // centroid must ignore the island (v1 largest-component rule). Disk "b"
    // is a single cell. River cells never contribute.
    let cells = vec![
        clustered_cell_at(0, 0.0, 0.0, "a"),
        clustered_cell_at(1, 2.0, 0.0, "a"),
        clustered_cell_at(2, 2.0, 2.0, "a"),
        clustered_cell_at(3, 100.0, 100.0, "a"),
        clustered_cell_at(4, 50.0, 50.0, "b"),
        clustered_cell_at(5, 9.0, 9.0, RIVER),
    ];
    let adjacency = Adjacency::from_pairs(6, &[(0, 1), (1, 2)]);
    let analyzer = DiskAnalyzer::new(&cells, &adjacency);
    let centroids = analyzer.component_centroids();
    let a = centroids["a"];
    assert!(approx(a.x, 4.0 / 3.0) && approx(a.y, 2.0 / 3.0));
    let b = centroids["b"];
    assert!(approx(b.x, 50.0) && approx(b.y, 50.0));
    assert_eq!(centroids.len(), 2, "river contributes no centroid");
}

fn clustered_cell_at(id: usize, x: f64, y: f64, disk: &str) -> ClusteredCell {
    ClusteredCell {
        cell: Cell {
            site: Site { id, x, y },
            polygon: Vec::new(),
        },
        disk_id: disk.to_owned(),
        is_used: false,
    }
}

#[test]
fn border_paths_chain_into_one_closed_loop_per_disk() {
    // Top pair = disk "a", bottom pair = disk "b": each disk's border is a
    // single closed rectangle around the top/bottom half of the box, with
    // the mid-line vertices where the cells meet.
    let diagram = quadrant_diagram();
    let adjacency = build_adjacency(&diagram);
    let cells = clustered(&diagram, &["a", "a", "b", "b"]);
    let analyzer = DiskAnalyzer::new(&cells, &adjacency);

    let borders = analyzer.border_paths();
    assert_eq!(borders.len(), 2);
    for (disk, expected) in [
        (
            "a",
            [
                (0.0, 0.0),
                (200.0, 0.0),
                (400.0, 0.0),
                (400.0, 200.0),
                (200.0, 200.0),
                (0.0, 200.0),
            ],
        ),
        (
            "b",
            [
                (0.0, 200.0),
                (200.0, 200.0),
                (400.0, 200.0),
                (400.0, 400.0),
                (200.0, 400.0),
                (0.0, 400.0),
            ],
        ),
    ] {
        let paths = &borders[disk];
        assert_eq!(
            paths.len(),
            1,
            "disk {disk} border must chain into one path"
        );
        let path = &paths[0];
        assert!(path.closed, "disk {disk} border loop must close");
        // 6 unique corners + the repeated closing vertex.
        assert_eq!(path.vertices.len(), 7);
        assert!(
            approx(path.vertices[0].x, path.vertices[6].x)
                && approx(path.vertices[0].y, path.vertices[6].y)
        );
        let mut verts: Vec<(f64, f64)> = path.vertices[..6].iter().map(|p| (p.x, p.y)).collect();
        verts.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap()
                .then(a.1.partial_cmp(&b.1).unwrap())
        });
        let mut want: Vec<(f64, f64)> = expected.to_vec();
        want.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap()
                .then(a.1.partial_cmp(&b.1).unwrap())
        });
        assert_eq!(verts, want, "disk {disk} border vertices");
    }

    // Each half-box border runs along 2 box edges + 1 mid edge per cell:
    // 3 border edges per cell × 2 cells = 6 per disk.
    let counts = border_edge_counts(&cells, &adjacency);
    assert_eq!(counts["a"], 6);
    assert_eq!(counts["b"], 6);
    let analyzer_counts = analyzer.border_edge_counts();
    assert_eq!(analyzer_counts, counts);
}

#[test]
fn v1_scale_pipeline_clusters_rivers_borders_and_marks_used_deterministically() {
    // Full production pipeline (v1 `diskDisplay.tsx`): 1016 sites → relax 5
    // → clip r=180 → 3-disk optimizer chain → used-cell marking.
    let cfg = v1_disk_site_config();
    let bbox = Bbox::new(0.0, 0.0, 400.0, 400.0);
    let relaxed = lloyd_relaxation(&generate_sites(&cfg, SEED), bbox, V1_RELAXATION_ITERATIONS);
    let diagram = clip_to_disk(&relaxed, cfg.center, V1_VISIBLE_RADIUS);
    let adjacency = build_adjacency(&diagram);
    let partitions = vec![
        part("sdb2", 1_800_000_000_000, 93.9),
        part("nvme0n1p6", 745_600_000_000, 64.1),
        part("sda1", 50_000_000_000, 10.0),
    ];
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

    // Every cell assigned exactly once; rivers exist between the disks.
    assert_eq!(result.len(), diagram.cells.len());
    let mut ids: Vec<usize> = result.iter().map(|c| c.cell.site.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), result.len());
    assert!(
        result.iter().any(|c| c.disk_id == RIVER),
        "borders must erode"
    );
    for disk in ["sdb2", "nvme0n1p6", "sda1"] {
        assert!(
            result.iter().any(|c| c.disk_id == disk),
            "{disk} lost all cells"
        );
    }

    // Analyzer output: centroids for every disk, chained borders per disk.
    let analyzer = DiskAnalyzer::new(&result, &adjacency);
    let centroids = analyzer.component_centroids();
    for disk in ["sdb2", "nvme0n1p6", "sda1"] {
        assert!(centroids.contains_key(disk), "{disk} missing a centroid");
    }
    let borders = analyzer.border_paths();
    assert!(!borders.is_empty());
    assert!(borders.values().all(|paths| !paths.is_empty()));

    // Determinism: identical reruns, and seeded used-cell marking matches.
    assert_eq!(result, optimizing_assign(&req, V1_OPTIMIZER_RUNS));
    let mut used_a = result.clone();
    let mut used_b = result.clone();
    mark_used_cells(&mut used_a, &partitions, &mut Prng::new(9));
    mark_used_cells(&mut used_b, &partitions, &mut Prng::new(9));
    assert_eq!(used_a, used_b);
    let total: usize = used_a.iter().map(|c| usize::from(c.is_used)).sum();
    assert!(total > 0, "mock usage must light some cells");
}

fn part(label: &str, capacity: u64, usage_percent: f32) -> crate::disk::PartitionInfo {
    crate::disk::PartitionInfo {
        label: label.to_owned(),
        // DF1: UI-side hover key only; the analyzer never reads it.
        mount_point: String::new(),
        fs_type: "ext4".to_owned(),
        capacity,
        usage: (capacity as f64 * f64::from(usage_percent) / 100.0) as u64,
        usage_percent,
        inodes_pct: None,
    }
}
