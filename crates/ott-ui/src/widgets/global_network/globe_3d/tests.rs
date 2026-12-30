//! GN5 unit tests: the orthographic projection (home-centered, far-side
//! honesty), the `30°` graticule limb breaks, the drag-rotate view, the
//! near/far arc plan (G1 dedupe + dim-not-hide), the QW6b great-circle seams
//! and the meta grammar.

use eframe::egui::{self, pos2, vec2, Rect};
use ott_core::GeoStatus;

use super::arcs;
use super::land::{land_dots, surface_ink, LandDot, DOT_R};
use super::{arc_plan, globe_meta, graticule, GlobeView, Ortho, YAW_PER_PX};
use crate::widgets::global_network::{map_2d, GlobalNetworkState};

/// The deterministic E15 §6 mock sheet.
fn mock() -> GlobalNetworkState {
    GlobalNetworkState::mock()
}

/// A fixed 740×500 lens body at the origin (the r2 left-column geometry).
fn ortho() -> Ortho {
    Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        GlobeView::default(),
    )
}

/// The default view centers the design home and hides the antipode (the
/// orthographic contract: far side never projects).
#[test]
fn home_centers_and_antipode_hides() {
    let o = ortho();
    let home = o
        .project(map_2d::HOME_LON, map_2d::HOME_LAT)
        .expect("home is the center");
    assert!((home - o.at).length() < 0.5, "home = {home}, at = {}", o.at);
    // The antipode of (40.7°N, 74°W) is (−40.7°N, 106°E): far side.
    assert!(!o.visible(106.0, -40.7));
    assert!(o.project(106.0, -40.7).is_none());
    // A point 30° off-center stays near-side.
    assert!(o.visible(map_2d::HOME_LON + 30.0, map_2d::HOME_LAT));
    // Everything projected sits inside the disc.
    for lon in (-180..180).step_by(15) {
        for lat in (-80..80).step_by(10) {
            if let Some(p) = o.project(lon as f32, lat as f32) {
                assert!(
                    (p - o.at).length() <= o.radius + 0.5,
                    "point {p} escapes the disc"
                );
            }
        }
    }
}

/// A 180° yaw puts the home on the far side (drag-rotate honesty).
#[test]
fn half_yaw_hides_the_home() {
    let mut view = GlobeView::default();
    view.apply_drag(vec2(-600.0, 0.0)); // 600px right-drag = 180°
    let o = Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        view,
    );
    assert!(!o.visible(map_2d::HOME_LON, map_2d::HOME_LAT));
    assert!(o.project(map_2d::HOME_LON, map_2d::HOME_LAT).is_none());
}

/// The graticule steps 30° (12 meridians + 5 parallels at minimum), keeps the
/// equator flagged, and stays inside the body.
#[test]
fn graticule_steps_30_inside_body() {
    let o = ortho();
    let lines = graticule(&o);
    assert!(lines.len() >= 17, "lines = {}", lines.len());
    assert!(lines.iter().any(|l| l.equator), "equator is flagged");
    for line in &lines {
        assert!(line.points.len() >= 2);
        for p in &line.points {
            assert!(o.body.contains(*p), "point {p} escapes the body");
        }
    }
}

/// Drag rotates yaw/pitch with the documented signs and clamps the pitch so
/// the center stays on the sphere.
#[test]
fn drag_rotates_and_clamps() {
    let mut v = GlobeView::default();
    v.apply_drag(vec2(-100.0, 0.0));
    assert!((v.yaw - 100.0 * YAW_PER_PX).abs() < 1e-3, "yaw = {}", v.yaw);
    v.apply_drag(vec2(0.0, 10.0));
    assert!((v.pitch - 3.0).abs() < 1e-3, "pitch = {}", v.pitch);
    v.apply_drag(vec2(0.0, 10_000.0));
    let (lat, _) = v.center();
    assert!(lat <= 89.0 + 1e-3, "center lat = {lat}");
    v.apply_drag(vec2(0.0, -100_000.0));
    let (lat, _) = v.center();
    assert!(lat >= -89.0 - 1e-3, "center lat = {lat}");
}

