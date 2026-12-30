//! NM2 unit tests: the cursor-centered zoom math, the pan clamp, the reset
//! seam, the wheel-factor grammar, the pill layout and — the payoff — the
//! proximity clustering splitting as the zoom opens (the AB2 `R = 13.5 px`
//! complete-linkage contract) + the hover hit-testing riding the zoomed
//! screen geometry.

use eframe::egui::{self, pos2, vec2, Pos2, Rect};

use crate::widgets::global_network::{clusters, GlobalNetworkState};

use super::hover::{hit_test, Hit};
use super::view::{self, Map2DView, ZOOM_MAX, ZOOM_MIN};
use super::{arc_plan, Projection, LAT_BOT, LAT_TOP};

/// A fixed 720×400 body at the origin (the 2D-map test geometry).
fn body() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0))
}

/// The frozen plate-carrée formula, verbatim (the identity-view contract).
fn frozen(lon: f32, lat: f32, body: Rect) -> Pos2 {
    let x = body.min.x + (lon + 180.0) / 360.0 * body.width();
    let y = body.min.y + (LAT_TOP - lat) / (LAT_TOP - LAT_BOT) * body.height();
    Pos2::new(x, y)
}

/// NM2: the identity view projects **bit-identically** to the frozen formula
/// — `Projection::new` and `Projection::with_view(default)` alike (the
/// `map_to_screen` collapse: `size/2 − 0.5·size` is exactly `0.0`).
#[test]
fn identity_view_projects_verbatim() {
    let body = body();
    for lon in [-170.0, -122.42, -74.0, 0.0, 103.8, 179.0] {
        for lat in [-50.0, -10.8, 0.0, 40.7, 77.0] {
            let want = Some(frozen(lon, lat, body));
            assert_eq!(
                Projection::new(body).project(lon, lat),
                want,
                "new() rides the frozen formula at ({lon}, {lat})"
            );
            assert_eq!(
                Projection::with_view(body, Map2DView::default()).project(lon, lat),
                want,
                "with_view(identity) rides the frozen formula at ({lon}, {lat})"
            );
        }
    }
}

/// NM2: the cursor-centered zoom keeps the map point under the cursor pinned
/// under it — the anchor re-projects to the same screen pixel at the new
/// zoom (the unclamped seam; the clamp is pinned separately).
#[test]
fn cursor_centered_zoom_keeps_the_anchor() {
    let body = body();
    let v0 = Map2DView::default();
    let cursor = pos2(460.0, 250.0);
    let anchor = view::screen_to_map(cursor, body, &v0);
    let v1 = v0.zoomed_at(cursor, body, 2.0);
    assert_eq!(v1.zoom, 2.0);
    let back = view::map_to_screen(anchor, body, &v1);
    assert!(
        (back - cursor).length() < 1e-3,
        "the anchor {anchor:?} must stay under the cursor, got {back}"
    );
    // The anchor really is the map point under the cursor (the inverse seam).
    let m = v0.center + (cursor - body.center()) / body.size();
    assert!((m - anchor).length() < 1e-6, "screen_to_map inverse");
}

/// NM2: the zoom clamps at the task bounds — a hard scroll-in converges to
/// `8.0×`, a hard scroll-out to `1.0×`, and [`Map2DView::at`] clamps both
/// ends (never past, never below).
#[test]
fn zoom_clamps_at_the_task_bounds() {
    let body = body();
    let cursor = pos2(400.0, 220.0);
    let mut v = Map2DView::default();
    for _ in 0..50 {
        v = v.zoomed_at(cursor, body, 1.5);
    }
    assert_eq!(v.zoom, ZOOM_MAX, "the zoom-in converges to the cap");
    for _ in 0..80 {
        v = v.zoomed_at(cursor, body, 1.0 / 1.5);
    }
    assert_eq!(v.zoom, ZOOM_MIN, "the zoom-out converges to full extent");
    assert_eq!(Map2DView::at(100.0, vec2(0.5, 0.5)).zoom, ZOOM_MAX);
    assert_eq!(Map2DView::at(0.1, vec2(0.5, 0.5)).zoom, ZOOM_MIN);
}

