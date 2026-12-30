//! G2 unit tests: the opposite-side-of-sphere handling on the globe — the
//! near-side-only HOME marker (no ghost at the disc centre when the view
//! rotates away from home) and the far destinations' limb wrap-over stubs
//! (the great circle's visible near-side stretch, kept out of the hover plan).

use eframe::egui::{self, pos2, vec2, Rect};

use super::arcs;
use super::hover::hit_test;
use super::{arc_plan, GlobeView, Ortho, YAW_PER_PX};
use crate::widgets::global_network::{map_2d, GlobalNetworkState};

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

/// G2 fix 1 (painter-level): the HOME marker is near-side-only — the default
/// view paints it, and a 180° yaw (home behind the limb) paints zero HOME
/// crosshairs/captions: the old `unwrap_or(ortho.at)` ghosted a HOME marker
/// at the disc centre. The 5.0px ring is the marker's fingerprint — the only
/// 5.0px circle in the lens (endpoint markers ride 3.0/1.2, the hover lock
/// ring 5.5 needs a pointer, land dots 1.4, the rim the disc radius).
#[test]
fn home_marker_paints_only_on_the_near_side() {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let home_rings = |yaw_deg: f32| {
        let mut state = mock();
        // The drag grammar's sign: a left drag of −600px yaws +180°.
        state
            .globe_mut()
            .apply_drag(vec2(-yaw_deg / YAW_PER_PX, 0.0));
        let input = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("home_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::paint_lens(&mut child, rect, &mut state);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter(|c| {
                matches!(
                    c.shape,
                    egui::epaint::Shape::Circle(ref s) if (s.radius - 5.0).abs() < 1e-4
                )
            })
            .count()
    };
    assert_eq!(
        home_rings(0.0),
        1,
        "the default view paints the HOME marker"
    );
    assert_eq!(
        home_rings(180.0),
        0,
        "a 180° yaw hides the HOME marker — never a ghost at the disc centre"
    );
}

/// G2 fix 2: a far-side destination stays occluded — out of `plan.near` (no
/// marker, no label), counted in the `FAR SIDE` tally — but it carries a
/// wrap-over stub: the elevated great circle from the visible home runs up to
/// the horizon limb and arches above it (U2: the samples clearing the limb
/// draw, `x² + y² > 1`), so the arc wraps around the back of the sphere
/// instead of vanishing at the rim. The landing itself stays occluded (no
/// marker, no label — the `FAR SIDE` tally + the ledger carry it), and every
/// stub sample stays inside the reserved headroom + the body.
#[test]
fn far_destinations_keep_a_limb_wrap_stub() {
    let o = ortho();
    let plan = arc_plan(&mock(), &o);
    // JP ×2 + SG stay far: out of the near plan, in the tally…
    assert!(plan.near.iter().all(|a| a.cc != "JP" && a.cc != "SG"));
    let far: Vec<(&str, usize)> = plan.far.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    assert_eq!(far, vec![("JP", 2), ("SG", 1)]);
    // …and one wrap-over stub each.
    assert_eq!(plan.far_arcs.len(), 2, "one stub per far destination");
    let home_at = o
        .project(map_2d::HOME_LON, map_2d::HOME_LAT)
        .expect("home is near in the default view");
    for fa in &plan.far_arcs {
        assert!(fa.crisp, "unfiltered → the stub stays crisp");
        let runs = arcs::great_circle_runs(&o, HOME_GEO, fa.to);
        // The view centre *is* the home, so the sweep's angular distance from
        // the centre grows monotonically 0° → ω: exactly one visible run —
        // home → limb (the landing itself never projects).
        assert_eq!(runs.len(), 1, "far {:?} wraps as one run", fa.to);
        let pts = &runs[0];
        assert!(
            (pts[0] - home_at).length() < 0.01,
            "the stub starts on the home marker"
        );
        let last = pts.last().expect("runs carry points");
        assert!(
            (*last - o.at).length() >= 0.9 * o.radius,
            "the stub wraps up to the limb ({last:?} vs r {:.1})",
            o.radius
        );
        for p in pts {
            assert!(
                o.body.contains(*p)
                    && (*p - o.at).length() as f64
                        <= (1.0 + arcs::LIFT_MAX) * o.radius as f64 + 0.5,
                "stub pixel {p} escapes the body/headroom"
            );
        }
    }
}

/// G2: the stub inherits the group's filter crispness (G1 semantics) and
/// stays out of the hover plan — the process filter leaves JP/SG unmatched
/// (firefox owns neither row: both stubs dim, still drawn), and a probe
/// riding a stub's run can only lock a *near* plan entry or nothing, never
/// a mis-indexed stub.
#[test]
fn far_stubs_inherit_crispness_and_never_mis_index() {
    let o = ortho();
    let mut state = mock();
    state.set_process(Some("firefox"));
    let plan = arc_plan(&state, &o);
    assert_eq!(
        plan.far_arcs.len(),
        2,
        "the filter dims the stubs, hides none"
    );
    assert!(
        plan.far_arcs.iter().all(|fa| !fa.crisp),
        "the firefox filter dims the JP/SG stubs"
    );
    for fa in &plan.far_arcs {
        for run in arcs::great_circle_runs(&o, HOME_GEO, fa.to) {
            for p in &run {
                if let Some(hit) = hit_test(*p, &o, &plan, HOME_GEO) {
                    assert!(
                        hit.index() < plan.near.len(),
                        "a far-stub probe mis-indexes the hover plan"
                    );
                }
            }
        }
    }
}
