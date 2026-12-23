//! GN5 unit tests: the orthographic projection (home-centered, far-side
//! honesty), the `30°` graticule limb breaks, the drag-rotate view, the
//! near/far arc plan (dim-not-hide) and the radial-bow / meta seams.

use eframe::egui::{self, pos2, vec2, Pos2, Rect};

use super::{arc_plan, globe_meta, graticule, radial_bow, GlobeView, Ortho, YAW_PER_PX};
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

/// The arc plan splits the r2 story: 7 near-side arcs (US ×3 · BR · GB · DE ·
/// FR) and the far-side hidden tally (JP ×2 · SG ×1), all crisp unfiltered.
#[test]
fn arc_plan_splits_near_and_far() {
    let plan = arc_plan(&mock(), &ortho());
    assert_eq!(plan.near.len(), 7);
    assert!(plan.near.iter().all(|a| a.crisp), "no filter → all crisp");
    let far: Vec<(&str, usize)> = plan.far.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    assert_eq!(far, vec![("JP", 2), ("SG", 1)]);
}

/// Dim-not-hide on the globe: the discord filter dims (never removes) the
/// non-matching arcs — US + DE stay crisp, the rest dim.
#[test]
fn arc_plan_dims_without_hiding() {
    let mut state = mock();
    state.set_process(Some("discord"));
    let plan = arc_plan(&state, &ortho());
    assert_eq!(plan.near.len(), 7, "the lens hides nothing");
    assert_eq!(plan.near.iter().filter(|a| a.crisp).count(), 2);
    assert_eq!(plan.near.iter().filter(|a| !a.crisp).count(), 5);
}

/// The radial bow pushes the control point outward from the disc center.
#[test]
fn radial_bow_pushes_outward() {
    let ctrl = radial_bow(Pos2::ZERO, pos2(100.0, -50.0), pos2(100.0, 50.0));
    assert!(ctrl.x > 100.0, "right-side chord bows right: {ctrl}");
    let ctrl = radial_bow(Pos2::ZERO, pos2(-100.0, -50.0), pos2(-100.0, 50.0));
    assert!(ctrl.x < -100.0, "left-side chord bows left: {ctrl}");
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
