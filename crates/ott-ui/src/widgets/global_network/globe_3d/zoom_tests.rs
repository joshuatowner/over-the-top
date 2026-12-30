//! NM3 unit tests: the zoom seam's clamps, the orthographic magnification
//! (the disc radius scales linearly, the angular visibility never moves, the
//! elevated-arc headroom invariant survives), the meta prefix and the
//! headless wheel/drag/reset wiring through the real [`super::paint_lens`]
//! (the NM2 `map_2d::view_tests` multi-pass grammar).

use eframe::egui::{self, pos2, vec2, Rect};

use super::arcs;
use super::zoom::{clamp_zoom, ZOOM_MAX, ZOOM_MIN};
use super::{arc_plan, globe_meta, GlobeView, Ortho};
use crate::widgets::global_network::{map_2d, GlobalNetworkState};

/// A fixed 740×500 lens body at the origin (the `tests.rs` geometry).
fn body() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0))
}

/// The view at `zoom` (identity rotation).
fn view_at(zoom: f32) -> GlobeView {
    GlobeView {
        zoom,
        ..Default::default()
    }
}

/// The clamp gate pins the task bounds, and the wheel factor compounds
/// monotonically: a saturating factor rides [`ZOOM_MAX`], a shrink factor
/// floors at [`ZOOM_MIN`], and the neutral factor is a no-op.
#[test]
fn wheel_zoom_clamps_at_the_task_bounds() {
    assert_eq!(clamp_zoom(0.0), ZOOM_MIN);
    assert_eq!(clamp_zoom(99.0), ZOOM_MAX);
    let mut v = GlobeView::default();
    assert_eq!(v.zoom, ZOOM_MIN, "the default view is full extent");
    v.apply_wheel(map_2d::wheel_factor(100.0));
    assert!(v.zoom > ZOOM_MIN && v.zoom < ZOOM_MAX, "zoom = {}", v.zoom);
    v.apply_wheel(1000.0);
    assert_eq!(v.zoom, ZOOM_MAX, "the wheel saturates at the cap");
    v.apply_wheel(0.001);
    assert!(v.zoom < ZOOM_MAX, "the wheel zooms back out");
    v.apply_wheel(1e-9);
    assert_eq!(v.zoom, ZOOM_MIN, "the wheel floors at full extent");
    v.apply_wheel(1.0);
    assert_eq!(v.zoom, ZOOM_MIN, "the neutral factor is a no-op");
}

/// The disc radius scales linearly with the zoom (the orthographic
/// magnification), and × 1.0 is exact — the identity geometry never shifts
/// (the frozen globe pins ride it unchanged).
#[test]
fn zoom_scales_the_disc_radius_linearly() {
    let ident = Ortho::new(body(), GlobeView::default());
    let one = Ortho::new(body(), view_at(ZOOM_MIN));
    assert_eq!(
        one.radius, ident.radius,
        "× 1.0 is exact — the identity radius never shifts"
    );
    let zoomed = Ortho::new(body(), view_at(ZOOM_MAX));
    assert!(
        (zoomed.radius - ident.radius * ZOOM_MAX).abs() < 1e-3,
        "the radius scales by the zoom: {} vs {}",
        zoomed.radius,
        ident.radius * ZOOM_MAX
    );
    assert!(
        zoomed.radius > body().height() / 2.0,
        "the magnified disc outruns the body — the clip takes over"
    );
}

