//! Voronoi disk-blob geometry core (T30–T32): seeded site generation, exact
//! cell construction, Lloyd relaxation + circular clip (v1
//! `src/ts/ui/util/voronoi/diagramGenerator.ts`), and the T32 disk-cluster
//! assigner chain + border tracing (v1 `clustering/**` + `diskAnalyzer.ts`),
//! with `Math.random()` replaced by a seeded PRNG. Pure math, zero UI.

mod adjacency;
mod analyzer;
mod cluster;
mod diagram;
mod prng;
mod relax;
mod sites;

#[cfg(test)]
mod analyzer_tests;
#[cfg(test)]
mod cluster_tests;
#[cfg(test)]
mod tests;

pub use adjacency::{build_adjacency, Adjacency};
pub use analyzer::{border_edge_counts, BorderPath, DiskAnalyzer};
pub use cluster::{
    edge_proportional_assign, eroding_river_assign, evaluate_run, filter_min_proportional_sites,
    mark_used_cells, optimizing_assign, target_cell_counts, ClusterRequest, ClusteredCell, RIVER,
    V1_OPTIMIZER_RUNS,
};
pub use diagram::{build_diagram, polygon_area, Bbox, Cell, Diagram};
pub use prng::Prng;
pub use relax::{
    clip_to_disk, lloyd_relaxation, polygon_centroid, V1_RELAXATION_ITERATIONS, V1_VISIBLE_RADIUS,
};
pub use sites::{
    generate_sites, v1_disk_site_config, Pt, Site, SiteConfig, BOUNDARY_RADIUS_FACTOR,
};
