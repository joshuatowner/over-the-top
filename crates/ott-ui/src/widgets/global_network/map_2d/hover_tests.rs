//! QW5d + AB2 unit tests: the 2D lens's pure pointer-hit seam — the
//! nearest-target selection (endpoint dots + arc sweeps), the AB2
//! bundled-trunk hit gate and the shared tooltip readout grammar. Split out
//! of [`super::tests`] for the line budget (the `globe_3d::hover_tests`
//! precedent); the geometry fixture is the synthetic four-row plan over the
//! 720×400 body — the hit contract pinned without the mock sheet's dedupe
//! noise.

use eframe::egui::{pos2, vec2, Pos2, Rect};

use super::arcs::bow_controls_map;
use super::hover::{hit_test, hit_test_drawn, tooltip_lines, Hit, ARC_HIT_R, DOT_HIT_R};
use super::{bezier_points, ArcPlan, Map2DView, Projection};

/// The QW5d fixture: a synthetic four-row plan over the 720×400 body with
/// known markers (AA/CC beside home, BB/DD in the Pacific corner) — the
/// hit contract pinned without the mock sheet's dedupe noise.
fn hover_fixture() -> (Vec<ArcPlan>, Pos2, Rect) {
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0));
    let home = pos2(100.0, 200.0);
    let arc = |cc: &str, at: Pos2| ArcPlan {
        cc: cc.to_owned(),
        city: None,
        at,
        count: 1,
        crisp: true,
        proc: format!("{cc}-proc"),
        remote: "10.0.0.1:443".to_owned(),
    };
    (
        vec![
            arc("AA", pos2(300.0, 200.0)),
            arc("BB", pos2(500.0, 100.0)),
            arc("CC", pos2(300.0, 210.0)),
            arc("DD", pos2(510.0, 100.0)),
        ],
        home,
        body,
    )
}

/// QW5d: a pointer over an endpoint dot locks that dot's plan entry — the
/// dot outranks an arc sweep passing through the same point (AA's own arc
/// ends exactly there, a 0px tie), the nearest of two dots inside the 6px
/// radius wins over plan order, and a pointer outside the lens never hits.
#[test]
fn hit_test_locks_the_nearest_endpoint_dot() {
    let (plan, home, body) = hover_fixture();
    let proj = Projection::new(body);
    // On AA's marker: the dot beats its own arc's endpoint.
    assert_eq!(
        hit_test(pos2(300.0, 200.0), &plan, home, &proj),
        Some(Hit::Dot(0))
    );
    // Between BB (6px) and DD (4px): the nearer dot wins over plan order.
    assert_eq!(
        hit_test(pos2(506.0, 100.0), &plan, home, &proj),
        Some(Hit::Dot(3))
    );
    // Outside the lens body: nothing locks.
    assert_eq!(
        hit_test(pos2(800.0, 200.0), &plan, home, &proj),
        None,
        "a pointer off the lens never hits"
    );
}

/// QW5d: a pointer riding an arc sweep locks the nearest polyline — the
/// probe sits on CC's tessellated vertex ~2px from AA's sweep, so CC
/// (index 2) wins over the earlier AA entry; a graze past the dot radius
/// (+1px, beyond the arc tolerance too) hits nothing.
#[test]
fn hit_test_locks_the_nearest_arc_sweep() {
    let (plan, home, body) = hover_fixture();
    let proj = Projection::new(body);
    // NC1: the probe rides the painter's exact seam (the map-space bow —
    // byte-identical to the old screen fit at the identity view).
    let (c0, c1) = bow_controls_map(home, plan[2].at, proj.body, &proj.view);
    let probe = bezier_points(home, c0, c1, plan[2].at)[5];
    assert_eq!(
        hit_test(probe, &plan, home, &proj),
        Some(Hit::Arc(2)),
        "the nearest sweep wins over plan order"
    );
    let graze = pos2(plan[0].at.x + DOT_HIT_R + 1.0, plan[0].at.y);
    // The graze clears the arc tolerance by construction (4px < 7px).
    const {
        assert!(ARC_HIT_R < DOT_HIT_R + 1.0);
    }
    assert_eq!(
        hit_test(graze, &plan, home, &proj),
        None,
        "empty map beside the tolerances hits nothing"
    );
}

