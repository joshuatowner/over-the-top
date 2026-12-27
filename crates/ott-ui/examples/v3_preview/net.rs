//! GN3 global-network target group split out of `main` for the workspace
//! line budget: the 1280×760 Global Network sheet over the E15 §6 mock
//! socket table (GEO LOADED + PARTIAL-OWNERSHIP), the discord
//! process-filter sanity shot (dim-not-hide story), and the GN6 embedded
//! dashboard lens target (the production dashboard with the lens seated).
use eframe::egui;
use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;

use super::{hub, PreviewApp};

/// GN3/GN4 target: the 2D-map sheet over the §6 mock — one deterministic
/// frame (the r2 `global_net_2d_map_1280x760.png` geometry).
pub(super) fn build_global_net(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::GlobalNet(Box::new(
        ott_ui::widgets::global_network::GlobalNetworkState::mock(),
    ))
}

/// GN5 target: the 3D globe lens active — the wireframe orthographic globe
/// over the §6 mock (the r2 `global_net_3d_globe_1280x760.png` geometry).
pub(super) fn build_global_net_3d(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_lens_mode(ott_ui::widgets::global_network::LensMode::Globe3D);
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
    let cc = ott_ui::widgets::global_network::resolve_cc_labels(&rows, &mut resolver);
    PreviewApp::GlobalNet(Box::new(
        ott_ui::widgets::global_network::GlobalNetworkState::build(
            "ott-hud", "josh", rows, geo, cc,
        ),
    ))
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

/// QW5b target: the standalone compact mini lens at the screenshot's
/// 640×260 geometry over the 66-row busy host — the fan-out stress case the
/// containment fix pins (endpoint rings + arc sweeps stay inside the frame).
pub(super) fn build_global_net_embedded(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mock = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    PreviewApp::GlobalNetMini(Box::new(hub::sixty_six_rows(&mock)))
}

/// The mini over a BG canvas at its own rect (the production dashboard
/// seats it in the bottom band; the target isolates it for the crop).
pub(super) fn paint_global_net_mini(
    ui: &mut egui::Ui,
    state: &ott_ui::widgets::global_network::GlobalNetworkState,
) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    ott_ui::widgets::global_network::embedded::paint_embedded(ui, screen, state);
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
