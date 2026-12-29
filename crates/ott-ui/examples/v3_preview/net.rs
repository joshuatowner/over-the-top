//! GN3 global-network target group split out of `main` for the workspace
//! line budget: the 1280×760 Global Network sheet over the QW5e showcase
//! table (the §6 seed + the CA/AU/high-latitude/Asia rows), the discord
//! process-filter sanity shot (dim-not-hide story), and the GN6 embedded
//! dashboard lens target (the production dashboard with the lens seated).
use eframe::egui;
use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;

use super::{dense, showcase, PreviewApp};

/// GN3/GN4 target: the 2D-map sheet over the QW5e showcase table (the
/// §6 seed + the CA/AU/high-latitude-EU/Asia rows — every marker-lens
/// centroid) — one deterministic frame (the `global_net_2d_map_1280x760.png`
/// geometry).
pub(super) fn build_global_net(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::GlobalNet(Box::new(showcase::showcase_state()))
}

/// GN5 target: the 3D globe lens active — the wireframe orthographic globe
/// over the §6 mock (the r2 `global_net_3d_globe_1280x760.png` geometry).
pub(super) fn build_global_net_3d(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    PreviewApp::GlobalNet(Box::new(state))
}

/// QW6b target: the globe rotated 180° — home sits exactly on the far side,
/// so every near arc crosses the limb once: the hidden stretch stays hidden
/// behind the horizon and the visible run emerges at the rim (the occlusion
/// shot for the "lines into space" fix — the default view never hides an
/// arc, so the limb grammar is invisible there).
pub(super) fn build_global_net_3d_rotated(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    state.globe_mut().yaw = 180.0;
    PreviewApp::GlobalNet(Box::new(state))
}

/// T2 target: the globe tilted to the north pole — the view centers at 89°N,
/// where the old 2° lat/lon grid's meridian convergence was worst (the
/// equal-area Fibonacci surface's polar verification shot).
pub(super) fn build_global_net_3d_polar(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    // The pitch clamp's upper bound centers the view exactly on the pole.
    state.globe_mut().pitch = 89.0 - ott_ui::widgets::global_network::map_2d::HOME_LAT;
    PreviewApp::GlobalNet(Box::new(state))
}

/// NM3 target: the globe at the task's max zoom (2.5×) over the City-DB
/// showcase — home-centered, the US metros (home · Ashburn · Toronto ·
/// Dallas · Seattle · Mountain View) fill the magnified disc (the zoomed
/// verification shot for `v3_map_zoom/`).
pub(super) fn build_global_net_3d_zoomed(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = showcase::city_showcase_state();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    state.globe_mut().zoom = ott_ui::widgets::global_network::globe_3d::ZOOM_MAX;
    PreviewApp::GlobalNet(Box::new(state))
}

/// GN3 sanity target: the `discord` process filter active — the four
/// discord rows stay crisp while every other row dims (r2 filter render).
pub(super) fn build_global_net_discord(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_process(Some("discord"));
    PreviewApp::GlobalNet(Box::new(state))
}

/// PA10 target: the GEO-OFFLINE empty state with the one-click
/// `[DOWNLOAD GEOIP DB]` button — the §6 mock socket rows stay live while
/// every remote CC degrades to `—` (the offline resolver's honest labels,
/// LOCAL rows short-circuit). The default idle install view arms the
/// button.
pub(super) fn build_global_net_offline(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    use ott_core::{GeoResolver, MockSocketProvider, SocketProvider as _};
    ott_ui::theme::install(cc);
    let rows = MockSocketProvider::standard().sample_sockets();
    let mut resolver = GeoResolver::offline();
    let geo = resolver.status().clone();
    let labels = ott_ui::widgets::global_network::resolve_geo_labels(&rows, &mut resolver);
    PreviewApp::GlobalNet(Box::new(
        ott_ui::widgets::global_network::GlobalNetworkState::build(
            "ott-hud", "josh", rows, geo, labels,
        ),
    ))
}