/// AB2: the bundled-trunk hit gate — `drawn` drops an entry's sweep from the
/// arc candidates, so a pointer riding only that (undrawn) phantom sweep
/// falls back to the next drawn sweep (or nothing); endpoint dots stay live
/// even with every sweep gated (every marker paints).
#[test]
fn hit_test_drawn_gates_the_undrawn_sweeps() {
    let (plan, home, body) = hover_fixture();
    let proj = Projection::new(body);
    let (c0, c1) = bow_controls_map(home, plan[2].at, proj.body, &proj.view);
    let probe = bezier_points(home, c0, c1, plan[2].at)[5];
    // The baseline: the all-drawn mask rides `hit_test` exactly.
    let all = [true; 4];
    assert_eq!(
        hit_test_drawn(probe, &plan, home, &proj, &all),
        hit_test(probe, &plan, home, &proj),
        "the all-drawn mask is the ungated baseline"
    );
    // Gate CC (index 2, the probe's own sweep) out: the probe (~2px from
    // AA's sweep) falls back to the drawn AA entry.
    let no_cc = [true, true, false, true];
    assert_eq!(
        hit_test_drawn(probe, &plan, home, &proj, &no_cc),
        Some(Hit::Arc(0)),
        "the gated phantom leaves the drawn AA sweep"
    );
    // Gate AA too: nothing within the arc tolerance → no hit.
    let no_cc_aa = [false, true, false, true];
    assert_eq!(
        hit_test_drawn(probe, &plan, home, &proj, &no_cc_aa),
        None,
        "an all-phantom neighbourhood hits nothing"
    );
    // Dots stay live even with every sweep gated.
    assert_eq!(
        hit_test_drawn(pos2(300.0, 200.0), &plan, home, &proj, &[false; 4]),
        Some(Hit::Dot(0)),
        "every marker paints — dots stay ungated"
    );
}

/// NC1: the hit region rides the map-space bow pixel-for-pixel under zoom —
/// a probe on the painter's exact curve (the same [`bow_controls_map`] seam
/// and tessellation the painter runs) locks its arc at 2.4×, so the hit test
/// and the painted sweep can never drift apart mid-gesture.
#[test]
fn hit_test_rides_the_rigid_bow_under_zoom() {
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0));
    let proj = Projection::with_view(body, Map2DView::at(2.4, vec2(0.283, 0.277)));
    let home = pos2(300.0, 220.0);
    let at = pos2(340.0, 208.0);
    let plan = vec![ArcPlan {
        cc: "AA".to_owned(),
        city: None,
        at,
        count: 1,
        crisp: true,
        proc: "AA-proc".to_owned(),
        remote: "10.0.0.1:443".to_owned(),
    }];
    // The painter's exact curve under the zoomed view: the probe rides its
    // tessellated midpoint (well clear of both endpoint dots).
    let (c0, c1) = bow_controls_map(home, at, proj.body, &proj.view);
    let probe = bezier_points(home, c0, c1, at)[12];
    assert!(
        proj.body.contains(probe),
        "the sweep midpoint rides the body"
    );
    assert_eq!(
        hit_test_drawn(probe, &plan, home, &proj, &[true]),
        Some(Hit::Arc(0)),
        "the probe on the rigid sweep locks its arc"
    );
}

/// QW5d + G1: the tooltip readout grammar — the bright place line over the
/// dim `{PROC} · {IP:port}` meta line: a single-row destination shows the
/// bare place, an aggregated group carries the ` · {n}` count on the place
/// line, and the meta names the representative row's process + remote.
#[test]
fn tooltip_lines_follow_the_grammar() {
    let (plan, _, _) = hover_fixture();
    assert_eq!(
        tooltip_lines(&plan, 0),
        vec!["AA".to_owned(), "AA-proc · 10.0.0.1:443".to_owned()]
    );
    // The count rides the place line when the destination aggregates.
    let mut two = plan.clone();
    two[0].count = 2;
    assert_eq!(
        tooltip_lines(&two, 0),
        vec!["AA · 2".to_owned(), "AA-proc · 10.0.0.1:443".to_owned()]
    );
}
