//! AB3 unit tests: the weighted-halo hover grammar — the √-weighted ring
//! sizing + clamps, the sub-line fan's true-bearing relaxation (crowded +
//! coincident members), the idle-halo collision guard, the anchored roster
//! placement and the focus-dim ink discipline. Every seam is pure (the
//! painters' halo / bloom / roster branches ride these).

use eframe::egui::{pos2, vec2, Color32, Rect};

use crate::theme;

use crate::widgets::global_network::clusters::{group_dense, CLUSTER_R};

use super::halo::{
    bearing_deg, focus_and_idle_halos, halo_radius, idle_halo_layout, idle_halo_radius,
    roster_slot, sub_line_fan, SlotSide, FOCUS_DIM_INK, HALO_HOT_MAX, HALO_IDLE_K, HALO_IDLE_MAX,
    HALO_R0, HALO_SCALE_COMPACT, HALO_SCALE_FULL, SUB_LEN_BASE, SUB_LEN_K, SUB_MIN_SEP,
};

/// Angular separation (degrees) between two bearings, in `[0, 180]` (the
/// `halo::sep_deg` grammar, mirrored for the pins).
fn sep(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The weighted halo follows the √ grammar on both tiers: idle
/// `3.0 + 0.8·√total`, hovered `7.0 + 1.35·√total`, each clamped so a huge
/// metro never balloons into a clash, monotone in weight, and the bloom
/// always dominates the resting ring.
#[test]
fn the_weighted_halo_follows_the_sqrt_grammar() {
    assert!((halo_radius(0, false) - 3.0).abs() < 1e-4, "idle base");
    assert!(
        (halo_radius(4, false) - (3.0 + 0.8 * 2.0)).abs() < 1e-4,
        "idle √ weight"
    );
    assert!(
        (halo_radius(32, false) - (3.0 + 0.8 * 32f32.sqrt())).abs() < 1e-3,
        "idle at the study's Bay total"
    );
    assert_eq!(halo_radius(10_000, false), HALO_IDLE_MAX, "the idle clamp");
    assert!(
        (halo_radius(32, true) - (7.0 + 1.35 * 32f32.sqrt())).abs() < 1e-3,
        "hovered √ weight"
    );
    assert_eq!(halo_radius(10_000, true), HALO_HOT_MAX, "the hovered clamp");
    assert!(
        halo_radius(9, false) < halo_radius(36, false),
        "idle monotone"
    );
    assert!(
        halo_radius(9, true) < halo_radius(36, true),
        "hover monotone"
    );
    assert!(
        halo_radius(16, true) > halo_radius(16, false),
        "the bloom dominates the rest"
    );
}

/// The bearing is the screen's clockwise-from-east grammar (y-down): the
/// sub-lines' "toward the member city" direction source.
#[test]
fn bearing_follows_the_screen_clockwise_grammar() {
    let hub = pos2(100.0, 100.0);
    assert!(
        bearing_deg(hub, pos2(110.0, 100.0)).abs() < 1e-3,
        "east = 0°"
    );
    assert!(
        (bearing_deg(hub, pos2(100.0, 90.0)) - 270.0).abs() < 1e-3,
        "north = 270° (y-down clockwise)"
    );
    assert!(
        (bearing_deg(hub, pos2(110.0, 110.0)) - 45.0).abs() < 1e-3,
        "south-east = 45°"
    );
}

/// Well-spread members: every sub-line keeps its member city's **true**
/// bearing (busiest first, the anchor), and each line's length weights by
/// the member's connection count (`9 + 0.5·count`).
#[test]
fn sub_lines_point_at_their_member_cities() {
    let hub = pos2(0.0, 0.0);
    let members = vec![
        (0, pos2(20.0, 0.0), 5),  // east, the busiest
        (1, pos2(0.0, -20.0), 3), // north
        (2, pos2(-20.0, 0.0), 1), // west
    ];
    let fan = sub_line_fan(hub, &members);
    assert_eq!(fan.len(), 3, "one sub-line per member city");
    assert!(fan[0].bearing.abs() < 1e-3, "east keeps 0°");
    assert!((fan[1].bearing - 270.0).abs() < 1e-3, "north keeps 270°");
    assert!((fan[2].bearing - 180.0).abs() < 1e-3, "west keeps 180°");
    assert!(
        (fan[0].length - (SUB_LEN_BASE + SUB_LEN_K * 5.0)).abs() < 1e-4,
        "the busiest tick is the longest"
    );
    assert!(
        (fan[2].length - (SUB_LEN_BASE + SUB_LEN_K * 1.0)).abs() < 1e-4,
        "the quietest tick is the shortest"
    );
}

/// Crowded members relax **minimally**: the busiest anchors at its true
/// bearing, the crowded member (a true 12° — within the 20° separation of
/// the anchor) pushes to the *nearest* free angle (20°, not across the hub),
/// and every pair of sub-lines stays distinct.
#[test]
fn crowded_members_relax_minimally_keeping_true_direction() {
    let hub = pos2(0.0, 0.0);
    let members = vec![
        (0, pos2(20.0, 0.0), 5),     // 0° — the anchor
        (1, pos2(19.577, 4.167), 3), // ~12° true — crowds the anchor
        (2, pos2(0.0, -20.0), 1),    // 270° — clear
    ];
    let fan = sub_line_fan(hub, &members);
    assert!(
        fan[0].bearing.abs() < 1e-3,
        "the busiest keeps its true bearing"
    );
    assert!(
        (fan[1].bearing - 20.0).abs() < 1e-3,
        "the crowded member relaxes to the nearest free angle (20°)"
    );
    assert!(
        (fan[2].bearing - 270.0).abs() < 1e-3,
        "the clear member keeps its true bearing"
    );
    let bearings: Vec<f32> = fan.iter().map(|s| s.bearing).collect();
    for (i, a) in bearings.iter().enumerate() {
        for b in bearings.iter().skip(i + 1) {
            assert!(
                sep(*a, *b) >= SUB_MIN_SEP - 1e-3,
                "the pair {a}/{b} breaks the {SUB_MIN_SEP}° separation"
            );
        }
    }
}

/// Coincident members (zero-length delta — no true bearing) still fan out
/// distinctly: they anchor east and the relaxation spaces them, while the
/// one spread member keeps as much of its true direction as the crowd
/// allows.
#[test]
fn coincident_members_stay_distinct() {
    let hub = pos2(50.0, 50.0);
    let members = vec![
        (0, pos2(50.0, 50.0), 4), // coincident with the hub
        (1, pos2(50.0, 50.0), 4), // coincident too (count tie → marker order)
        (2, pos2(70.0, 50.0), 1), // east — the only true bearing
    ];
    let fan = sub_line_fan(hub, &members);
    assert_eq!(fan.len(), 3);
    let bearings: Vec<f32> = fan.iter().map(|s| s.bearing).collect();
    for (i, a) in bearings.iter().enumerate() {
        for b in bearings.iter().skip(i + 1) {
            assert!(
                sep(*a, *b) >= SUB_MIN_SEP - 1e-3,
                "coincident sub-lines {a}/{b} fused"
            );
        }
    }
    // The east member's relaxed angle stays the nearest free one to 0°.
    assert!(
        bearings.iter().any(|b| sep(*b, 0.0) <= 20.0 + 1e-3),
        "a sub-line still points at the east member"
    );
}

/// The focus layer gates on multi-city hovers: either member of a tight
/// pair opens it (the roster gate), an isolated marker never does (the
/// single-target grammar keeps its tooltip). The aggregated cluster total
/// weights the bloom, and the busiest member is the hub the fan anchors on.
#[test]
fn the_focus_layer_gates_on_multi_city_hovers() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 4),
            (pos2(1.0, 0.0), 2),
            (pos2(200.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    let focus_of = |i: usize| groups.cluster_roster(i).is_some();
    assert!(focus_of(0) && focus_of(1), "cluster members open the layer");
    assert!(!focus_of(2), "an isolated marker never does");
    assert_eq!(groups.cluster_total(0), 6, "the pair's aggregated weight");
    assert_eq!(groups.cluster_size(0), 2);
    assert_eq!(groups.cluster_hub(0), 0, "the busiest member is the hub");
}

/// The shared focus-gate seam (both lenses ride it): no hover → the pair's
/// hub carries the idle entry (aggregated total 6) and isolated markers
/// never do; a cluster-member hover opens the focus and the focused
/// cluster's idle ring yields to its bloom; an isolated hover keeps the
/// pair's ring and opens nothing.
#[test]
fn the_focus_and_halo_entries_follow_the_cluster_gates() {
    let groups = group_dense(
        &[
            (pos2(0.0, 0.0), 4),
            (pos2(1.0, 0.0), 2),
            (pos2(200.0, 0.0), 1),
            (pos2(400.0, 0.0), 1),
        ],
        CLUSTER_R,
    );
    let at = |i: usize| match i {
        0 => pos2(0.0, 0.0),
        1 => pos2(1.0, 0.0),
        2 => pos2(200.0, 0.0),
        _ => pos2(400.0, 0.0),
    };
    let (focus, entries) = focus_and_idle_halos(&groups, None, at);
    assert!(focus.is_none(), "no hover opens no focus");
    assert_eq!(
        entries,
        vec![(pos2(0.0, 0.0), 6)],
        "the pair's weighted entry"
    );
    let (focus, entries) = focus_and_idle_halos(&groups, Some(1), at);
    assert_eq!(focus, Some(1), "a cluster member opens the focus");
    assert!(entries.is_empty(), "the focused ring yields to its bloom");
    let (focus, entries) = focus_and_idle_halos(&groups, Some(2), at);
    assert!(focus.is_none(), "an isolated hover opens nothing");
    assert_eq!(entries.len(), 1, "the pair keeps its idle ring");
}

/// The focus floor is a quiet pure gray — one step below the dim-not-hide
/// tier (dimmer trunks / markers / labels pop the hovered hub without any
/// color) and still readable over the backdrop. Monochrome discipline.
#[test]
fn the_focus_floor_ink_is_a_quiet_pure_gray() {
    assert_eq!(FOCUS_DIM_INK, Color32::from_rgb(0x4D, 0x4D, 0x4D));
    assert_eq!(
        (FOCUS_DIM_INK.r(), FOCUS_DIM_INK.g(), FOCUS_DIM_INK.b()),
        (FOCUS_DIM_INK.r(), FOCUS_DIM_INK.r(), FOCUS_DIM_INK.r()),
        "pure gray — no color"
    );
    assert!(
        FOCUS_DIM_INK.r() < theme::INK_DIM.r(),
        "quieter than the filter dim tier"
    );
    assert!(
        FOCUS_DIM_INK.r() > theme::BG.r(),
        "still readable over the backdrop"
    );
}

/// The idle halo layout draws the spaced pair and skips the clashing pair
/// honestly (rings within [`HALO_CLEAR`], or a ring swallowing a neighbour
/// hub marker, never draw — nearby hubs don't collide).
#[test]
fn idle_halos_skip_honestly_when_neighbors_clash() {
    let spread = vec![(pos2(0.0, 0.0), 4usize), (pos2(40.0, 0.0), 4)];
    assert_eq!(
        idle_halo_layout(&spread, HALO_SCALE_FULL).len(),
        2,
        "40px apart: both draw"
    );
    let tight = vec![(pos2(0.0, 0.0), 4usize), (pos2(8.0, 0.0), 4)];
    assert!(
        idle_halo_layout(&tight, HALO_SCALE_FULL).is_empty(),
        "8px apart: the rings would clash — both skip"
    );
    assert_eq!(
        idle_halo_layout(&[(pos2(10.0, 10.0), 9usize)], HALO_SCALE_FULL).len(),
        1,
        "a lone hub always draws"
    );
}

/// W3: the idle grammar scales per lens — [`HALO_SCALE_FULL`] is
/// bit-identical to [`halo_radius`]'s idle tier, the compact tune keeps the
/// shared base term (the marker-hug floor) while compressing the weight
/// term + clamp, stays monotone in weight, and the clash guard stays honest
/// at both scales.
#[test]
fn the_idle_halo_scales_per_lens() {
    for &t in &[0usize, 2, 9, 32, 10_000] {
        assert_eq!(
            idle_halo_radius(t, HALO_SCALE_FULL),
            halo_radius(t, false),
            "the full scale is the verbatim idle tune at {t}"
        );
    }
    // The base term is the shared marker-hug floor — every scale keeps it.
    assert_eq!(idle_halo_radius(0, HALO_SCALE_COMPACT), HALO_R0);
    // The weight term + clamp ride 0.7 at the compact scale...
    assert!(
        (idle_halo_radius(9, HALO_SCALE_COMPACT)
            - (HALO_R0 + HALO_IDLE_K * HALO_SCALE_COMPACT * 3.0))
            .abs()
            < 1e-4,
        "the compact √ weight"
    );
    assert!(
        (idle_halo_radius(10_000, HALO_SCALE_COMPACT)
            - (HALO_R0 + (HALO_IDLE_MAX - HALO_R0) * HALO_SCALE_COMPACT))
            .abs()
            < 1e-4,
        "the compact clamp"
    );
    // ...monotone in weight, and the heaviest ring stays under the full
    // sheet's band (the compact body keeps the ring subtle).
    assert!(
        idle_halo_radius(9, HALO_SCALE_COMPACT) < idle_halo_radius(36, HALO_SCALE_COMPACT),
        "the compact scale stays monotone"
    );
    assert!(
        idle_halo_radius(36, HALO_SCALE_COMPACT) < idle_halo_radius(36, HALO_SCALE_FULL),
        "the compact weight term compresses"
    );
    // The clash guard stays honest at the compact scale too: the spaced pair
    // draws, the tight pair skips.
    let spread = vec![(pos2(0.0, 0.0), 4usize), (pos2(40.0, 0.0), 4)];
    assert_eq!(
        idle_halo_layout(&spread, HALO_SCALE_COMPACT).len(),
        2,
        "40px apart at the compact scale: both draw"
    );
    let tight = vec![(pos2(0.0, 0.0), 4usize), (pos2(8.0, 0.0), 4)];
    assert!(
        idle_halo_layout(&tight, HALO_SCALE_COMPACT).is_empty(),
        "8px apart at the compact scale: the rings would clash — both skip"
    );
}

/// The anchored roster parks in the first clearing slot (L → R → U → D):
/// an open map takes the left slot, a marker box parked there pushes the
/// roster right, and a fully walled hub skips honestly (`None`).
#[test]
fn the_roster_parks_in_the_first_clearing_slot() {
    let hub = pos2(300.0, 200.0);
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0));
    let panel = vec2(120.0, 49.0);
    let slot = roster_slot(hub, 28.0, panel, body, &[]).expect("an open map clears L");
    assert_eq!(slot.side, SlotSide::Left);
    assert!(
        (slot.min.x - (300.0 - 28.0 - 120.0)).abs() < 1e-4,
        "the L slot parks `reach` + the panel left of the hub"
    );
    let block_l = [Rect::from_center_size(pos2(200.0, 200.0), vec2(80.0, 80.0))];
    let slot = roster_slot(hub, 28.0, panel, body, &block_l).expect("R clears");
    assert_eq!(slot.side, SlotSide::Right, "a blocked L pushes to R");
    let walls = [
        Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 190.0)),
        Rect::from_min_size(pos2(0.0, 210.0), vec2(720.0, 190.0)),
    ];
    assert!(
        roster_slot(hub, 28.0, panel, body, &walls).is_none(),
        "a fully walled hub skips the roster honestly"
    );
}