/// T6b target: the 2D map over the City-DB showcase table — every endpoint
/// marker lands on its exact city coordinate (the centroid fallback only
/// survives for a Country-DB load), the ledger CC cell widens to the
/// `city, cc` places and the lens meta reads `city coordinates`.
pub(super) fn build_global_net_city(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::GlobalNet(Box::new(showcase::city_showcase_state()))
}

/// T6b target: the 3D globe over the City-DB showcase table — the
/// great-circle arcs land on the exact city coordinates (the near/far split
/// follows the cities' true positions).
pub(super) fn build_global_net_city_3d(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = showcase::city_showcase_state();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    PreviewApp::GlobalNet(Box::new(state))
}

/// The sheet through the real `detail_shell` chrome (full viewport = the
/// r2 sheet's full-bleed 1280×760 geometry). PA10: the geo install view
/// defaults to idle/not-installed (the offline empty-state target builds
/// its own GEO-OFFLINE state; the loaded targets never reach the button).
pub(super) fn paint_global_net(
    ui: &mut egui::Ui,
    state: &mut ott_ui::widgets::global_network::GlobalNetworkState,
) {
    paint_global_net_with(
        ui,
        state,
        &ott_ui::widgets::geo_install::GeoDbView::default(),
    );
}

/// PA10: the sheet over an explicit geo install view (the offline
/// download-button target drives the empty state through this seam).
pub(super) fn paint_global_net_with(
    ui: &mut egui::Ui,
    state: &mut ott_ui::widgets::global_network::GlobalNetworkState,
    geo: &ott_ui::widgets::geo_install::GeoDbView,
) {
    let spec = ott_ui::widgets::detail_shell::ShellSpec {
        mode: ott_core::DetailWindowMode::InlineFull,
        title: ott_ui::widgets::global_network::TITLE,
        meta: "",
        panel_size: egui::Vec2::new(1280.0, 760.0),
        id: "global_net",
    };
    let _ = ott_ui::widgets::detail_shell::show_detail_shell(
        ui,
        ui.max_rect(),
        &spec,
        &mut |ui, rect| {
            ott_ui::widgets::global_network::render(ui, rect, state, geo);
        },
    );
}

