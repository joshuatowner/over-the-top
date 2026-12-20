//! T30 gates: site counts, radial bounds, seed determinism, and the exact
//! Voronoi invariants (cells stay in the bbox and tile it without gaps or
//! overlaps).

use super::*;

/// Fixed seed so every diagram in these tests reproduces bit-for-bit.
const SEED: u64 = 0x0DEAD;

fn assert_area_tiles_bbox(diagram: &Diagram, bbox: Bbox) {
    let total: f64 = diagram.cells.iter().map(|c| polygon_area(&c.polygon)).sum();
    let expected = (bbox.xr - bbox.xl) * (bbox.yb - bbox.yt);
    // Cells partition the bbox; slack covers shoelace + sliver rounding.
    assert!(
        (total - expected).abs() < 1e-6,
        "tiling area {total} != {expected}"
    );
}

fn assert_vertices_in_bbox(diagram: &Diagram, bbox: Bbox) {
    // ±1e-9 slack: clipped intersections can land a few ulps past an edge.
    let (xl, xr) = (bbox.xl - 1e-9, bbox.xr + 1e-9);
    let (yt, yb) = (bbox.yt - 1e-9, bbox.yb + 1e-9);
    for cell in &diagram.cells {
        for p in &cell.polygon {
            assert!(
                (xl..=xr).contains(&p.x) && (yt..=yb).contains(&p.y),
                "vertex ({}, {}) escaped the bbox",
                p.x,
                p.y
            );
        }
    }
}

#[test]
fn prng_is_deterministic_and_in_unit_range() {
    let mut a = Prng::new(7);
    let mut b = Prng::new(7);
    for _ in 0..256 {
        let x = a.next_f64();
        assert!((0.0..1.0).contains(&x));
        assert_eq!(x, b.next_f64());
    }
    assert_ne!(Prng::new(7).next_u64(), Prng::new(8).next_u64());
}

#[test]
fn site_counts_and_sequential_ids() {
    let cfg = v1_disk_site_config();
    let sites = generate_sites(&cfg, SEED);
    assert_eq!(sites.len(), cfg.num_interior + cfg.num_boundary);
    assert!(sites.iter().enumerate().all(|(i, s)| s.id == i));
}

#[test]
fn interior_sites_stay_within_the_configured_radius() {
    let cfg = v1_disk_site_config();
    for s in generate_sites(&cfg, SEED).iter().take(cfg.num_interior) {
        let dx = s.x - cfg.center.x;
        let dy = s.y - cfg.center.y;
        let dist = (dx * dx + dy * dy).sqrt();
        assert!(dist <= cfg.radius + 1e-9, "interior site at r={dist}");
    }
}

#[test]
fn boundary_sites_lie_on_the_one_point_two_ring() {
    // v1 `addBoundarySites`: r = radius·1.2 (= 288 for the disk config),
    // evenly spaced from angle 0 — pins both the ring and the spacing.
    let cfg = v1_disk_site_config();
    let ring = cfg.radius * BOUNDARY_RADIUS_FACTOR;
    let sites = generate_sites(&cfg, SEED);
    for (k, s) in sites.iter().skip(cfg.num_interior).enumerate() {
        let angle = k as f64 / cfg.num_boundary as f64 * std::f64::consts::TAU;
        assert!((s.x - (cfg.center.x + ring * angle.cos())).abs() < 1e-9);
        assert!((s.y - (cfg.center.y + ring * angle.sin())).abs() < 1e-9);
    }
}

#[test]
fn site_generation_is_seed_deterministic() {
    let cfg = v1_disk_site_config();
    assert_eq!(generate_sites(&cfg, SEED), generate_sites(&cfg, SEED));
    assert_ne!(generate_sites(&cfg, SEED), generate_sites(&cfg, SEED ^ 1));
}

#[test]
fn polygon_area_matches_known_shapes() {
    let square = [
        Pt::new(0.0, 0.0),
        Pt::new(2.0, 0.0),
        Pt::new(2.0, 1.0),
        Pt::new(0.0, 1.0),
    ];
    assert!((polygon_area(&square) - 2.0).abs() < 1e-12);
    let triangle = [Pt::new(0.0, 0.0), Pt::new(1.0, 0.0), Pt::new(0.0, 1.0)];
    assert!((polygon_area(&triangle) - 0.5).abs() < 1e-12);
    assert!((polygon_area(&[]) - 0.0).abs() < 1e-12);
}

#[test]
fn empty_site_list_gives_an_empty_diagram() {
    let diagram = build_diagram(&[], Bbox::new(0.0, 0.0, 400.0, 400.0));
    assert!(diagram.cells.is_empty());
}