/// NM2: the pan clamp — panning is inert at `1.0×` (the bounds collapse to
/// the center), a hard drag at `4.0×` lands exactly on the window-inside
/// bounds (`0.5/z … 1 − 0.5/z`), and the map follows the pointer (a right
/// drag moves the window center west).
#[test]
fn pan_clamps_to_the_map_bounds() {
    let body = body();
    // Inert at full extent.
    let id = Map2DView::default();
    assert_eq!(id.panned_by(vec2(500.0, 500.0), body), id);
    // Bounds at 4×: half-extent 0.125. A positive drag (map follows the
    // pointer east/south) moves the window center toward the near bound.
    let v4 = Map2DView::at(4.0, vec2(0.5, 0.5));
    let near = v4.panned_by(vec2(100_000.0, 100_000.0), body);
    assert_eq!(
        near.center,
        vec2(0.125, 0.125),
        "the hard drag pins the near bound"
    );
    let far = v4.panned_by(vec2(-100_000.0, -100_000.0), body);
    assert_eq!(
        far.center,
        vec2(0.875, 0.875),
        "the hard drag pins the far bound"
    );
    // Direction: a 144px right drag at 2× shifts the center by 144/(720·2).
    let v2 = Map2DView::at(2.0, vec2(0.5, 0.5));
    let dragged = v2.panned_by(vec2(144.0, 0.0), body);
    assert!(
        (dragged.center - vec2(0.4, 0.5)).length() < 1e-6,
        "the map follows the pointer, got {:?}",
        dragged.center
    );
}

/// NM2: the reset seam restores the identity view — and the identity view
/// re-projects the frozen formula (the reset is a full return home).
#[test]
fn reset_restores_the_identity_view() {
    let body = body();
    let v = Map2DView::at(6.0, vec2(0.2, 0.8));
    assert!(
        !v.is_identity(),
        "the pre-reset view deviates from full extent"
    );
    assert_eq!(Map2DView::reset(), Map2DView::default());
    let p_reset = Projection::with_view(body, Map2DView::reset());
    let p_frozen = Projection::new(body);
    for lon in [-150.0, -74.0, 30.0, 140.0] {
        for lat in [-40.0, 10.0, 60.0] {
            assert_eq!(p_reset.project(lon, lat), p_frozen.project(lon, lat));
        }
    }
}

/// NM2: the transform seams are exact inverses — `screen_to_map` after
/// `map_to_screen` rides the same map fraction (under a mid-zoom view).
#[test]
fn map_screen_round_trip() {
    let body = body();
    let v = Map2DView::at(3.5, vec2(0.3, 0.7));
    for m in [
        vec2(0.1, 0.2),
        vec2(0.5, 0.5),
        vec2(-0.3, 1.4), // off-extent: the inverse stays honest
    ] {
        let s = view::map_to_screen(m, body, &v);
        let back = view::screen_to_map(s, body, &v);
        assert!(
            (back - m).length() < 1e-4,
            "round trip at {m:?}, got {back:?}"
        );
    }
}

/// NM2: the wheel factor is scale-invariant and sign-correct — zero delta is
/// the identity factor, wheel away from the user (positive) zooms in, the
/// other way zooms out, and the factor grows monotonically with the delta.
#[test]
fn wheel_factor_scales_with_the_delta() {
    assert_eq!(view::wheel_factor(0.0), 1.0);
    assert!(view::wheel_factor(120.0) > 1.0, "wheel up zooms in");
    assert!(view::wheel_factor(-120.0) < 1.0, "wheel down zooms out");
    assert!(
        (1.2..1.35).contains(&view::wheel_factor(100.0)),
        "one 100px notch ≈ 1.28×, got {}",
        view::wheel_factor(100.0)
    );
    let mut prev = f32::NEG_INFINITY;
    for delta in [-500.0, -100.0, -10.0, 0.0, 10.0, 100.0, 500.0] {
        let f = view::wheel_factor(delta);
        assert!(f > prev, "the factor is monotonic in the delta");
        prev = f;
    }
}