/// GN3 target: deterministic mock data — one frame, ready.
pub(super) fn run_global_net(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// QW5d target: the 2D map with the pointer locked on the first JP endpoint
/// dot — the highlight + crisp-tooltip shot (the hover grammar's visual
/// verification). The probe rides the same geometry seam the painters use:
/// shell content → body split → lens body → arc plan.
pub(super) fn run_global_net_hover(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
    let state = showcase::showcase_state();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineFull,
        screen,
        egui::Vec2::ZERO,
        false,
    );
    // The `render_body` split over the shell content (the public chrome
    // constants — the same math the production painter runs).
    use ott_ui::widgets::global_network::chrome;
    let body_top = geo.content.min.y + chrome::TOOLBAR_H + chrome::FILT_H + 6.0;
    let honest_top = geo.content.max.y - chrome::HONEST_H;
    let body = egui::Rect::from_min_max(
        egui::pos2(geo.content.min.x, body_top),
        egui::pos2(geo.content.max.x, (honest_top - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = egui::Rect::from_min_size(body.min, egui::vec2(split, body.height()));
    use ott_ui::widgets::global_network::map_2d;
    let proj = map_2d::Projection::new(map_2d::lens_body(left));
    let plan = map_2d::arc_plan(&state, proj);
    let jp = plan
        .iter()
        .find(|a| a.cc == "JP")
        .expect("the mock plots JP");
    harness.hover_at(jp.at);
    harness.step();
    harness.step();
}

/// T6b target: the City-DB 2D map with the pointer locked on the node
/// row's endpoint — the tooltip's bright line rides the city-qualified
/// `Mountain View, US` place (the T6b tooltip grammar's visual check).
pub(super) fn run_global_net_city_hover(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
    let state = showcase::city_showcase_state();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineFull,
        screen,
        egui::Vec2::ZERO,
        false,
    );
    use ott_ui::widgets::global_network::chrome;
    let body_top = geo.content.min.y + chrome::TOOLBAR_H + chrome::FILT_H + 6.0;
    let honest_top = geo.content.max.y - chrome::HONEST_H;
    let body = egui::Rect::from_min_max(
        egui::pos2(geo.content.min.x, body_top),
        egui::pos2(geo.content.max.x, (honest_top - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = egui::Rect::from_min_size(body.min, egui::vec2(split, body.height()));
    use ott_ui::widgets::global_network::map_2d;
    let proj = map_2d::Projection::new(map_2d::lens_body(left));
    let plan = map_2d::arc_plan(&state, proj);
    let mv = plan
        .iter()
        .find(|a| a.city.as_deref() == Some("Mountain View"))
        .expect("the city fixture plots Mountain View");
    harness.hover_at(mv.at);
    harness.step();
    harness.step();
}

/// W2 target: the 2D map over the dense-city fixture — the Bay Area ×5 and
/// Western Europe ×4 tight clusters render Option 4: the busiest city keeps
/// its ring + cc label, the neighbours drop to micro-pinpoints (the before
/// shot's overlapping-ring smudge, resolved with no zoom dependency).
pub(super) fn build_global_net_dense(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::GlobalNet(Box::new(dense::state()))
}

/// W2 target: the 3D globe over the dense-city fixture — the same Option 4
/// grammar on the near-side markers (the tight clusters compress exactly as
/// the study measured at world scale).
pub(super) fn build_global_net_dense_3d(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = dense::state();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
    PreviewApp::GlobalNet(Box::new(state))
}

/// The W2 hover probe (2D map): the lens-body geometry seam the painters
/// ride (shell content → body split → lens body → arc plan) → the marker at
/// `city`. Hovering any cluster member must light the whole group + fan the
/// roster (the Option 4 hover grammar).
fn run_dense_map_hover(harness: &mut Harness<'_, PreviewApp>, city: &str) {
    harness.step();
    let state = dense::state();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineFull,
        screen,
        egui::Vec2::ZERO,
        false,
    );
    use ott_ui::widgets::global_network::chrome;
    let body_top = geo.content.min.y + chrome::TOOLBAR_H + chrome::FILT_H + 6.0;
    let honest_top = geo.content.max.y - chrome::HONEST_H;
    let body = egui::Rect::from_min_max(
        egui::pos2(geo.content.min.x, body_top),
        egui::pos2(geo.content.max.x, (honest_top - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = egui::Rect::from_min_size(body.min, egui::vec2(split, body.height()));
    use ott_ui::widgets::global_network::map_2d;
    let proj = map_2d::Projection::new(map_2d::lens_body(left));
    let plan = map_2d::arc_plan(&state, proj);
    let at = plan
        .iter()
        .find(|a| a.city.as_deref() == Some(city))
        .unwrap_or_else(|| panic!("the dense fixture plots {city}"))
        .at;
    harness.hover_at(at);
    harness.step();
    harness.step();
}

/// W2 target: the 2D map with the pointer on San Jose — a micro-pinpoint
/// inside the Bay Area cluster: the hover lights the whole cluster and fans
/// the `CLUSTER · 5 CITIES` roster (count-desc).
pub(super) fn run_dense_map_bay_hover(harness: &mut Harness<'_, PreviewApp>) {
    run_dense_map_hover(harness, "San Jose");
}

/// W2 target: the 2D map with the pointer on Cologne — a micro-pinpoint in
/// the chained Western Europe cluster: the roster lists all four cities.
pub(super) fn run_dense_map_eu_hover(harness: &mut Harness<'_, PreviewApp>) {
    run_dense_map_hover(harness, "Cologne");
}

/// W2 target: the globe with the pointer on Cologne — the near-side
/// micro-pinpoint fans the same roster grammar on the 3D lens.
pub(super) fn run_dense_3d_hover(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
    let state = dense::state();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineFull,
        screen,
        egui::Vec2::ZERO,
        false,
    );
    use ott_ui::widgets::global_network::chrome;
    let body_top = geo.content.min.y + chrome::TOOLBAR_H + chrome::FILT_H + 6.0;
    let honest_top = geo.content.max.y - chrome::HONEST_H;
    let body = egui::Rect::from_min_max(
        egui::pos2(geo.content.min.x, body_top),
        egui::pos2(geo.content.max.x, (honest_top - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = egui::Rect::from_min_size(body.min, egui::vec2(split, body.height()));
    use ott_ui::widgets::global_network::{globe_3d, map_2d};
    let ortho = globe_3d::Ortho::new(map_2d::lens_body(left), *state.globe());
    let plan = globe_3d::arc_plan(&state, &ortho);
    let at = plan
        .near
        .iter()
        .find(|a| a.city.as_deref() == Some("Cologne"))
        .expect("the dense fixture plots Cologne on the near side")
        .at;
    harness.hover_at(at);
    harness.step();
    harness.step();
}

/// QW6c target: the globe with the pointer locked on the first near-side
/// endpoint marker — the highlight + crisp-tooltip shot (the hover grammar's
/// visual verification). The probe rides the same geometry seam the painters
/// use: shell content → body split → lens body → ortho → arc plan.
pub(super) fn run_global_net_3d_hover(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
    let state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineFull,
        screen,
        egui::Vec2::ZERO,
        false,
    );
    // The `render_body` split over the shell content (the public chrome
    // constants — the same math the production painter runs).
    use ott_ui::widgets::global_network::chrome;
    let body_top = geo.content.min.y + chrome::TOOLBAR_H + chrome::FILT_H + 6.0;
    let honest_top = geo.content.max.y - chrome::HONEST_H;
    let body = egui::Rect::from_min_max(
        egui::pos2(geo.content.min.x, body_top),
        egui::pos2(geo.content.max.x, (honest_top - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = egui::Rect::from_min_size(body.min, egui::vec2(split, body.height()));
    use ott_ui::widgets::global_network::{globe_3d, map_2d};
    let ortho = globe_3d::Ortho::new(map_2d::lens_body(left), *state.globe());
    let plan = globe_3d::arc_plan(&state, &ortho);
    let first = plan.near.first().expect("the mock plots near arcs");
    harness.hover_at(first.at);
    harness.step();
    harness.step();
}

/// QW5e target: the standalone compact mini lens at the screenshot's
/// 640×260 geometry over the showcase table — the glance grammar at
/// compact scale (every dedup destination plots at its exact point inside
/// the frame).
pub(super) fn build_global_net_embedded(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::GlobalNetMini(Box::new(showcase::showcase_state()))
}

/// The mini over a BG canvas at its own rect (the production dashboard
/// seats it in the bottom band; the target isolates it for the crop).
/// T4: the tag rule straddles the rect top (the framing grammar snap), so
/// the isolated mini keeps a small top margin off the canvas edge — the
/// production lane always sits under the lattice gutter.
pub(super) fn paint_global_net_mini(
    ui: &mut egui::Ui,
    state: &ott_ui::widgets::global_network::GlobalNetworkState,
) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    let rect = egui::Rect::from_min_max(egui::pos2(screen.min.x, screen.min.y + 20.0), screen.max);
    ott_ui::widgets::global_network::embedded::paint_embedded(ui, rect, state);
}

/// GN6 target: the production dashboard with the embedded Global Network
/// lens seated in the bottom band — the direct mock provider's
/// `sample_socket_table` feeds the E15 §6 table on the first cadence tick
/// (the first `due()` always fires), so the warm-up frames land the shared
/// state (rows + geo labels + churn) before the export.
pub(super) fn run_dashboard_global_net(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}
