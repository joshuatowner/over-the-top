//! W2 + AB2: the dense nearby-city grouping the two lenses share over the
//! deduped city markers. Reference:
//! `refactor/research/v0134_ux/v4_grouping_and_labels/README.md` (Algo 1 —
//! complete linkage): agglomerative **complete linkage** under the hard
//! screen-space cap [`CLUSTER_R`] — a merge only fires while the merging
//! pair's *max cross-pair* distance is ≤ R, so every cluster's diameter is
//! capped and no chain fuses two metros through a middle hop (the NY→NJ→DC
//! corridor stays split, London & Paris stay separate at world scale, and
//! clusters split naturally as the NM2 zoom opens). Within each tight
//! cluster the busiest city keeps the standard ringed marker while the
//! neighbours drop to clean micro-pinpoints, and AB2 bundles each cluster of
//! ≥ 2 behind **one trunk arc** from HOME to its [`DenseGroups::hub`]
//! (the primary busiest city) instead of N overlapping parallel arcs to
//! every sub-city. Hovering any member lights the whole cluster and fans the
//! multi-city roster tooltip. Pins never move, there is no zoom dependency,
//! and the cc-label declutter stays production-exact (the primaries label).
//!
//! Every seam here is pure (no ui, no state) so the painters stay thin and
//! the clustering contract stays unit-testable (the `map_2d::hover`
//! precedent).

use eframe::egui::Pos2;

/// Hard screen-space cap (px), AB2: the complete-linkage merge distance —
/// merging two clusters fires only while their *max cross-pair* distance is
/// ≤ [`CLUSTER_R`], so every final cluster's diameter is capped and no chain
/// fuses two metros through a middle hop (the study's Algo 1: the NY→NJ→DC
/// corridor stays split and London↔Paris — ~15.7px on the app's full-sheet
/// projection — stays two clusters at world scale).
pub const CLUSTER_R: f32 = 13.5;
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
    /// Hub marker index per cluster id — the bundled trunk's landing
    /// (the primary busiest member; an isolated cluster's own member).
    hubs: Vec<usize>,
    /// The aggregated row count per cluster id (the sum over its members —
    /// AB3's weighted-halo source: the ring radius rides `√total`).
    totals: Vec<usize>,
}

impl DenseGroups {
    /// The cluster id of marker `i` (dense, first-appearance order).
    pub fn cluster(&self, i: usize) -> usize {
        self.cluster[i]
    }

    /// The number of clusters (dense ids `0..cluster_count()`).
    pub fn cluster_count(&self) -> usize {
        self.sizes.len()
    }

    /// The display role of marker `i` (ring vs micro-pinpoint).
    pub fn role(&self, i: usize) -> MarkerRole {
        self.roles[i]
    }

    /// The hub marker of marker `i`'s cluster — the bundled trunk's landing:
    /// the primary busiest member (max count, ties → first index, the role
    /// ranking's primary). An isolated marker is its own hub. AB2: exactly
    /// one marker per cluster passes [`DenseGroups::is_hub`], so the painters
    /// draw one clean HOME→hub trunk per cluster instead of N overlapping
    /// parallel arcs to every sub-city.
    pub fn hub(&self, i: usize) -> usize {
        self.hubs[self.cluster[i]]
    }

    /// Whether marker `i` is its cluster's hub — the one marker whose sweep
    /// the painters draw (the bundled trunk's landing); every other member
    /// of a tight cluster rides it. Isolated markers are always hubs.
    pub fn is_hub(&self, i: usize) -> bool {
        self.hub(i) == i
    }

    /// Whether markers `a` and `b` share one tight cluster of ≥ 2 — the
    /// hover grammar's gate: a shared cluster lights the whole group (arcs +
    /// markers) and fans the roster tooltip; isolated markers keep the
    /// single-city treatment.
    pub fn same_cluster(&self, a: usize, b: usize) -> bool {
        self.cluster[a] == self.cluster[b] && self.sizes[self.cluster[a]] >= 2
    }

    /// The aggregated connection count of the cluster containing `idx` —
    /// the sum over its members' row counts (AB3: the weighted-halo ring
    /// radius rides `√cluster_total`, so a busier metro reads heavier at
    /// rest and blooms further under the pointer).
    pub fn cluster_total(&self, idx: usize) -> usize {
        self.totals[self.cluster[idx]]
    }