/// NC5: the view rides its home — `center` + `globe_meta` are home-relative
/// (the resolved city pins verbatim), and the pitch clamp rides the home
/// latitude too: a 0°N home floors the tilt at −89° (the design-default
/// 40.7°N home would floor it at −129.7°), and the center stays on the
/// sphere at every home.
#[test]
fn view_rides_the_dynamic_home() {
    let v = GlobeView {
        home: (52.5, 13.4),
        ..Default::default()
    };
    assert_eq!(v.center(), (52.5, 13.4));
    assert_eq!(globe_meta(&v), "centered on 52.5°N 13.4°E");
    let mut d = GlobeView {
        home: (0.0, 0.0),
        ..Default::default()
    };
    d.apply_drag(vec2(0.0, -1000.0));
    assert_eq!(d.pitch, -89.0, "the clamp rides the home latitude");
    assert_eq!(d.center().0, -89.0, "the center stays on the sphere");
}

/// The arc plan splits the r2 story into dedup destinations (G1): 5 near-side
/// arcs (US ×3 · BR · GB · DE · FR folded to one landing each) and the
/// far-side hidden tally (JP ×2 · SG ×1), all crisp unfiltered.
#[test]
fn arc_plan_splits_near_and_far() {
    let plan = arc_plan(&mock(), &ortho());
    assert_eq!(plan.near.len(), 5);
    assert!(plan.near.iter().all(|a| a.crisp), "no filter → all crisp");
    let us = plan.near.iter().find(|a| a.cc == "US").expect("US near");
    assert_eq!(us.count, 3, "the three US rows fold into one arc");
    let far: Vec<(&str, usize)> = plan.far.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    assert_eq!(far, vec![("JP", 2), ("SG", 1)]);
}

/// Dim-not-hide on the globe: the discord filter dims (never removes) the
/// non-matching arcs — US + DE stay crisp (any group row match), the rest dim.
#[test]
fn arc_plan_dims_without_hiding() {
    let mut state = mock();
    state.set_process(Some("discord"));
    let plan = arc_plan(&state, &ortho());
    assert_eq!(plan.near.len(), 5, "the lens hides nothing");
    assert_eq!(plan.near.iter().filter(|a| a.crisp).count(), 2);
    assert_eq!(plan.near.iter().filter(|a| !a.crisp).count(), 3);
}

/// U2: every arc pixel of every near-side arc — and every far destination's
/// G2 wrap-over stub — stays inside the lens **body** across the whole
/// drag-rotate sweep and within the `(1 + LIFT_MAX) × radius` headroom the
/// disc reserves: the elevated arches ride above the rim by design, but the
/// reserved headroom keeps every drawn sample off the frame border (the old
/// screen-space bezier bow bulged past the rim on limb-hugging chords).
#[test]
fn great_circle_arcs_never_leave_the_body() {
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0));
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    let mut drawn = 0;
    for yaw in (0..360).step_by(45) {
        for pitch in [-40.0, 0.0, 40.0] {
            let o = Ortho::new(
                body,
                GlobeView {
                    yaw: yaw as f32,
                    pitch,
                    ..Default::default()
                },
            );
            let plan = arc_plan(&mock(), &o);
            for arc in &plan.near {
                for run in arcs::great_circle_runs(&o, home_geo, arc.to) {
                    assert!(run.len() >= 2, "runs only carry real polylines");
                    for p in &run {
                        assert!(
                            o.body.contains(*p)
                                && (*p - o.at).length() as f64
                                    <= (1.0 + arcs::LIFT_MAX) * o.radius as f64 + 0.5,
                            "arc pixel {p} escapes the body/headroom (yaw {yaw}, pitch {pitch}, {})",
                            arc.cc
                        );
                    }
                    drawn += run.len();
                }
            }
            for fa in &plan.far_arcs {
                for run in arcs::great_circle_runs(&o, home_geo, fa.to) {
                    for p in &run {
                        assert!(
                            o.body.contains(*p)
                                && (*p - o.at).length() as f64
                                    <= (1.0 + arcs::LIFT_MAX) * o.radius as f64 + 0.5,
                            "stub pixel {p} escapes the body/headroom (yaw {yaw}, pitch {pitch})"
                        );
                    }
                    drawn += run.len();
                }
            }
        }
    }
    assert!(drawn > 0, "the sweep actually draws arcs");
}

