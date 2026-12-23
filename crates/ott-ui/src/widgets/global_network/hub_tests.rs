//! UN4 hub unit tests: the tab-bar auto-hide contract, the pure hub
//! layout, the summary band's cell grammar with its hidden-source
//! honesty, and the hub-tab shared-state round trip. Pure data + layout —
//! no host, no GPU.

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::{net_wifi::WifiDetection, GeoStatus, OwnerCoverage};

use crate::widgets::{
    global_network::{hub, GlobalNetworkState},
    net_status::BadgeOutcome,
};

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

/// Band → tab row → body stack: monotonic, non-overlapping, inside the
/// content rect with the [`hub::HUB_GAP`] spacing.
#[test]
fn hub_layout_stacks_band_tabs_body() {
    let content = Rect::from_min_size(Pos2::new(20.0, 70.0), Vec2::new(1240.0, 690.0));
    let l = hub::hub_layout(content);
    assert_eq!(
        l.band,
        Rect::from_min_size(content.min, Vec2::new(content.width(), hub::BAND_H))
    );
    assert!(
        l.band.max.y <= l.tabs.min.y,
        "the band sits above the tab row"
    );
    assert!(
        l.tabs.max.y <= l.body.min.y,
        "the tab row sits above the body"
    );
    assert_eq!(l.tabs.min.y - l.band.max.y, hub::HUB_GAP);
    assert_eq!(l.body.min.y - l.tabs.max.y, hub::HUB_GAP);
    assert!(content.contains_rect(l.band) && content.contains_rect(l.body));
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

// ── Summary band honesty ───────────────────────────────────────────────────

/// Hidden sources → hidden cells: an unsampled frame (no interface, no
/// ping result, no rows) paints **no** cells — never `0.0.0.0`, never
/// `0 ms`, never a zeroed placeholder (SYNTHESIS §3.3).
#[test]
fn band_cells_hide_every_missing_source() {
    assert!(hub::BandData::default().cells().is_empty());
    // Only a radio-less interface known: just the LINK cell.
    let d = hub::BandData {
        interface: "eth0".to_owned(),
        ..Default::default()
    };
    let cells = d.cells();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].label, "LINK");
}

/// The LINK cell carries the iface + oper state + the chevroned rate run
/// (the legend grammar); the oper suffix drops when the driver reports none.
#[test]
fn link_cell_grammar() {
    let d = hub::BandData {
        interface: "wlan0".to_owned(),
        oper_state: Some("UP".to_owned()),
        up_bps: 1_200_000.0,
        down_bps: 340_000.0,
        ..Default::default()
    };
    let cells = d.cells();
    assert_eq!(cells[0].label, "LINK");
    assert!(cells[0].live);
    assert_eq!(
        cells[0].value,
        "wlan0 · UP · TX 1.2 MB/s · RX 340 kB/s".to_owned()
    );
    let d = hub::BandData {
        interface: "eth0".to_owned(),
        oper_state: None,
        ..Default::default()
    };
    let cells = d.cells();
    assert_eq!(cells[0].value, "eth0 · TX 0 B/s · RX 0 B/s".to_owned());
}

/// The PING cell maps the UN1 grammar: `Ok` is a real ms reading, `Err`
/// the measured-failure vocabulary (dim), `Unavailable` the dim
/// `ICMP UNAVAILABLE` capability state — never a fabricated latency —
/// and `Pending` (no result yet) hides the cell.
#[test]
fn ping_cell_maps_the_un1_grammar() {
    let ok = hub::BandData {
        ping_value: "42".to_owned(),
        ping_outcome: BadgeOutcome::Ok,
        ..Default::default()
    };
    let cells = ok.cells();
    let ping = cells.iter().find(|c| c.label == "PING").expect("PING cell");
    assert_eq!(ping.value, "42 ms");
    assert!(ping.live);

    let unavail = hub::BandData {
        ping_value: "—".to_owned(),
        ping_outcome: BadgeOutcome::Unavailable,
        ..Default::default()
    };
    let cells = unavail.cells();
    let ping = cells.iter().find(|c| c.label == "PING").expect("PING cell");
    assert_eq!(ping.value, "ICMP UNAVAILABLE");
    assert!(!ping.live, "the capability state is dim, never a number");

    let err = hub::BandData {
        ping_value: "ERR".to_owned(),
        ping_outcome: BadgeOutcome::Err,
        ..Default::default()
    };
    let cells = err.cells();
    let ping = cells.iter().find(|c| c.label == "PING").expect("PING cell");
    assert_eq!(ping.value, "ERR");
    assert!(!ping.live);

    // Pending (no probe result yet) → hidden.
    let pending = hub::BandData {
        ping_outcome: BadgeOutcome::Pending,
        ..Default::default()
    };
    assert!(pending.cells().iter().all(|c| c.label != "PING"));
}

/// The LIS cell carries the listener count + the ownership qualifier:
/// `OWNERSHIP n/m` (Full, live) vs `PARTIAL-OWNERSHIP n/m` /
/// `NO-OWNERSHIP n/m` (dim caveat states).
#[test]
fn lis_cell_carries_the_ownership_qualifier() {
    let full = hub::BandData {
        listeners: 3,
        ownership: OwnerCoverage::Full,
        resolved: 18,
        total: 18,
        ..Default::default()
    };
    let cells = full.cells();
    let cell = cells.iter().find(|c| c.label == "LIS").expect("LIS cell");
    assert_eq!(cell.value, "3 · OWNERSHIP 18/18");
    assert!(cell.live);

    let partial = hub::BandData {
        listeners: 3,
        ownership: OwnerCoverage::Partial,
        resolved: 15,
        total: 18,
        ..Default::default()
    };
    let cells = partial.cells();
    let cell = cells.iter().find(|c| c.label == "LIS").expect("LIS cell");
    assert_eq!(cell.value, "3 · PARTIAL-OWNERSHIP 15/18");
    assert!(!cell.live, "the caveat state is dim, never red");

    let none = hub::BandData {
        listeners: 3,
        ownership: OwnerCoverage::None,
        resolved: 0,
        total: 18,
        ..Default::default()
    };
    let cells = none.cells();
    let cell = cells.iter().find(|c| c.label == "LIS").expect("LIS cell");
    assert_eq!(cell.value, "3 · NO-OWNERSHIP 0/18");
}

/// Zero rows hide the LIS cell (no sample yet — never a `0/0` ratio).
#[test]
fn lis_cell_hides_without_rows() {
    let d = hub::BandData {
        listeners: 0,
        ownership: OwnerCoverage::Full,
        resolved: 0,
        total: 0,
        ..Default::default()
    };
    assert!(d.cells().iter().all(|c| c.label != "LIS"));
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
