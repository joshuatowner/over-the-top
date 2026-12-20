//! Voronoi disk-blob geometry core (T30): seeded site generation and exact
//! cell construction, ported from v1 `src/ts/ui/util/voronoi/`
//! (`diagramGenerator.ts` + `types.ts`) with `Math.random()` replaced by a
//! seeded PRNG. Pure math, zero UI; Lloyd relaxation and the circular clip
//! land in T31.

mod diagram;
mod prng;
mod sites;

#[cfg(test)]
mod tests;

pub use diagram::{build_diagram, polygon_area, Bbox, Cell, Diagram};
pub use prng::Prng;
pub use sites::{
    generate_sites, v1_disk_site_config, Pt, Site, SiteConfig, BOUNDARY_RADIUS_FACTOR,
};
