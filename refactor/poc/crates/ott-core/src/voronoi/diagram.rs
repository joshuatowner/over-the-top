//! Voronoi cell construction: each cell is the diagram bbox clipped by the
//! closer-to-own-site half-plane of every other site. v1 delegates this to
//! `voronoijs`; the exact O(n²) clip with a bbox quick-reject is fast enough
//! for v1's 1016-site disk diagrams and stays dependency-free.

use super::sites::Pt;
use super::sites::Site;

/// Axis-aligned clip rectangle (v1 `diagramGenerator.ts` `bbox`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bbox {
    /// Left edge (v1 `xl`).
    pub xl: f64,
    /// Top edge (v1 `yt`).
    pub yt: f64,
    /// Right edge (v1 `xr`).
    pub xr: f64,
    /// Bottom edge (v1 `yb`).
    pub yb: f64,
}

impl Bbox {
    /// Construct from edge coordinates.
    pub fn new(xl: f64, yt: f64, xr: f64, yb: f64) -> Self {
        Self { xl, yt, xr, yb }
    }

    /// Corner ring in a fixed winding order; clipped cells inherit it, so
    /// [`polygon_area`] is positive for every cell.
    fn corners(&self) -> [Pt; 4] {
        [
            Pt::new(self.xl, self.yt),
            Pt::new(self.xr, self.yt),
            Pt::new(self.xr, self.yb),
            Pt::new(self.xl, self.yb),
        ]
    }
}

/// One Voronoi region (v1 `VoiCell`): its site plus the polygon of bbox
/// area closest to it. `polygon` is empty when no part of the bbox is
/// closest to `site` (v1's blob chart skips such cells).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// The generator site owning this cell.
    pub site: Site,
    /// Convex polygon in [`Bbox::corners`] winding order.
    pub polygon: Vec<Pt>,
}

/// Full diagram: one cell per site, in input order (v1 `VoiDiagram`).
#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    /// Cells, indexed like the input site slice.
    pub cells: Vec<Cell>,
}

/// Build the Voronoi diagram of `sites` clipped to `bbox`. Deterministic;
/// cells tile `bbox` exactly (up to floating-point noise).
pub fn build_diagram(sites: &[Site], bbox: Bbox) -> Diagram {
    let mut cells = Vec::with_capacity(sites.len());
    let mut scratch: Vec<Pt> = Vec::new();
    for (i, site) in sites.iter().enumerate() {
        cells.push(Cell {
            site: *site,
            polygon: cell_polygon(sites, i, bbox, &mut scratch),
        });
    }
    Diagram { cells }
}

/// One cell: the bbox clipped by every other site's bisector half-plane.
fn cell_polygon(sites: &[Site], i: usize, bbox: Bbox, scratch: &mut Vec<Pt>) -> Vec<Pt> {
    let own = &sites[i];
    let mut polygon = bbox.corners().to_vec();
    let mut bounds = bbox;
    for (j, other) in sites.iter().enumerate() {
        if i == j {
            continue;
        }
        let hp = HalfPlane::from_sites(own, other);
        // Whole current polygon already on the kept side → clip is a no-op.
        if hp.box_fully_kept(&bounds) {
            continue;
        }
        if !hp.clip(&mut polygon, scratch) {
            return Vec::new(); // dominated: nothing in the bbox is closest here
        }
        bounds = polygon_bounds(&polygon);
    }
    polygon
}

/// Half-plane `{ p | n·p + c ≤ 0 }` — the side of a perpendicular bisector
/// closer to one site than the other.
struct HalfPlane {
    nx: f64,
    ny: f64,
    c: f64,
}

impl HalfPlane {
    /// Bisector half-plane keeping points closer to `own` than `other`.
    fn from_sites(own: &Site, other: &Site) -> Self {
        // |p-own|² ≤ |p-other|²  ⇔  2p·(other-own) + |own|² - |other|² ≤ 0
        Self {
            nx: 2.0 * (other.x - own.x),
            ny: 2.0 * (other.y - own.y),
            c: (own.x * own.x + own.y * own.y) - (other.x * other.x + other.y * other.y),
        }
    }

    /// Signed offset of `p`; `≤ 0` is the kept side.
    fn offset(&self, p: Pt) -> f64 {
        self.nx * p.x + self.ny * p.y + self.c
    }

    /// True when the whole box lies on the kept side (clip is a no-op).
    fn box_fully_kept(&self, bbox: &Bbox) -> bool {
        bbox.corners().iter().all(|p| self.offset(*p) <= 0.0)
    }

    /// Sutherland–Hodgman clip against the kept side; swaps the result into
    /// `polygon` reusing `scratch`. Returns whether anything survived.
    fn clip(&self, polygon: &mut Vec<Pt>, scratch: &mut Vec<Pt>) -> bool {
        scratch.clear();
        let n = polygon.len();
        for k in 0..n {
            let p = polygon[k];
            let q = polygon[(k + 1) % n];
            let dp = self.offset(p);
            let dq = self.offset(q);
            if dp <= 0.0 {
                scratch.push(p);
            }
            // Strict straddle → emit the bisector crossing (no duplicates
            // for vertices exactly on the line).
            if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
                let t = dp / (dp - dq);
                scratch.push(Pt::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y)));
            }
        }
        let survived = !scratch.is_empty();
        std::mem::swap(polygon, scratch);
        survived
    }
}

/// Enclosing box of `polygon` (caller guarantees non-empty).
fn polygon_bounds(polygon: &[Pt]) -> Bbox {
    let mut xl = f64::INFINITY;
    let mut yt = f64::INFINITY;
    let mut xr = f64::NEG_INFINITY;
    let mut yb = f64::NEG_INFINITY;
    for p in polygon {
        xl = xl.min(p.x);
        yt = yt.min(p.y);
        xr = xr.max(p.x);
        yb = yb.max(p.y);
    }
    Bbox::new(xl, yt, xr, yb)
}

/// Absolute shoelace area. Cells all inherit the `Bbox::corners` winding,
/// so the sign is uniform and only the magnitude matters here.
pub fn polygon_area(polygon: &[Pt]) -> f64 {
    let mut sum = 0.0;
    let n = polygon.len();
    for k in 0..n {
        let p = polygon[k];
        let q = polygon[(k + 1) % n];
        sum += p.x * q.y - q.x * p.y;
    }
    (sum / 2.0).abs()
}