/// AB2 + NM2 payoff: the `R = 13.5 px` complete-linkage clustering splits as
/// the zoom opens — London↔Paris (9.2px at world scale on the 720×400 test
/// body) rides one tight cluster at `1.0×` and separates at `8.0×` (~74px),
/// with no clustering-code change (the markers simply ride the zoomed screen
/// geometry). The honest floor: the tightest Bay pair (SF↔SJ, 1.7px → ~13.2px
/// at 8×) stays fused past the max zoom — the roster is the honest answer at
/// that density (the study's sub-pixel finding).
#[test]
fn clusters_split_as_the_zoom_opens() {
    let body = body();
    // The real London / Paris centers (the world-scale capitals).
    let ldn = (51.51, -0.13);
    let par = (48.86, 2.35);
    let at =
        |proj: &Projection, (lat, lon): (f32, f32)| proj.project(lon, lat).expect("in the crop");
    // 1.0×: the pair sits inside the cap — one tight cluster.
    let p1 = Projection::new(body);
    let (a1, b1) = (at(&p1, ldn), at(&p1, par));
    let d1 = (a1 - b1).length();
    assert!(
        d1 < clusters::CLUSTER_R,
        "the world-scale pair fuses: {d1:.2}px"
    );
    let dense1 = clusters::group_dense(&[(a1, 1), (b1, 1)], clusters::CLUSTER_R);
    assert!(dense1.same_cluster(0, 1), "one cluster at full extent");
    // 8.0× over the pair midpoint: the same pair separates past the radius.
    let lon_mid = (ldn.1 + par.1) / 2.0;
    let lat_mid = (ldn.0 + par.0) / 2.0;
    let center = vec2(
        (lon_mid + 180.0) / 360.0,
        (LAT_TOP - lat_mid) / (LAT_TOP - LAT_BOT),
    );
    let p8 = Projection::with_view(body, Map2DView::at(ZOOM_MAX, center));
    let (a8, b8) = (at(&p8, ldn), at(&p8, par));
    let d8 = (a8 - b8).length();
    assert!(
        d8 > clusters::CLUSTER_R,
        "the 8× pair separates past R: {d8:.2}px"
    );
    let dense8 = clusters::group_dense(&[(a8, 1), (b8, 1)], clusters::CLUSTER_R);
    assert!(!dense8.same_cluster(0, 1), "the zoom splits the cluster");
    // The honest floor: the Bay pair stays fused even at the max zoom.
    let sf = (37.77, -122.42);
    let sj = (37.34, -121.89);
    let (a_bay, b_bay) = (at(&p8, sf), at(&p8, sj));
    let dense_bay = clusters::group_dense(&[(a_bay, 1), (b_bay, 1)], clusters::CLUSTER_R);
    assert!(
        dense_bay.same_cluster(0, 1),
        "the sub-pixel Bay pair honestly stays fused at 8×"
    );
}

/// NM2: the hover hit-testing rides the zoomed screen geometry — a pointer
/// parked on a dedup marker's zoomed landing locks exactly that plan entry
/// (the identity-era position of the same marker would miss). The window
/// centers on an interior mock destination, so the clamp can never push the
/// focus out of the window.
#[test]
fn hit_test_follows_the_zoomed_plan() {
    let state = GlobalNetworkState::mock();
    let body = body();
    let ident = Projection::new(body);
    let plan0 = arc_plan(&state, ident);
    let focus = plan0
        .iter()
        .position(|a| {
            let m = ident.to_map(a.at);
            m.x > 0.15 && m.x < 0.85 && m.y > 0.15 && m.y < 0.85
        })
        .expect("the mock keeps a destination in the map interior");
    let view = Map2DView::at(2.4, ident.to_map(plan0[focus].at));
    let proj = Projection::with_view(body, view);
    let plan = arc_plan(&state, proj);
    let home = proj
        .project(super::HOME_LON, super::HOME_LAT)
        .expect("home in the crop");
    let at = plan[focus].at;
    assert!(body.contains(at), "the focused landing rides the window");
    assert_eq!(
        hit_test(at, &plan, home, &proj),
        Some(Hit::Dot(focus)),
        "the zoomed landing locks its plan entry"
    );
}