/// The home-centered view: every near arc is one clean run that starts on the
/// home marker and ends exactly on its endpoint ring (the arc connects the
/// two markers — no phantom center start, no detached landing).
#[test]
fn arcs_run_from_home_to_their_marker() {
    let o = ortho();
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    let home_at = o
        .project(map_2d::HOME_LON, map_2d::HOME_LAT)
        .expect("home is near");
    let plan = arc_plan(&mock(), &o);
    assert_eq!(plan.near.len(), 5);
    for arc in &plan.near {
        let runs = arcs::great_circle_runs(&o, home_geo, arc.to);
        // The landing sits < 90° from the center (= home) and the angular
        // distance from home grows monotonically along the minor arc — the
        // whole sweep stays near-side: exactly one run.
        assert_eq!(runs.len(), 1, "{} draws one run", arc.cc);
        let pts = &runs[0];
        assert!(
            (pts[0] - home_at).length() < 0.01,
            "{} starts on home",
            arc.cc
        );
        let last = pts.last().expect("runs carry points");
        assert!(
            (*last - arc.at).length() < 0.01,
            "{} lands on its marker ({last} vs {})",
            arc.cc,
            arc.at
        );
    }
}

/// QW6b occlusion grammar + U2 lift: a 180° yaw puts the home just past the
/// limb, so every near arc's hidden stretch stays behind the globe — the
/// visible run emerges at the rim (its elevated samples arching slightly
/// above the limb, `x² + y² > 1`), never as a phantom line radiating from
/// the disc centre — and lands on its marker.
#[test]
fn occluded_arcs_emerge_from_the_limb() {
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0));
    let o = Ortho::new(
        body,
        GlobeView {
            yaw: 180.0,
            pitch: 0.0,
            ..Default::default()
        },
    );
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    let plan = arc_plan(&mock(), &o);
    // GB/DE/FR + JP + SG sit within 90° of the rotated center; the US ×3 and
    // BR destinations stay on the far side (G1: one landing per destination).
    assert_eq!(plan.near.len(), 5, "the near-side set follows the rotation");
    let far: Vec<(&str, usize)> = plan.far.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    assert_eq!(
        far,
        vec![("US", 3), ("BR", 1)],
        "the far-side tally follows the rotation"
    );
    for arc in &plan.near {
        let runs = arcs::great_circle_runs(&o, home_geo, arc.to);
        // Home sits just past the limb: the angular distance from the centre
        // falls monotonically 98.6° → < 90°, so the run splits the limb
        // exactly once.
        assert_eq!(runs.len(), 1, "{} crosses the limb once", arc.cc);
        let pts = &runs[0];
        let first_d = (pts[0] - o.at).length();
        assert!(
            first_d >= 0.9 * o.radius,
            "{} emerges at the rim ({first_d:.1} vs r {:.1})",
            arc.cc,
            o.radius
        );
        for p in pts {
            assert!(
                o.body.contains(*p)
                    && (*p - o.at).length() as f64
                        <= (1.0 + arcs::LIFT_MAX) * o.radius as f64 + 0.5,
                "occluded arc pixel {p} escapes the body/headroom"
            );
        }
        let last = pts.last().expect("runs carry points");
        assert!(
            (*last - arc.at).length() < 0.01,
            "{} lands on its marker",
            arc.cc
        );
    }
}

/// A press-and-drag across the body rotates the shared view (a right drag
/// decreases yaw; a still press never rotates).
#[test]
fn drag_on_body_rotates_the_globe() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let mut state = mock();
    let p0 = pos2(300.0, 300.0);
    let p1 = pos2(360.0, 300.0);
    let p2 = pos2(400.0, 300.0);
    // Four passes mirror the real hit-test lag: pass 1 registers the widget,
    // pass 2 presses it, passes 3–4 drag across it.
    let passes: Vec<Vec<egui::Event>> = vec![
        vec![egui::Event::PointerMoved(p0)],
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![egui::Event::PointerMoved(p1)],
        vec![egui::Event::PointerMoved(p2)],
    ];
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    for events in passes {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("drag_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::paint_lens(&mut child, rect, &mut state);
        });
        output.textures_delta.clear();
    }
    assert!(state.globe().yaw < 0.0, "right-drag decreases yaw");
    assert!(state.globe().pitch.abs() < 1e-3, "no vertical motion");
}

