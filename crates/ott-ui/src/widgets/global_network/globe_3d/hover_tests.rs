//! QW6c unit tests: the globe hover seam — nearest-marker / great-circle
//! hit-testing over the real arc plan, the shared tooltip grammar and the
//! plan-carried tooltip payload. The geometry fixture is the deterministic
//! E15 §6 mock over the fixed 740×500 lens body (the `tests.rs` grammar).

use eframe::egui::{pos2, vec2, Pos2, Rect};
use ott_core::SocketState;

use super::hover::{hit_test, tooltip_lines, Hit};
use super::{arc_plan, arcs, GlobeArc, GlobeArcPlan, GlobeView, Ortho};
use crate::widgets::global_network::{
    map_2d::{
        self,
        hover::{poly_dist, ARC_HIT_R, DOT_HIT_R},
    },
    GlobalNetworkState,
};

/// The design home geography — every globe sweep starts here (QW6b).
const HOME_GEO: (f32, f32) = (map_2d::HOME_LAT, map_2d::HOME_LON);

/// The deterministic E15 §6 mock sheet.
fn mock() -> GlobalNetworkState {
    GlobalNetworkState::mock()
}

/// A fixed 740×500 lens body at the origin (the `tests.rs` geometry).
fn ortho() -> Ortho {
    Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        GlobeView::default(),
    )
}

/// A synthetic near arc whose `to` coincides with the home: the great-circle
/// seam degenerates (no sweep), so the entry exercises the **dot** grammar in
/// isolation — the marker sits wherever the test places it.
fn synth_arc(cc: &str, at: Pos2, proc: &str, remote: &str) -> GlobeArc {
    GlobeArc {
        cc: cc.to_owned(),
        city: None,
        to: HOME_GEO,
        at,
        count: 1,
        crisp: true,
        proc: proc.to_owned(),
        remote: remote.to_owned(),
    }
}

/// QW6c: a pointer over an endpoint marker locks that dot's plan entry — the
/// dot outranks its own arc's landing (every sweep ends exactly on its
/// marker, a 0px tie), the nearer of two markers wins over plan order, and a
/// pointer outside the lens never hits.
#[test]
fn hit_test_locks_the_nearest_endpoint_marker() {
    let o = ortho();
    let plan = GlobeArcPlan {
        near: vec![
            synth_arc("AA", pos2(300.0, 200.0), "AA-proc", "10.0.0.1:443"),
            synth_arc("BB", pos2(308.0, 200.0), "BB-proc", "10.0.0.2:443"),
        ],
        far: vec![],
        far_arcs: vec![],
    };
    // On AA's marker: the dot beats its own (degenerate) sweep's endpoint.
    assert_eq!(
        hit_test(pos2(300.0, 200.0), &o, &plan, HOME_GEO),
        Some(Hit::Dot(0))
    );
    // Between AA (5px) and BB (3px): the nearer marker wins over plan order.
    assert_eq!(
        hit_test(pos2(305.0, 200.0), &o, &plan, HOME_GEO),
        Some(Hit::Dot(1))
    );
    // Outside the lens body: nothing locks.
    assert_eq!(
        hit_test(pos2(800.0, 200.0), &o, &plan, HOME_GEO),
        None,
        "a pointer off the lens never hits"
    );
}

/// QW6c: the real plan's dot grammar — a pointer on the first near-side
/// marker locks it as a dot (the sweep lands on the same pixel), the empty
/// disc between the sweep fan and the rim locks nothing, and every marker
/// stays hittable where it projects.
#[test]
fn hit_test_locks_real_markers_and_spares_the_empty_disc() {
    let o = ortho();
    let plan = arc_plan(&mock(), &o);
    assert_eq!(plan.near.len(), 5, "the fixture plots five near arcs");
    // On the first marker: the dot wins the 0px tie with its own landing.
    let first = plan.near[0].at;
    assert_eq!(hit_test(first, &o, &plan, HOME_GEO), Some(Hit::Dot(0)));
    // Every marker locks (the dot pass scans the whole plan).
    for (i, arc) in plan.near.iter().enumerate() {
        assert_eq!(
            hit_test(arc.at, &o, &plan, HOME_GEO),
            Some(Hit::Dot(i)),
            "marker {} ({}) locks",
            i,
            arc.cc
        );
    }
    // The empty disc: 0.95R due east of the view centre — past the whole
    // sweep fan (every marker + run sits inside ~0.84R of the centre in the
    // default view) and inside the body.
    let probe = o.at + vec2(0.95 * o.radius, 0.0);
    assert!(o.body.contains(probe), "the probe stays inside the body");
    for arc in &plan.near {
        assert!(
            (probe - arc.at).length() > DOT_HIT_R,
            "{}'s marker reaches the empty disc",
            arc.cc
        );
        for run in arcs::great_circle_runs(&o, HOME_GEO, arc.to) {
            assert!(
                poly_dist(probe, &run) > ARC_HIT_R,
                "{}'s sweep reaches the empty disc",
                arc.cc
            );
        }
    }
    assert_eq!(
        hit_test(probe, &o, &plan, HOME_GEO),
        None,
        "the empty disc beside the tolerances hits nothing"
    );
}