    /// The marker count of the cluster containing `idx` (≥ 2 = a tight
    /// multi-city group — the AB3 halo / bloom grammar's gate).
    pub fn cluster_size(&self, idx: usize) -> usize {
        self.sizes[self.cluster[idx]]
    }

    /// The hub marker of cluster id `id` — the bundled trunk's landing (the
    /// primary busiest member; the AB3 halo / bloom / sub-line anchor).
    pub fn cluster_hub(&self, id: usize) -> usize {
        self.hubs[id]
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

/// Group the markers into tight clusters + per-marker roles: agglomerative
/// **complete linkage** under the hard cap `r` screen px (AB2 — the study's
/// Algo 1): the closest cluster pair merges first by its *max cross-pair*
/// distance and merging stops once that distance exceeds `r`, so every final
/// cluster's diameter is ≤ `r` and no chain fuses two metros through a middle
/// hop. Deterministic: the lowest cluster-index pair wins distance ties, plan
/// order, no random. Inside each cluster of ≥ 2 the busiest marker (max
/// count, ties → first index) keeps [`MarkerRole::Ring`] and becomes the
/// cluster's hub (the bundled trunk's landing); the neighbours drop to
/// [`MarkerRole::Micro`]. Isolated markers stay ringed and are their own hub.
pub fn group_dense(markers: &[(Pos2, usize)], r: f32) -> DenseGroups {
    let n = markers.len();
    // Agglomerative complete linkage: merge the closest cluster pair (by max
    // cross-pair distance, ties → lowest indices) while the distance is ≤ r.
    let dist = |i: usize, j: usize| markers[i].0.distance(markers[j].0);
    let mut clusters: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    loop {
        let mut best: Option<(f32, usize, usize)> = None;
        for a in 0..clusters.len() {
            for b in (a + 1)..clusters.len() {
                let dmax = clusters[a]
                    .iter()
                    .flat_map(|&i| clusters[b].iter().map(move |&j| dist(i, j)))
                    .fold(f32::MIN, f32::max);
                if best.is_none_or(|(bd, _, _)| dmax < bd) {
                    best = Some((dmax, a, b));
                }
            }
        }
        let Some((dmax, a, b)) = best else { break };
        if dmax > r {
            break;
        }
        let mut merged = std::mem::take(&mut clusters[a]);
        merged.extend(std::mem::take(&mut clusters[b]));
        clusters[a] = merged;
        clusters.remove(b);
    }
    // Dense ids in first-appearance order (lowest member index first — unique
    // across clusters, so the sort is deterministic) + the per-cluster sizes.
    clusters.sort_by_key(|c| c.iter().copied().min().unwrap_or(usize::MAX));
    let mut cluster = vec![usize::MAX; n];
    for (id, c) in clusters.iter().enumerate() {
        for &i in c {
            cluster[i] = id;
        }
    }
    let sizes: Vec<usize> = clusters.iter().map(Vec::len).collect();
    let counts: Vec<usize> = markers.iter().map(|&(_, c)| c).collect();
    // AB3: the aggregated connection count per cluster — the weighted-halo
    // source (the ring radius rides `√total`, the busiest metro reads
    // heavier at rest).
    let totals: Vec<usize> = clusters
        .iter()
        .map(|c| c.iter().map(|&i| counts[i]).sum())
        .collect();
    // Roles + hubs: per cluster the first max-count marker is the primary
    // (deterministic tie-break) — it keeps [`MarkerRole::Ring`] and becomes
    // the bundled trunk's hub; a cluster of ≥ 2 drops the neighbours to
    // micro-pinpoints. Isolated markers stay ringed, their own hub.
    let mut roles = vec![MarkerRole::Ring; n];
    let mut hubs = vec![usize::MAX; sizes.len()];
    for (id, &size) in sizes.iter().enumerate() {
        let members: Vec<usize> = (0..n).filter(|&i| cluster[i] == id).collect();
        let primary = members
            .iter()
            .min_by_key(|&&i| (std::cmp::Reverse(counts[i]), i))
            .copied()
            .expect("a cluster has members");
        hubs[id] = primary;
        if size >= 2 {
            for &i in &members {
                if i != primary {
                    roles[i] = MarkerRole::Micro;
                }
            }
        }
    }
    DenseGroups {
        cluster,
        sizes,
        roles,
        counts,
        hubs,
        totals,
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