/// The lens-frame meta formats the live view center (r2 grammar).
#[test]
fn globe_meta_formats_the_center() {
    assert_eq!(
        globe_meta(&GlobeView::default()),
        "centered on 40.7°N 74.0°W"
    );
    let v = GlobeView {
        yaw: 200.0, // −74 + 200 = 126°E
        ..Default::default()
    };
    assert_eq!(globe_meta(&v), "centered on 40.7°N 126.0°E");
}

/// QW6a: the surface paints every near-side land cell inside the disc, culls
/// the far side (strictly fewer dots than the whole mask), and shades toward
/// the limb — screen distance grows as depth falls.
#[test]
fn land_dots_cover_the_near_side_only() {
    let o = ortho();
    let dots = land_dots(&o);
    assert!(!dots.is_empty(), "the near hemisphere has land");
    assert!(
        dots.len() < map_2d::mask::land_dots(),
        "the far side is culled"
    );
    for d in &dots {
        assert!(
            (d.at - o.at).length() <= o.radius + 0.5,
            "dot {:?} escapes the disc",
            d.at
        );
        assert!(d.depth > 0.0 && d.depth <= 1.0, "depth = {}", d.depth);
    }
    let mut sorted: Vec<&LandDot> = dots.iter().collect();
    sorted.sort_by(|a, b| {
        (a.at - o.at)
            .length()
            .partial_cmp(&(b.at - o.at).length())
            .unwrap()
    });
    for w in sorted.windows(2) {
        assert!(
            w[0].depth >= w[1].depth - 1e-3,
            "depth rises off-centre: {:?} then {:?}",
            w[0],
            w[1]
        );
    }
}

/// The surface tracks the view: a Fibonacci land dot paints within one cell
/// pitch (~10px) of the view centre on the home side; a 180° yaw culls it and
/// paints the opposite hemisphere around the rotated centre instead.
#[test]
fn land_dots_track_the_view_center() {
    let o = ortho();
    assert!(
        land_dots(&o).iter().any(|d| (d.at - o.at).length() < 10.0),
        "a land dot paints near the home-side view centre"
    );
    // 180° yaw (600px right-drag): the home side hides, central Asia paints.
    let mut view = GlobeView::default();
    view.apply_drag(vec2(-600.0, 0.0));
    let o2 = Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        view,
    );
    assert!(
        o2.project(map_2d::HOME_LON, map_2d::HOME_LAT).is_none(),
        "the home side is culled"
    );
    let asia_at = o2.project(107.0, 41.0).expect("Asia side is near");
    assert!(
        land_dots(&o2)
            .iter()
            .any(|d| (d.at - asia_at).length() < 10.0),
        "the opposite hemisphere paints too"
    );
}

/// The fade darkens toward the limb but never goes translucent — a scaled
/// alpha would blend the rim dots into the disc fill and blank them out.
#[test]
fn surface_ink_fades_without_going_translucent() {
    let rim = surface_ink(0.0);
    let mid = surface_ink(0.5);
    let centre = surface_ink(1.0);
    assert_eq!(
        centre,
        map_2d::LAND_INK,
        "full ink at the sub-view point (the U3 Option A quiet land tier)"
    );
    for c in [rim, mid, centre] {
        assert_eq!(c.a(), 255, "the ink stays opaque");
    }
    assert!(
        rim.r() < mid.r() && mid.r() < centre.r(),
        "ink falls off toward the limb"
    );
}

/// The GEO-OFFLINE gate (E15 §3.4): `paint_surface` hides the continent
/// geometry until the geo DB reports `Loaded` — the gate the GN4 world
/// painter rides. Counted as the exact `DOT_R` circles it emits.
#[test]
fn surface_paints_only_when_geo_is_loaded() {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let o = ortho();
    let expected = land_dots(&o).len();
    let dot_circles = |geo: &GeoStatus| {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("land_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::land::paint_surface(child.painter(), &o, geo);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter(|c| {
                matches!(
                    c.shape,
                    egui::epaint::Shape::Circle(ref s) if (s.radius - DOT_R).abs() < 1e-4
                )
            })
            .count()
    };
    assert_eq!(
        dot_circles(&GeoStatus::Missing),
        0,
        "GEO-OFFLINE hides the continent geometry"
    );
    let state = mock();
    assert_eq!(
        dot_circles(state.geo()),
        expected,
        "Loaded paints every near-side land dot"
    );
}