#[test]
fn single_site_cell_covers_the_whole_bbox() {
    let sites = [Site {
        id: 0,
        x: 200.0,
        y: 200.0,
    }];
    let diagram = build_diagram(&sites, Bbox::new(0.0, 0.0, 400.0, 400.0));
    assert_eq!(diagram.cells.len(), 1);
    assert_eq!(diagram.cells[0].polygon.len(), 4);
    assert_area_tiles_bbox(&diagram, Bbox::new(0.0, 0.0, 400.0, 400.0));
}

#[test]
fn two_sites_split_the_bbox_on_the_bisector() {
    let sites = [
        Site {
            id: 0,
            x: 0.0,
            y: 0.0,
        },
        Site {
            id: 1,
            x: 10.0,
            y: 0.0,
        },
    ];
    let bbox = Bbox::new(-10.0, -10.0, 10.0, 10.0);
    let diagram = build_diagram(&sites, bbox);
    let max_x0 = diagram.cells[0]
        .polygon
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_x1 = diagram.cells[1]
        .polygon
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    assert!((max_x0 - 5.0).abs() < 1e-9, "cell0 stops at the bisector");
    assert!((min_x1 - 5.0).abs() < 1e-9, "cell1 starts at the bisector");
    assert!((polygon_area(&diagram.cells[0].polygon) - 300.0).abs() < 1e-9);
    assert!((polygon_area(&diagram.cells[1].polygon) - 100.0).abs() < 1e-9);
}

#[test]
fn dominated_site_gets_an_empty_cell() {
    // Every bbox point is closer to site 1 than to site 0 → site 0's cell
    // clips away entirely (v1 renders nothing for halfedge-less cells).
    let sites = [
        Site {
            id: 0,
            x: 200.0,
            y: 50.0,
        },
        Site {
            id: 1,
            x: 50.0,
            y: 50.0,
        },
    ];
    let diagram = build_diagram(&sites, Bbox::new(0.0, 0.0, 100.0, 100.0));
    assert!(diagram.cells[0].polygon.is_empty());
    assert!((polygon_area(&diagram.cells[1].polygon) - 10000.0).abs() < 1e-9);
}

#[test]
fn seeded_diagram_cells_tile_the_bbox() {
    let cfg = SiteConfig {
        num_interior: 64,
        center: Pt::new(200.0, 200.0),
        radius: 150.0,
        num_boundary: 16,
    };
    let bbox = Bbox::new(0.0, 0.0, 400.0, 400.0);
    let diagram = build_diagram(&generate_sites(&cfg, SEED), bbox);
    assert_eq!(diagram.cells.len(), cfg.num_interior + cfg.num_boundary);
    assert_vertices_in_bbox(&diagram, bbox);
    assert_area_tiles_bbox(&diagram, bbox);
}

#[test]
fn v1_disk_scale_diagram_is_deterministic_and_tiles() {
    // Production config (v1 `diskDisplay.tsx`): 1000 + 16 sites in 400×400.
    let sites = generate_sites(&v1_disk_site_config(), SEED);
    let bbox = Bbox::new(0.0, 0.0, 400.0, 400.0);
    let diagram = build_diagram(&sites, bbox);
    assert_eq!(build_diagram(&sites, bbox), diagram);
    assert_eq!(diagram.cells.len(), 1016);
    assert_vertices_in_bbox(&diagram, bbox);
    assert_area_tiles_bbox(&diagram, bbox);
}

// ---- T31: Lloyd relaxation & circular clip ----

#[test]
fn centroid_matches_known_shapes_and_rejects_degenerate_rings() {
    let square = [
        Pt::new(0.0, 0.0),
        Pt::new(4.0, 0.0),
        Pt::new(4.0, 2.0),
        Pt::new(0.0, 2.0),
    ];
    let c = polygon_centroid(&square).unwrap();
    assert!((c.x - 2.0).abs() < 1e-12 && (c.y - 1.0).abs() < 1e-12);
    let triangle = [Pt::new(0.0, 0.0), Pt::new(3.0, 0.0), Pt::new(0.0, 3.0)];
    let c = polygon_centroid(&triangle).unwrap();
    assert!((c.x - 1.0).abs() < 1e-12 && (c.y - 1.0).abs() < 1e-12);
    assert!(polygon_centroid(&[]).is_none());
    // Collapsed ring: every cross term is 0 → v1's `numPoints !== 0` guard.
    assert!(polygon_centroid(&[Pt::new(0.0, 0.0), Pt::new(1.0, 1.0)]).is_none());
}