/// QW6c: a pointer riding a great-circle sweep locks that sweep — the probe
/// sits on the BR arc's tessellation ~5 samples short of the landing (the
/// isolated southern landing, clear of the EU/US sweep fans): it clears every
/// endpoint dot and rides exactly one sweep within the tolerance, so the arc
/// hit lands on BR's index.
#[test]
fn hit_test_locks_the_great_circle_sweep() {
    let o = ortho();
    let plan = arc_plan(&mock(), &o);
    let br = plan
        .near
        .iter()
        .position(|a| a.cc == "BR")
        .expect("the mock plots BR");
    let runs = arcs::great_circle_runs(&o, HOME_GEO, plan.near[br].to);
    assert_eq!(runs.len(), 1, "the default view draws BR as one run");
    let pts = &runs[0];
    let probe = pts[pts.len() - 5];
    // Precondition 1: the probe clears every endpoint dot (the dot pass
    // never shadows the arc under test).
    for arc in &plan.near {
        assert!(
            (probe - arc.at).length() > DOT_HIT_R,
            "the probe grazes {}'s marker",
            arc.cc
        );
    }
    // Precondition 2: exactly one sweep rides within the tolerance.
    let within: Vec<usize> = plan
        .near
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            arcs::great_circle_runs(&o, HOME_GEO, a.to)
                .iter()
                .any(|run| poly_dist(probe, run) <= ARC_HIT_R)
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(within, vec![br], "the probe rides exactly BR's sweep");
    assert_eq!(
        hit_test(probe, &o, &plan, HOME_GEO),
        Some(Hit::Arc(br)),
        "the swept arc locks"
    );
}

/// QW6c + G1: the tooltip readout grammar — the bright place line over the
/// dim `{PROC} · {IP:port}` meta line (the shared one source with the 2D
/// map): a single-row destination shows the bare place, an aggregated group
/// carries the ` · {n}` count on the place line.
#[test]
fn tooltip_lines_follow_the_grammar() {
    let plan = GlobeArcPlan {
        near: vec![synth_arc(
            "AA",
            pos2(300.0, 200.0),
            "AA-proc",
            "10.0.0.1:443",
        )],
        far: vec![],
        far_arcs: vec![],
    };
    assert_eq!(
        tooltip_lines(&plan, 0),
        vec!["AA".to_owned(), "AA-proc · 10.0.0.1:443".to_owned()]
    );
    // The count rides the place line when the destination aggregates.
    let mut two = plan.clone();
    two.near[0].count = 2;
    assert_eq!(
        tooltip_lines(&two, 0),
        vec!["AA · 2".to_owned(), "AA-proc · 10.0.0.1:443".to_owned()]
    );
}

/// QW6c + G1: the arc plan carries the tooltip payload — every near-side
/// entry aggregates exactly its destination's EST rows and names the
/// representative row's process group + the ledger's remote-endpoint grammar
/// (never a fabricated address), so the tooltip never re-derives row data.
#[test]
fn arc_plan_carries_the_tooltip_payload() {
    let state = mock();
    let o = ortho();
    let plan = arc_plan(&state, &o);
    assert_eq!(plan.near.len(), 5);
    for a in &plan.near {
        let rows: Vec<_> = state
            .rows()
            .iter()
            .filter(|r| r.cc == a.cc && r.row.state == SocketState::Established)
            .collect();
        assert!(!rows.is_empty(), "{} has ledger rows", a.cc);
        assert_eq!(
            rows.len(),
            a.count,
            "{} aggregates exactly its EST rows",
            a.cc
        );
        assert!(
            rows.iter().any(|r| r.proc_group() == a.proc),
            "{} carries a real proc group",
            a.cc
        );
        assert!(
            rows.iter()
                .any(|r| a.remote == map_2d::hover::remote_summary(&r.row)),
            "{} carries the ledger remote grammar",
            a.cc
        );
        assert!(a.remote.contains(':'), "the remote carries a port");
    }
}