/// NM2: the pill grammar — the label carries the live zoom + the reset
/// affordance (`2.4× · RESET`), the rect hides at the identity view and
/// pins to the body's top-right corner (the shared `CELL_H` height).
#[test]
fn pill_label_and_rect() {
    assert_eq!(view::zoom_pill_label(2.4), "2.4× · RESET");
    assert_eq!(view::zoom_pill_label(8.0), "8.0× · RESET");
    let body = body();
    let ctx = egui_ctx();
    assert!(
        view::zoom_pill_rect(&ctx, body, &Map2DView::default()).is_none(),
        "the pill hides at full extent"
    );
    let rect = view::zoom_pill_rect(&ctx, body, &Map2DView::at(2.4, vec2(0.5, 0.5)))
        .expect("the pill rides a zoomed view");
    assert!(body.contains_rect(rect), "the pill stays inside the body");
    assert_eq!(rect.max.x, body.max.x - 8.0, "the pill pins top-right");
    assert_eq!(rect.min.y, body.min.y + 8.0);
    assert_eq!(rect.height(), super::view::PILL_H);
}

/// A theme-font context for the measure-only pill seam (the `font_ctx`
/// pattern: the width measurement must ride the real exo galley).
fn egui_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx.run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    ctx
}

/// Runs one pass group of the probe lens (the multi-pass `run_ui` grammar
/// of the QW6c globe drag test: each pass is one frame over the child ui).
fn run_probe_passes(
    ctx: &egui::Context,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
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
                egui::Id::unique("map2d_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::paint_lens(&mut child, rect, state, geo);
        });
        output.textures_delta.clear();
    }
}

/// NM2: the interaction wiring through the real [`super::paint_lens`] —
/// a wheel over the body zooms the shared view, a press-and-drag pans it,
/// and a double-click resets to full extent. The multi-pass grammar mirrors
/// the QW6c globe drag test (pass 1 registers the widget against the
/// one-frame hit-test lag; later passes interact with it).
#[test]
fn wheel_zooms_drag_pans_and_double_click_resets() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let mut state = GlobalNetworkState::mock();
    let geo = crate::widgets::geo_install::GeoDbView::default();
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
    // Pass 1 registers the body allocation; passes 2–7 ride the wheel away
    // from the user (zoom in) while the pointer stays on the body.
    let mut passes = vec![vec![moved(p)]];
    for _ in 0..6 {
        passes.push(vec![moved(p), wheel(240.0)]);
    }
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    run_probe_passes(&ctx, rect, &mut state, &geo, passes);
    let zoomed = *state.map2d();
    assert!(
        zoomed.zoom > 1.0 && zoomed.zoom <= ZOOM_MAX,
        "the wheel over the body zooms in, got {}",
        zoomed.zoom
    );
    // The press-and-drag: the pointer rides east, the map follows it (the
    // window center moves west of the zoom's 0.5).
    run_probe_passes(
        &ctx,
        rect,
        &mut state,
        &geo,
        vec![
            vec![press(true)],
            vec![moved(p + egui::vec2(40.0, 0.0))],
            vec![moved(p + egui::vec2(80.0, 0.0))],
            vec![press(false)],
        ],
    );
    let panned = *state.map2d();
    assert!(
        panned.center.x < zoomed.center.x,
        "the east drag moves the window center west, got {:?} → {:?}",
        zoomed.center,
        panned.center
    );
    // The double-click: two press/release pairs reset to full extent.
    run_probe_passes(
        &ctx,
        rect,
        &mut state,
        &geo,
        vec![
            vec![press(true), press(false)],
            vec![press(true), press(false)],
        ],
    );
    assert!(
        state.map2d().is_identity(),
        "the double-click resets to full extent, got {:?}",
        state.map2d()
    );
}
