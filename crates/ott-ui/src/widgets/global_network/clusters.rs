//! W2: Dense Nearby-City Option 4 — the screen-space proximity grouping the
//! two lenses share over the deduped city markers. Reference:
//! `refactor/research/v0133_ux/u4_dense_cities/README.md` (Opt 4 — the
//! shipped option): within each tight cluster the busiest city keeps the
//! standard ringed marker while the neighbours drop to clean
//! micro-pinpoints, and hovering any member lights the whole cluster and
//! fans the multi-city roster tooltip. Pins never move, there is no zoom
//! dependency, and the cc-label declutter stays production-exact (the
//! primaries label).
//!
//! Every seam here is pure (no ui, no state) so the painters stay thin and
//! the clustering contract stays unit-testable (the `map_2d::hover`
//! precedent). Clustering is single-linkage union-find at [`CLUSTER_R`]
//! screen px — a chain of ≤R steps merges the whole metro (the study's
//! Randstad↔Rhine chaining finding), which is exactly the density the
//! Option 4 render exists for.

use eframe::egui::Pos2;

/// Proximity threshold (px): two markers within [`CLUSTER_R`] screen px link
/// into one tight cluster (the study's R for the Bay / NY / EU metros at
/// world scale — MV↔SJ stays 0.4px at 1×, so no zoom can separate them).
pub const CLUSTER_R: f32 = 12.0;
/// Micro-pinpoint radius (px): the secondary cities' clean filled dot — no
/// competing outer ring (the study's r1.5 pinpoint).
pub const MICRO_R: f32 = 1.5;
/// Roster member cap: beyond this the tooltip tails off with `+N more`, so
/// the crisp panel stays inside the lens body at any cluster size.
pub const ROSTER_MAX: usize = 6;

/// The display role of one marker under Option 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerRole {
    /// The standard ringed marker (an isolated city or a cluster's primary).
    Ring,
    /// The micro-pinpoint (a secondary city inside a tight cluster).
    Micro,
}

/// The W2 grouping over one lens's markers: the cluster id, the per-cluster
/// size and the display role per marker, all aligned with the input order.
#[derive(Debug, Clone, PartialEq)]
pub struct DenseGroups {
    /// Cluster id per marker (dense, first-appearance order).
    cluster: Vec<usize>,
    /// Marker count per cluster id.
    sizes: Vec<usize>,
    /// Display role per marker.
    roles: Vec<MarkerRole>,
    /// The aggregated row count per marker (the roster's rank source).
    counts: Vec<usize>,
}

impl DenseGroups {
    /// The cluster id of marker `i` (dense, first-appearance order).
    pub fn cluster(&self, i: usize) -> usize {
        self.cluster[i]
    }

    /// The display role of marker `i` (ring vs micro-pinpoint).
    pub fn role(&self, i: usize) -> MarkerRole {
        self.roles[i]
    }

    /// Whether markers `a` and `b` share one tight cluster of ≥ 2 — the
    /// hover grammar's gate: a shared cluster lights the whole group (arcs +
    /// markers) and fans the roster tooltip; isolated markers keep the
    /// single-city treatment.
    pub fn same_cluster(&self, a: usize, b: usize) -> bool {
        self.cluster[a] == self.cluster[b] && self.sizes[self.cluster[a]] >= 2
    }

    /// The members of the cluster containing `idx`, count-desc (ties →
    /// marker order — the roster's deterministic rank), or `None` when `idx`
    /// is an isolated marker (the single-city tooltip keeps its grammar).
    pub fn cluster_roster(&self, idx: usize) -> Option<Vec<usize>> {
        let id = self.cluster[idx];
        if self.sizes[id] < 2 {
            return None;
        }
        let mut members: Vec<usize> = (0..self.cluster.len())
            .filter(|&i| self.cluster[i] == id)
            .collect();
        members.sort_by_key(|&i| (std::cmp::Reverse(self.counts[i]), i));
        Some(members)
    }
}

/// Group the markers into tight clusters + per-marker roles: single-linkage
/// union-find merges every pair of markers within `r` screen px (deterministic:
/// plan order, no random), and inside each cluster of ≥ 2 the busiest marker
/// (max count, ties → first index) keeps [`MarkerRole::Ring`] while the
/// neighbours drop to [`MarkerRole::Micro`]. Isolated markers stay ringed.
pub fn group_dense(markers: &[(Pos2, usize)], r: f32) -> DenseGroups {
    let n = markers.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in (i + 1)..n {
            if markers[i].0.distance(markers[j].0) <= r {
                union(&mut parent, i, j);
            }
        }
    }
    // Dense cluster ids in first-appearance order + the per-cluster sizes.
    let mut remap: Vec<usize> = vec![usize::MAX; n];
    let mut cluster: Vec<usize> = Vec::with_capacity(n);
    let mut sizes: Vec<usize> = Vec::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        if remap[root] == usize::MAX {
            sizes.push(0);
            remap[root] = sizes.len() - 1;
        }
        let id = remap[root];
        sizes[id] += 1;
        cluster.push(id);
    }
    // Roles: per cluster of ≥ 2, the first max-count marker rings (deterministic
    // tie-break), the neighbours drop to micro-pinpoints.
    let counts: Vec<usize> = markers.iter().map(|&(_, c)| c).collect();
    let mut roles = vec![MarkerRole::Ring; n];
    for (id, &size) in sizes.iter().enumerate() {
        if size < 2 {
            continue;
        }
        let members: Vec<usize> = (0..n).filter(|&i| cluster[i] == id).collect();
        let primary = members
            .iter()
            .min_by_key(|&&i| std::cmp::Reverse(counts[i]))
            .copied()
            .expect("a cluster of ≥ 2 has members");
        for &i in &members {
            if i != primary {
                roles[i] = MarkerRole::Micro;
            }
        }
    }
    DenseGroups {
        cluster,
        sizes,
        roles,
        counts,
    }
}

/// Union-find root with path compression (deterministic: the lower index
/// becomes the root, so the cluster ids never depend on merge order).
fn find(parent: &mut [usize], i: usize) -> usize {
    let mut root = i;
    while parent[root] != root {
        root = parent[root];
    }
    let mut cur = i;
    while parent[cur] != root {
        let next = parent[cur];
        parent[cur] = root;
        cur = next;
    }
    root
}

/// Union two markers' sets (the lower root wins — deterministic).
fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[hi] = lo;
    }
}

/// The cluster roster tooltip lines (the shared sharp-tooltip grammar —
/// `viz::paint_tooltip` paints line 0 bright and the rest dim): the
/// `CLUSTER · {n} CITIES` header over the members' `{place} · {count}`
/// lines, count-desc (ties → member order, the
/// [`DenseGroups::cluster_roster`] rank), capped at [`ROSTER_MAX`] with a
/// `+{m} more` tail (the panel stays crisp at any cluster size).
pub fn roster_lines(members: &[(String, usize)]) -> Vec<String> {
    let mut out = vec![format!("CLUSTER · {} CITIES", members.len())];
    for (place, n) in members.iter().take(ROSTER_MAX) {
        out.push(format!("{place} · {n}"));
    }
    if members.len() > ROSTER_MAX {
        out.push(format!("+{} more", members.len() - ROSTER_MAX));
    }
    out
}
