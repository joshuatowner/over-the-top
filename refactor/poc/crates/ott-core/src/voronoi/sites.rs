//! Seeded site generation: ports of v1 `diagramGenerator.ts`
//! `generateInitialSites` + `addBoundarySites`, with a seeded PRNG replacing
//! `Math.random()` so snapshots are reproducible.

use super::prng::Prng;

/// A point in diagram space (v1 `Vec2`, `src/ts/util/vec2.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
}

impl Pt {
    /// Construct a point.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// One Voronoi generator point (v1 `Site` / `VoiSite`, `types.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site {
    /// Stable index: interior sites `0..num_interior`, boundary sites after.
    pub id: usize,
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
}

/// Site-generation parameters (v1 `VoronoiDiagramOptions` minus relaxation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteConfig {
    /// Number of interior sites sampled uniformly in the disk.
    pub num_interior: usize,
    /// Disk center (v1 `centerX`/`centerY`).
    pub center: Pt,
    /// Interior-site disk radius (v1 `radius`).
    pub radius: f64,
    /// Number of evenly spaced boundary sites (v1 `numBoundarySites`).
    pub num_boundary: usize,
}

/// Boundary sites sit at `radius * 1.2` (v1 `addBoundarySites`: "slightly
/// larger than the main circle").
pub const BOUNDARY_RADIUS_FACTOR: f64 = 1.2;

/// v1 `diskDisplay.tsx` disk-blob config: 400×400 internal resolution, 1000
/// interior sites in r=240, 16 boundary sites in r=288.
pub fn v1_disk_site_config() -> SiteConfig {
    SiteConfig {
        num_interior: 1000,
        center: Pt::new(200.0, 200.0),
        radius: 240.0,
        num_boundary: 16,
    }
}

/// Generate interior + boundary sites (v1 `generateInitialSites` +
/// `addBoundarySites`); deterministic for a given seed.
pub fn generate_sites(config: &SiteConfig, seed: u64) -> Vec<Site> {
    let mut rng = Prng::new(seed);
    let mut sites = Vec::with_capacity(config.num_interior + config.num_boundary);
    for i in 0..config.num_interior {
        // v1: angle = random·2π, r = √random·radius → uniform in the disk.
        let angle = rng.next_f64() * std::f64::consts::TAU;
        let r = rng.next_f64().sqrt() * config.radius;
        sites.push(Site {
            id: i,
            x: config.center.x + r * angle.cos(),
            y: config.center.y + r * angle.sin(),
        });
    }
    let boundary_radius = config.radius * BOUNDARY_RADIUS_FACTOR;
    for i in 0..config.num_boundary {
        let angle = i as f64 / config.num_boundary as f64 * std::f64::consts::TAU;
        sites.push(Site {
            id: config.num_interior + i,
            x: config.center.x + boundary_radius * angle.cos(),
            y: config.center.y + boundary_radius * angle.sin(),
        });
    }
    sites
}
