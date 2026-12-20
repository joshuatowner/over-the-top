//! T31: Lloyd relaxation + circular clip — ports of v1 `performRelaxation`
//! and `filterOuterCells` (`diagramGenerator.ts`).

use super::diagram::{build_diagram, Bbox, Diagram};
use super::sites::{Pt, Site};

/// v1 `diskDisplay.tsx`: `relaxationIterations = 5`.
pub const V1_RELAXATION_ITERATIONS: usize = 5;

/// v1 `diskDisplay.tsx`: `visibleRadius = (internalResolution / 2) * 0.9` = 180.
pub const V1_VISIBLE_RADIUS: f64 = 180.0;

/// Shoelace centroid of a closed vertex ring (v1 `performRelaxation`'s
/// inline formula); `None` for empty or zero-area rings.
pub fn polygon_centroid(polygon: &[Pt]) -> Option<Pt> {
    let (mut cx, mut cy, mut area2) = (0.0, 0.0, 0.0);
    let n = polygon.len();
    for k in 0..n {
        let p = polygon[k];
        let q = polygon[(k + 1) % n];
        let f = p.x * q.y - q.x * p.y;
        cx += (p.x + q.x) * f;
        cy += (p.y + q.y) * f;
        area2 += f;
    }
    if area2 == 0.0 {
        return None;
    }
    Some(Pt::new(cx / (3.0 * area2), cy / (3.0 * area2)))
}

/// Lloyd relaxation (v1 `performRelaxation`): `iterations` rounds of moving
/// every site to its cell's centroid, returning the final diagram. Sites with
/// empty/degenerate cells keep their position (v1's `numPoints !== 0` guard).
pub fn lloyd_relaxation(sites: &[Site], bbox: Bbox, iterations: usize) -> Diagram {
    let mut sites = sites.to_vec();
    let mut diagram = build_diagram(&sites, bbox);
    for _ in 0..iterations {
        sites = diagram
            .cells
            .iter()
            .map(|cell| {
                let next =
                    polygon_centroid(&cell.polygon).unwrap_or(Pt::new(cell.site.x, cell.site.y));
                Site {
                    id: cell.site.id,
                    x: next.x,
                    y: next.y,
                }
            })
            .collect();
        diagram = build_diagram(&sites, bbox);
    }
    diagram
}

/// Circular clip (v1 `filterOuterCells`): keep cells whose every vertex lies
/// within `radius` of `center`. Rim-straddling cells drop out whole, which is
/// what gives the v1 blob its jagged rim (`reference/disk_voronoi.png`);
/// empty-polygon cells survive, matching v1's vacuous all-inside check.
pub fn clip_to_disk(diagram: &Diagram, center: Pt, radius: f64) -> Diagram {
    let r2 = radius * radius;
    let cells = diagram
        .cells
        .iter()
        .filter(|cell| {
            cell.polygon.iter().all(|p| {
                let dx = p.x - center.x;
                let dy = p.y - center.y;
                dx * dx + dy * dy <= r2
            })
        })
        .cloned()
        .collect();
    Diagram { cells }
}
