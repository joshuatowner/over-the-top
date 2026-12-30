//! UN4 hub unit tests: the tab-bar auto-hide contract, the pure hub
//! layout (NC6: tab row on top — the summary band is retired), and the
//! hub-tab shared-state round trip. Pure data + layout — no host, no GPU.

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::{net_wifi::WifiDetection, GeoStatus};

use crate::widgets::global_network::{hub, GlobalNetworkState};

fn layout_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

// ── Tab bar + auto-hide ────────────────────────────────────────────────────

/// SYNTHESIS §4: `WI-FI` disappears unless a radio is confirmed —
/// `Absent` and `Unsupported` both render the 3-tab bar; only a confirmed
/// `Present` sweep opens the 4th tab.
#[test]
fn wifi_tab_auto_hides_without_a_confirmed_radio() {
    let three = vec![hub::HubTab::Global, hub::HubTab::Ports, hub::HubTab::Diag];
    assert_eq!(hub::visible_tabs(&WifiDetection::Absent), three);
    assert_eq!(hub::visible_tabs(&WifiDetection::Unsupported), three);
    assert_eq!(
        hub::visible_tabs(&WifiDetection::Present(vec!["wlan0".to_owned()])),
        vec![
            hub::HubTab::Global,
            hub::HubTab::Ports,
            hub::HubTab::Diag,
            hub::HubTab::Wifi
        ]
    );
}

/// The bar grammar is pinned: `[GLOBAL │ PORTS │ DIAG │ WI-FI]` in order.
#[test]
fn tab_labels_are_pinned() {
    assert_eq!(
        hub::HubTab::ALL
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>(),
        ["GLOBAL", "PORTS", "DIAG", "WI-FI"]
    );
}

/// The toggle rect is content-sized (the lens-toggle grammar), left-
/// aligned in the row and vertically centered; it never exceeds the row.
#[test]
fn tab_toggle_rect_is_content_sized_and_centered() {
    let ctx = layout_ctx();
    let row = Rect::from_min_size(Pos2::new(20.0, 100.0), Vec2::new(1240.0, hub::TAB_ROW_H));
    let tabs = hub::visible_tabs(&WifiDetection::Absent);
    let toggle = hub::tab_toggle_rect(&ctx, row, &tabs);
    assert_eq!(toggle.min.x, row.min.x, "the bar left-aligns");
    assert_eq!(toggle.height(), hub::TAB_H.min(row.height()));
    assert!(
        toggle.min.y >= row.min.y && toggle.max.y <= row.max.y,
        "the toggle stays inside the row: {toggle:?} in {row:?}"
    );
    assert!(toggle.width() > 0.0 && toggle.width() < row.width());
}

// ── Hub layout ─────────────────────────────────────────────────────────────

/// Tab row → body stack: monotonic, non-overlapping, inside the content
/// rect with the [`hub::HUB_GAP`] spacing. NC6: the tab row rides the
/// content top — the `LINK / PING / LIS` summary band above it is retired.
#[test]
fn hub_layout_stacks_tabs_body() {
    let content = Rect::from_min_size(Pos2::new(20.0, 70.0), Vec2::new(1240.0, 690.0));
    let l = hub::hub_layout(content);
    assert_eq!(
        l.tabs,
        Rect::from_min_size(content.min, Vec2::new(content.width(), hub::TAB_ROW_H))
    );
    assert!(
        l.tabs.max.y <= l.body.min.y,
        "the tab row sits above the body"
    );
    assert_eq!(l.body.min.y - l.tabs.max.y, hub::HUB_GAP);
    assert!(content.contains_rect(l.tabs) && content.contains_rect(l.body));
}

/// Degenerate (short) rects clamp instead of inverting — the body never
/// flips above the tab row.
#[test]
fn hub_layout_clamps_degenerate_rects() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 40.0));
    let l = hub::hub_layout(content);
    assert!(
        l.body.max.y >= l.body.min.y && l.body.min.y <= content.max.y,
        "the body clamps instead of inverting: {l:?}"
    );
}

// ── Shared-state round trip ────────────────────────────────────────────────

/// The hub tab is user-owned surface state: it defaults to GLOBAL and
/// survives [`GlobalNetworkState::refresh_sample`] like the filters and
/// lens mode (the 1 Hz sampler must not reset the selection).
#[test]
fn hub_tab_survives_the_shared_state_swap() {
    let mut state = GlobalNetworkState::mock();
    assert_eq!(state.hub_tab(), hub::HubTab::Global);
    state.set_hub_tab(hub::HubTab::Diag);
    state.refresh_sample(Vec::new(), GeoStatus::Missing, Vec::new());
    assert_eq!(state.hub_tab(), hub::HubTab::Diag);
    state.set_hub_tab(hub::HubTab::Global);
    assert_eq!(state.hub_tab(), hub::HubTab::Global);
}
