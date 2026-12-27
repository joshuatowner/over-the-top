//! GN5 unit tests: the orthographic projection (home-centered, far-side
//! honesty), the `30°` graticule limb breaks, the drag-rotate view, the
//! near/far arc plan (dim-not-hide), the QW6b great-circle / sphere-fan
//! seams and the meta grammar.

use eframe::egui::{self, pos2, vec2, Rect};
use ott_core::GeoStatus;

use super::arcs::{self, FAN_DEG_BASE, FAN_DEG_STEP};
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

/// Unit vector of a `(lat, lon)` point (degrees) — an independent check for
/// the fan seam (the module's own conversion is not trusted here).
fn unit_vec(ll: (f32, f32)) -> [f64; 3] {
    let p = ll.0.to_radians() as f64;
    let l = ll.1.to_radians() as f64;
    [p.cos() * l.cos(), p.cos() * l.sin(), p.sin()]
}

/// QW6b: every arc pixel of every near-side arc stays inside the disc across
/// the whole drag-rotate sweep — the "lines going into space" contract (the
/// old screen-space bezier bow bulged past the rim on limb-hugging chords).
#[test]
fn great_circle_arcs_never_leave_the_disc() {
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
                },
            );
            let plan = arc_plan(&mock(), &o);
            for arc in &plan.near {
                for run in arcs::great_circle_runs(&o, home_geo, arc.to) {
                    assert!(run.len() >= 2, "runs only carry real polylines");
                    for p in &run {
                        assert!(
                            (*p - o.at).length() <= o.radius + 0.5,
                            "arc pixel {p} escapes the disc (yaw {yaw}, pitch {pitch}, {})",
                            arc.cc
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
    assert_eq!(plan.near.len(), 7);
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

/// QW6b occlusion grammar: a 180° yaw puts home exactly at the antipode, so
/// every near arc crosses the limb exactly once — the hidden stretch vanishes
/// and the visible run emerges at the rim (never a phantom line radiating
/// from the disc center) and lands on its marker.
#[test]
fn occluded_arcs_emerge_from_the_limb() {
    let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0));
    let o = Ortho::new(
        body,
        GlobeView {
            yaw: 180.0,
            pitch: 0.0,
        },
    );
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    let plan = arc_plan(&mock(), &o);
    // GB/DE/FR + JP ×2 + SG sit within 90° of the rotated center; US ×3 and
    // BR stay on the far side.
    assert_eq!(plan.near.len(), 6, "the near-side set follows the rotation");
    let far: Vec<(&str, usize)> = plan.far.iter().map(|(c, n)| (c.as_str(), *n)).collect();
    assert_eq!(
        far,
        vec![("US", 3), ("BR", 1)],
        "the far-side tally follows the rotation"
    );
    for arc in &plan.near {
        let runs = arcs::great_circle_runs(&o, home_geo, arc.to);
        // Home is exactly antipodal to the view center: the angular distance
        // from the center falls monotonically 180° → < 90°, so the run splits
        // the limb exactly once.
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
                (*p - o.at).length() <= o.radius + 0.5,
                "occluded arc pixel {p} escapes the disc"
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

/// The QW6b fan rides the sphere: ordinal 1 sits on the centroid; later rows
/// rotate it by exactly the fan radius in degrees of arc (deterministic,
/// distinct) — the landing point can never leave the surface.
#[test]
fn fan_rotates_the_landing_point_on_the_sphere() {
    let centroid = (39.8, -98.6); // US
    assert_eq!(
        arcs::fan_latlon(centroid, 1),
        centroid,
        "ordinal 1 sits on the centroid"
    );
    let base = unit_vec(centroid);
    for ordinal in [2usize, 3, 4] {
        let fan = arcs::fan_latlon(centroid, ordinal);
        assert_ne!(fan, centroid, "ordinal {ordinal} leaves the centroid");
        assert_eq!(arcs::fan_latlon(centroid, ordinal), fan, "deterministic");
        let v = unit_vec(fan);
        let dot = (base[0] * v[0] + base[1] * v[1] + base[2] * v[2]).clamp(-1.0, 1.0);
        let deg = dot.acos().to_degrees();
        let want = (FAN_DEG_BASE + FAN_DEG_STEP * ordinal as f32) as f64;
        assert!(
            (deg - want).abs() < 0.01,
            "ordinal {ordinal}: {deg:.3}° vs {want:.3}°"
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

/// The 2° mask cell containing `(lon, lat)` + its centre — the cell-centre
/// grammar `land_dots` resamples (row 0 = 90..88°N, col 0 = 180..178°W).
fn cell_of(lon: f32, lat: f32) -> (usize, usize, f32, f32) {
    let col = ((lon + 180.0) / map_2d::mask::STEP) as usize;
    let row = ((90.0 - lat) / map_2d::mask::STEP) as usize;
    (
        col,
        row,
        -180.0 + (col as f32 + 0.5) * map_2d::mask::STEP,
        90.0 - (row as f32 + 0.5) * map_2d::mask::STEP,
    )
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

/// The surface tracks the view: the home cell paints at the default centre;
/// a 180° yaw culls it and paints the opposite hemisphere instead.
#[test]
fn land_dots_track_the_view_center() {
    let (col, row, clon, clat) = cell_of(map_2d::HOME_LON, map_2d::HOME_LAT);
    assert!(map_2d::mask::is_land(col, row), "the home cell is land");
    let o = ortho();
    let home_at = o.project(clon, clat).expect("home side is near");
    assert!(
        land_dots(&o)
            .iter()
            .any(|d| (d.at - home_at).length() < 0.01),
        "the home-side cell paints a dot"
    );
    // 180° yaw (600px right-drag): the home cell hides, central Asia paints.
    let mut view = GlobeView::default();
    view.apply_drag(vec2(-600.0, 0.0));
    let o2 = Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        view,
    );
    assert!(o2.project(clon, clat).is_none(), "the home cell is culled");
    let (col2, row2, clon2, clat2) = cell_of(107.0, 41.0); // Inner Mongolia
    assert!(map_2d::mask::is_land(col2, row2), "the Asia cell is land");
    let asia_at = o2.project(clon2, clat2).expect("Asia side is near");
    assert!(
        land_dots(&o2)
            .iter()
            .any(|d| (d.at - asia_at).length() < 0.01),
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
        crate::theme::INK_DIM,
        "full ink at the sub-view point"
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