#[test]
fn lloyd_one_iteration_moves_sites_to_cell_centroids() {
    let bbox = Bbox::new(-10.0, -10.0, 10.0, 10.0);
    let sites = [
        Site {
            id: 0,
            x: 0.0,
            y: 0.0,
        },
        Site {
            id: 1,
            x: 10.0,
            y: 0.0,
        },
    ];
    let diagram = lloyd_relaxation(&sites, bbox, 1);
    // Bisector x=5 splits the bbox: cell0 rect [-10,5]×[-10,10] → (-2.5, 0),
    // cell1 rect [5,10]×[-10,10] → (7.5, 0).
    assert!((diagram.cells[0].site.x + 2.5).abs() < 1e-9);
    assert!(diagram.cells[0].site.y.abs() < 1e-9);
    assert!((diagram.cells[1].site.x - 7.5).abs() < 1e-9);
    assert!(diagram.cells[1].site.y.abs() < 1e-9);
}

#[test]
fn lloyd_keeps_dominated_sites_in_place() {
    // Site 0 is dominated (bisector x=125 lies outside the bbox), so its cell
    // is empty and relaxation must not move it (v1 keeps `cell.site`).
    let bbox = Bbox::new(0.0, 0.0, 100.0, 100.0);
    let sites = [
        Site {
            id: 0,
            x: 200.0,
            y: 50.0,
        },
        Site {
            id: 1,
            x: 50.0,
            y: 50.0,
        },
    ];
    let diagram = lloyd_relaxation(&sites, bbox, 2);
    assert_eq!(diagram.cells[0].site, sites[0]);
    assert!(diagram.cells[0].polygon.is_empty());
    assert!((diagram.cells[1].site.x - 50.0).abs() < 1e-9);
}

#[test]
fn lloyd_preserves_ids_and_bbox_tiling() {
    let cfg = SiteConfig {
        num_interior: 32,
        center: Pt::new(200.0, 200.0),
        radius: 150.0,
        num_boundary: 8,
    };
    let bbox = Bbox::new(0.0, 0.0, 400.0, 400.0);
    let sites = generate_sites(&cfg, SEED);
    let relaxed = lloyd_relaxation(&sites, bbox, 3);
    assert_eq!(relaxed.cells.len(), sites.len());
    assert!(relaxed
        .cells
        .iter()
        .enumerate()
        .all(|(i, c)| c.site.id == i));
    assert_vertices_in_bbox(&relaxed, bbox);
    assert_area_tiles_bbox(&relaxed, bbox);
}

#[test]
fn clip_keeps_inner_and_empty_cells_but_drops_rim_cells() {
    let inner = Cell {
        site: Site {
            id: 0,
            x: 5.0,
            y: 5.0,
        },
        polygon: vec![
            Pt::new(4.0, 4.0),
            Pt::new(6.0, 4.0),
            Pt::new(6.0, 6.0),
            Pt::new(4.0, 6.0),
        ],
    };
    let rim = Cell {
        site: Site {
            id: 1,
            x: 9.0,
            y: 5.0,
        },
        polygon: vec![
            Pt::new(8.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(8.0, 10.0),
        ],
    };
    let empty = Cell {
        site: Site {
            id: 2,
            x: 1.0,
            y: 1.0,
        },
        polygon: Vec::new(),
    };
    let diagram = Diagram {
        cells: vec![inner.clone(), rim.clone(), empty.clone()],
    };
    let clipped = clip_to_disk(&diagram, Pt::new(5.0, 5.0), 3.0);
    assert_eq!(clipped.cells, vec![inner, empty]);
}

#[test]
fn v1_relax_then_clip_pipeline_is_circular_and_deterministic() {
    let cfg = v1_disk_site_config();
    let bbox = Bbox::new(0.0, 0.0, 400.0, 400.0);
    let run = || {
        let relaxed = lloyd_relaxation(&generate_sites(&cfg, SEED), bbox, V1_RELAXATION_ITERATIONS);
        clip_to_disk(&relaxed, cfg.center, V1_VISIBLE_RADIUS)
    };
    let clipped = run();
    assert_eq!(clipped, run());
    assert!(!clipped.cells.is_empty());
    assert!(clipped.cells.len() < cfg.num_interior + cfg.num_boundary);
    for cell in &clipped.cells {
        for p in &cell.polygon {
            let dx = p.x - cfg.center.x;
            let dy = p.y - cfg.center.y;
            let dist = (dx * dx + dy * dy).sqrt();
            assert!(
                dist <= V1_VISIBLE_RADIUS + 1e-9,
                "vertex ({}, {}) escaped the r=180 clip",
                p.x,
                p.y
            );
        }
    }
}