/// Zoom magnifies the projection but never moves the horizon: the near/far
/// split is angular, so a point's visibility is zoom-invariant and its screen
/// distance from the disc center scales exactly by the factor.
#[test]
fn zoom_magnifies_without_moving_the_horizon() {
    let ident = Ortho::new(body(), GlobeView::default());
    let zoomed = Ortho::new(body(), view_at(2.0));
    let mut checked = 0;
    for lon in (-180..180).step_by(7) {
        for lat in (-80..80).step_by(5) {
            let (lon, lat) = (lon as f32, lat as f32);
            assert_eq!(
                ident.visible(lon, lat),
                zoomed.visible(lon, lat),
                "visibility is angular — zoom never moves the horizon"
            );
            if let (Some(a), Some(b)) = (ident.project(lon, lat), zoomed.project(lon, lat)) {
                assert!(
                    ((b - zoomed.at).length() - 2.0 * (a - ident.at).length()).abs() < 0.01,
                    "the screen distance scales exactly by the zoom at ({lon}, {lat})"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "the grid actually projects");
}

/// The elevated-arc headroom invariant survives the zoom: every drawn arc
/// pixel of every near-side arc stays within `(1 + LIFT_MAX) × radius` of the
/// disc center across the yaw sweep (the reserve scales with the radius — at
/// zoom the body clip takes over the containment role, the math invariant
/// holds).
#[test]
fn zoom_keeps_the_arc_headroom_invariant() {
    let state = GlobalNetworkState::mock();
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    let mut drawn = 0;
    for yaw in (0..360).step_by(45) {
        let o = Ortho::new(
            body(),
            GlobeView {
                yaw: yaw as f32,
                zoom: ZOOM_MAX,
                ..Default::default()
            },
        );
        let plan = arc_plan(&state, &o);
        for arc in &plan.near {
            for run in arcs::great_circle_runs(&o, home_geo, arc.to) {
                for p in &run {
                    assert!(
                        (*p - o.at).length() as f64
                            <= (1.0 + arcs::LIFT_MAX) * o.radius as f64 + 0.5,
                        "arc pixel {p} escapes the headroom (yaw {yaw}, {})",
                        arc.cc
                    );
                    drawn += 1;
                }
            }
        }
    }
    assert!(drawn > 0, "the sweep actually draws arcs");
}

/// The lens meta carries the live factor only while zoomed — the identity
/// view keeps the frozen r2 grammar (the `tests.rs` meta pin rides it).
#[test]
fn meta_carries_the_zoom_prefix_while_zoomed() {
    assert_eq!(
        globe_meta(&GlobeView::default()),
        "centered on 40.7°N 74.0°W"
    );
    assert_eq!(
        globe_meta(&view_at(ZOOM_MIN)),
        "centered on 40.7°N 74.0°W",
        "the identity view carries no factor"
    );
    assert_eq!(
        globe_meta(&view_at(ZOOM_MAX)),
        "2.5× · centered on 40.7°N 74.0°W"
    );
    assert_eq!(
        globe_meta(&view_at(1.4)),
        "1.4× · centered on 40.7°N 74.0°W"
    );
}

/// NM3: the interaction wiring through the real [`super::paint_lens`] — a
/// wheel over the body zooms the shared view, a drag still rotates (the zoom
/// survives it), and a double-click resets the whole view to the design
/// home. The multi-pass grammar mirrors the NM2 `view_tests` wiring pin.
#[test]
fn wheel_zooms_drag_rotates_and_double_click_resets() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let mut state = GlobalNetworkState::mock();
    let p = pos2(400.0, 300.0);
    let wheel = |dy: f32| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    };
    let press = |pressed: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let moved = |at: egui::Pos2| egui::Event::PointerMoved(at);
    // Pass 1 registers the body allocation; the next passes ride the wheel
    // away from the user (zoom in) with the pointer on the body.
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let mut passes = vec![vec![moved(p)]];
    for _ in 0..8 {
        passes.push(vec![moved(p), wheel(240.0)]);
    }
    run_passes(&ctx, rect, &mut state, passes);
    let zoomed = state.globe().zoom;
    assert!(
        zoomed > ZOOM_MIN && zoomed <= ZOOM_MAX,
        "the wheel over the body zooms in, got {zoomed}"
    );
    // The press-and-drag: the rotation rides, the zoom survives it.
    run_passes(
        &ctx,
        rect,
        &mut state,
        vec![
            vec![press(true)],
            vec![moved(p + egui::vec2(40.0, 0.0))],
            vec![moved(p + egui::vec2(80.0, 0.0))],
            vec![press(false)],
        ],
    );
    assert!(state.globe().yaw < 0.0, "the east drag rotates the globe");
    assert_eq!(
        state.globe().zoom,
        zoomed,
        "the drag never touches the zoom"
    );
    // The double-click: two press/release pairs reset the whole view.
    run_passes(
        &ctx,
        rect,
        &mut state,
        vec![
            vec![press(true), press(false)],
            vec![press(true), press(false)],
        ],
    );
    let v = state.globe();
    assert_eq!(v.zoom, ZOOM_MIN, "the double-click resets the zoom");
    assert_eq!(v.yaw, 0.0, "the double-click resets the rotation");
    assert_eq!(v.pitch, 0.0, "the double-click resets the tilt");
}

/// NC5: the double-click reset KEEPS the resolved home — the identity view
/// re-centers on it (a drag's rotation + zoom zero out around it), never
/// reverting to the design default. The home rides [`super::GlobeView`], so
/// the reset preserves it explicitly instead of taking `Default` wholesale.
#[test]
fn double_click_reset_keeps_the_resolved_home() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let mut state = GlobalNetworkState::mock();
    let berlin = (52.5, 13.4);
    state.set_home(Some(berlin));
    let p = pos2(400.0, 300.0);
    let press = |pressed: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    run_passes(
        &ctx,
        rect,
        &mut state,
        vec![
            vec![egui::Event::PointerMoved(p)],
            vec![press(true)],
            vec![egui::Event::PointerMoved(p + egui::vec2(40.0, 0.0))],
            vec![press(false)],
            vec![press(true), press(false)],
            vec![press(true), press(false)],
        ],
    );
    assert_eq!(
        *state.globe(),
        GlobeView {
            home: berlin,
            ..Default::default()
        },
        "the reset re-centers the identity view on the resolved home"
    );
}

/// Runs one pass group of the probe lens (the multi-pass `run_ui` grammar of
/// the QW6c globe drag test: each pass is one frame over the child ui).
fn run_passes(
    ctx: &egui::Context,
    rect: Rect,
    state: &mut GlobalNetworkState,
    passes: Vec<Vec<egui::Event>>,
) {
    for events in passes {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("globe_zoom_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::paint_lens(&mut child, rect, state);
        });
        output.textures_delta.clear();
    }
}
