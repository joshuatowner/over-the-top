//! W2 unit tests: the dense nearby-city Option 4 grouping — the
//! single-linkage proximity clustering at [`CLUSTER_R`], the
//! primary-vs-micro ranking (count-desc, deterministic ties) and the
//! multi-city roster tooltip grammar. Every seam is pure (the painter's
//! two branches — roster vs single-city readout — ride these).

use eframe::egui::pos2;

use super::clusters::{group_dense, roster_lines, MarkerRole, CLUSTER_R, MICRO_R, ROSTER_MAX};

/// A pair within [`CLUSTER_R`] merges; a pair beyond it stays split (the
/// threshold is inclusive — the study's R).
#[test]
fn tight_pairs_merge_and_far_pairs_stay_split() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 1),
            (pos2(10.0, 0.0), 1),
            (pos2(24.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    assert_eq!(groups.cluster(0), groups.cluster(1), "10px merges");
    assert_ne!(groups.cluster(0), groups.cluster(2), "24px stays split");
    let edge = group_dense(
        &[
            (pos2(0.0, 0.0), 1),
            (pos2(CLUSTER_R, 0.0), 1),
            (pos2(2.0 * CLUSTER_R + 0.5, 0.0), 1),
            (pos2(3.0 * CLUSTER_R + 1.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    assert_eq!(edge.cluster(0), edge.cluster(1), "exactly R merges");
    assert_ne!(
        edge.cluster(0),
        edge.cluster(2),
        "a 0.5px-over-R graze splits"
    );
    assert_ne!(edge.cluster(2), edge.cluster(3), "R + 1.0 stays split");
}

/// Single-linkage chaining: A↔B and B↔C each within R merge A↔C too even
/// when A↔C alone is beyond R — the study's Randstad↔Rhine finding.
#[test]
fn single_linkage_chains_merge_the_whole_metro() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 3),
            (pos2(10.0, 0.0), 1),
            (pos2(20.0, 0.0), 2),
        ],
        CLUSTER_R,
    );
    assert_eq!(groups.cluster(0), groups.cluster(1));
    assert_eq!(groups.cluster(1), groups.cluster(2));
    assert_eq!(groups.cluster(0), groups.cluster(2), "the chain closes");
}

/// The Bay Area story: five sub-pixel-apart cities form one cluster, the
/// busiest (Mountain View ×4) keeps the ring, the neighbours drop to
/// micro-pinpoints, and the roster ranks them count-desc.
#[test]
fn the_busiest_city_rings_and_the_neighbours_micro() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 4), // Mountain View — the primary
            (pos2(1.0, 0.0), 1), // Oakland
            (pos2(2.0, 0.0), 3), // San Francisco
            (pos2(3.0, 0.0), 2), // San Jose
            (pos2(9.0, 0.0), 1), // Palo Alto (chains via the 6px gap)
        ],
        CLUSTER_R,
    );
    assert!(
        (0..5).all(|i| groups.cluster(i) == groups.cluster(0)),
        "the whole Bay Area is one tight cluster"
    );
    assert_eq!(groups.role(0), MarkerRole::Ring, "the busiest rings");
    assert!(
        (1..5).all(|i| groups.role(i) == MarkerRole::Micro),
        "the neighbours drop to micro-pinpoints"
    );
    assert_eq!(
        groups
            .cluster_roster(3)
            .expect("San Jose sits in the cluster"),
        vec![0, 2, 3, 1, 4],
        "count-desc, ties → marker order"
    );
}

/// Count ties are deterministic: the first marker rings, the tied later
/// marker drops to micro, and the roster keeps the first-first order.
#[test]
fn count_ties_keep_the_first_marker_deterministic() {
    let groups = group_dense(&[(pos2(0.0, 0.0), 2), (pos2(5.0, 0.0), 2)], CLUSTER_R);
    assert_eq!(groups.role(0), MarkerRole::Ring);
    assert_eq!(groups.role(1), MarkerRole::Micro);
    assert_eq!(groups.cluster_roster(1).expect("clustered"), vec![0, 1]);
}

/// Isolated markers stay ringed and out of every roster (the single-city
/// tooltip keeps its grammar), and `same_cluster` gates on tight groups of
/// ≥ 2 — an isolated marker never even shares with itself.
#[test]
fn isolated_markers_stay_ringed_and_out_of_the_roster() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 5),
            (pos2(100.0, 0.0), 2),
            (pos2(200.0, 0.0), 1),
            (pos2(300.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    assert!(
        (0..4).all(|i| groups.role(i) == MarkerRole::Ring),
        "isolated cities keep the ringed marker"
    );
    assert!((0..4).all(|i| groups.cluster_roster(i).is_none()));
    assert!(!groups.same_cluster(0, 1), "different clusters");
    assert!(
        !groups.same_cluster(0, 0),
        "an isolated marker is never clustered"
    );
    // Two tight groups: members share inside, never across.
    let pairs = group_dense(
        &[
            (pos2(0.0, 0.0), 1),
            (pos2(5.0, 0.0), 1),
            (pos2(60.0, 0.0), 1),
            (pos2(65.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    assert!(pairs.same_cluster(0, 1) && pairs.same_cluster(2, 3));
    assert!(!pairs.same_cluster(0, 2) && !pairs.same_cluster(1, 3));
}

/// The roster tooltip grammar: the bright `CLUSTER · {n} CITIES` header
/// over the members' `{place} · {count}` lines (the task's exact story).
#[test]
fn the_roster_tooltip_follows_the_grammar() {
    let lines = roster_lines(&[
        ("Mountain View, US".to_owned(), 4),
        ("San Francisco, US".to_owned(), 3),
        ("San Jose, US".to_owned(), 2),
    ]);
    assert_eq!(lines[0], "CLUSTER · 3 CITIES");
    assert_eq!(lines[1], "Mountain View, US · 4");
    assert_eq!(lines[2], "San Francisco, US · 3");
    assert_eq!(lines[3], "San Jose, US · 2");
    assert_eq!(lines.len(), 4, "no tail under the cap");
}

/// The cap degrades gracefully: a huge cluster tails off with `+N more`
/// so the panel stays crisp inside the lens body.
#[test]
fn the_roster_caps_gracefully_with_a_more_tail() {
    let members: Vec<(String, usize)> = (0..9).map(|i| (format!("City {i}"), 9 - i)).collect();
    let lines = roster_lines(&members);
    assert_eq!(lines[0], "CLUSTER · 9 CITIES");
    assert_eq!(lines.len(), 1 + ROSTER_MAX + 1);
    assert_eq!(lines[1], "City 0 · 9", "the busiest member leads");
    assert_eq!(lines[ROSTER_MAX], "City 5 · 4", "the last visible member");
    assert_eq!(lines.last().unwrap(), "+3 more");
    // The micro-pinpoint radius pins the study's r1.5 grammar.
    assert!((MICRO_R - 1.5).abs() < f32::EPSILON);
}
