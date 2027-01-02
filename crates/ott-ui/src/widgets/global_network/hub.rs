//! UN4: the tabbed hub shell — the `[GLOBAL │ PORTS │ DIAG │ WI-FI]`
//! tab bar over the GN6 pop-out `detail_shell` (SYNTHESIS §1, §3.2).
//!
//! Contract:
//!
//! - **One shell, four questions:** GLOBAL = who is talking now (+ geo);
//!   PORTS = what is bound and who owns it; DIAG = can the machine reach
//!   out; WI-FI = the radio's own state. The hub *extends* the shipped
//!   pop-out — no new dashboard slot, no second data path, no new layout
//!   gate; every tab renders over the one shared [`GlobalNetworkState`].
//! - **NC6 declutter:** the `LINK / PING / LIS` summary band (SYNTHESIS
//!   §3.3) is retired — the hub opens straight onto the tab bar. The
//!   readings it carried stay on their own lanes (the dashboard's net
//!   widget, the DIAG tab); nothing is lost, the top strip is simply gone
//!   (W2 retired the PORTS census chip with the OPT 1 declutter).
//! - **Wi-Fi auto-hide (SYNTHESIS §4):** the `WI-FI` tab disappears
//!   unless [`ott_core::net_wifi`] confirms an 802.11 interface — never
//!   a dimmed-empty tab, never a stub. `Absent` and `Unsupported` both
//!   render the 3-tab bar.
//! - **GLOBAL identity (UN4):** the GLOBAL tab renders the shipped GN
//!   body pipeline unchanged (`render_body`) over the same shared state —
//!   2D map / 3D globe / GeoIP download / process-filtered ledger.
//! - **Monochrome discipline:** no `#c40606` anywhere in this lane;
//!   degrade states are dim ink (SYNTHESIS §5 never-list).

use eframe::egui::{self, Pos2, Rect, Vec2};
use ott_core::net_wifi::WifiDetection;

use crate::{
    theme,
    widgets::{
        detail_shell::segmented_toggle,
        global_network::{chrome, diag, ports, render_body, wifi, GlobalNetworkState},
        processes,
    },
};

/// The hub tabs (SYNTHESIS §1): one question per tab, collapse grammar
/// stays per-tab (SYNTHESIS §1 bullet 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HubTab {
    /// Who is talking now (+ geo) — the shipped GN surface.
    #[default]
    Global,
    /// What is bound, and who owns it (the UN2 lens; the UN5 tab body).
    Ports,
    /// Can the machine reach out, and how far (the UN3 lane; the UN5 tab
    /// body).
    Diag,
    /// The radio's own state — auto-hidden without a confirmed 802.11
    /// interface (SYNTHESIS §4).
    Wifi,
}

impl HubTab {
    /// The full tab order (the bar grammar `[GLOBAL │ PORTS │ DIAG │ WI-FI]`).
    pub const ALL: [HubTab; 4] = [HubTab::Global, HubTab::Ports, HubTab::Diag, HubTab::Wifi];

    /// The tab's bar label (upper-case micro-caps).
    pub fn label(self) -> &'static str {
        match self {
            HubTab::Global => "GLOBAL",
            HubTab::Ports => "PORTS",
            HubTab::Diag => "DIAG",
            HubTab::Wifi => "WI-FI",
        }
    }
}

/// The visible tab bar for one radio sweep (SYNTHESIS §4 rules 2/6):
/// `WI-FI` disappears unless an 802.11 interface is confirmed —
/// [`WifiDetection::Absent`] and [`WifiDetection::Unsupported`] both
/// render the 3-tab bar (the host-truth shape today).
pub fn visible_tabs(radio: &WifiDetection) -> Vec<HubTab> {
    HubTab::ALL
        .into_iter()
        .filter(|t| *t != HubTab::Wifi || radio.has_radio())
        .collect()
}

// ── Hub layout ──────────────────────────────────────────────────────────────

/// The tab-bar row height (the toggle rides inside it, vertically centered).
pub const TAB_ROW_H: f32 = 36.0;
/// The segmented-toggle height inside the tab row.
pub const TAB_H: f32 = 24.0;
/// Vertical gap between the tab row / body.
pub const HUB_GAP: f32 = 8.0;
/// Cell side padding (the P0.1 cell grammar).
const CELL_PAD_X: f32 = 9.0;

/// The hub's resolved layout for one frame (measure-then-paint): the tab
/// row and the active tab's body, stacked with [`HUB_GAP`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HubLayout {
    /// The tab-bar row (top of the content rect — NC6 retired the summary
    /// band that used to sit above it).
    pub tabs: Rect,
    /// The active tab's body rect (below the tab row).
    pub body: Rect,
}

/// Pure hub layout for `content` (unit-testable): tab row → body, each
/// below the last with [`HUB_GAP`]; degenerate rects clamp instead of
/// inverting.
pub fn hub_layout(content: Rect) -> HubLayout {
    let tabs = Rect::from_min_size(content.min, Vec2::new(content.width(), TAB_ROW_H));
    let body_top = (tabs.max.y + HUB_GAP).min(content.max.y);
    let body = Rect::from_min_max(Pos2::new(content.min.x, body_top), content.max);
    HubLayout { tabs, body }
}

// ── Tab bar ────────────────────────────────────────────────────────────────

/// Pure tab-toggle layout: content-sized (the widest label + padding, the
/// lens-toggle grammar), left-aligned in the row, vertically centered.
pub fn tab_toggle_rect(ctx: &egui::Context, row: Rect, tabs: &[HubTab]) -> Rect {
    let font = theme::exo(theme::TAG_SIZE);
    let cell_w = tabs
        .iter()
        .map(|t| processes::measure(ctx, font.clone(), t.label()))
        .fold(0.0, f32::max)
        + 2.0 * CELL_PAD_X;
    let h = TAB_H.min(row.height().max(0.0));
    Rect::from_min_size(
        Pos2::new(row.min.x, row.min.y + (row.height() - h) / 2.0),
        Vec2::new(cell_w * tabs.len().max(1) as f32, h),
    )
}

/// Paints the tab bar and returns the clicked tab (if any). The active tab
/// paints inverted (the P0.1 toggle grammar); `WI-FI` is absent from `tabs`
/// whenever [`visible_tabs`] dropped it. Degenerate rows paint nothing.
pub fn paint_tab_bar(
    ui: &mut egui::Ui,
    row: Rect,
    tabs: &[HubTab],
    active: HubTab,
) -> Option<HubTab> {
    if tabs.is_empty() || row.width() <= 0.0 || row.height() <= 0.0 {
        return None;
    }
    let toggle = tab_toggle_rect(ui.ctx(), row, tabs);
    let labels: Vec<&str> = tabs.iter().map(|t| t.label()).collect();
    let active_idx = tabs.iter().position(|t| *t == active).unwrap_or(0);
    let resp = segmented_toggle(ui, toggle, &labels, active_idx);
    resp.clicked.and_then(|i| tabs.get(i).copied())
}

// ── The hub shell ──────────────────────────────────────────────────────────

/// Per-frame inputs for [`render_hub`], bundled as a struct to stay under
/// the workspace `too_many_arguments` lint (the `detail_shell::ShellSpec`
/// pattern).
pub struct HubSpec<'a> {
    /// The geo install view driving the GLOBAL tab's GEO-OFFLINE empty
    /// state + `[DOWNLOAD GEOIP DB]` button.
    pub geo: &'a crate::widgets::geo_install::GeoDbView,
    /// The 802.11 radio sweep — the `WI-FI` tab's auto-hide gate
    /// (SYNTHESIS §4).
    pub radio: &'a WifiDetection,
    /// UN5: the PORTS lens view over the shipped socket rows (the app
    /// layer builds it per frame through
    /// [`ott_core::net_ports::build_live_ports_view`](ott_core::net_ports::build_live_ports_view)
    /// — zero new collectors).
    pub ports: &'a ott_core::net_ports::PortsView,
    /// UN5: the DIAG tab's accumulated readings (the app layer drains the
    /// probe run into it; the `RUN` chip sets `run_requested`, which the
    /// app layer clears after spawning the bounded sweep).
    pub diag: &'a mut diag::DiagData,
    /// WF2: the Wi-Fi tab's sweep inputs — the latest [`WifiTabData`] the
    /// app layer feeds from its [`ott_core::net_wifi`] provider at ~1 Hz
    /// while the shell is open (the deterministic `b1` persona in previews).
    pub wifi: &'a wifi::WifiTabData,
}

/// Renders the tabbed hub into the shell content `rect`: the header-band
/// extras (the shipped chrome) → the tab bar → the active tab's body
/// (NC6: the `LINK / PING / LIS` summary band above the tab bar is
/// retired). The GLOBAL tab runs the shipped GN body pipeline
/// unchanged over the same shared state; PORTS and DIAG run their UN5 tab
/// bodies and WI-FI the approved `b1` body over the same [`HubSpec`]
/// readings. Returns the geo-install action when the GLOBAL tab's
/// `[DOWNLOAD GEOIP DB]` button was clicked.
pub fn render_hub(
    ui: &mut egui::Ui,
    content: Rect,
    state: &mut GlobalNetworkState,
    spec: &mut HubSpec<'_>,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_header_band(ui, content, state);
    let layout = hub_layout(content);
    let tabs = visible_tabs(spec.radio);
    // The active tab follows the bar: a tab that disappeared (the radio
    // dropped) falls back to GLOBAL — never a stale hidden selection.
    if !tabs.contains(&state.hub_tab()) {
        state.set_hub_tab(HubTab::Global);
    }
    let active = state.hub_tab();
    if let Some(clicked) = paint_tab_bar(ui, layout.tabs, &tabs, active) {
        state.set_hub_tab(clicked);
    }
    match state.hub_tab() {
        HubTab::Global => render_body(ui, layout.body, state, spec.geo),
        HubTab::Ports => {
            ports::render_ports_tab(ui, layout.body, state, spec.ports);
            None
        }
        HubTab::Diag => {
            diag::render_diag_tab(ui, layout.body, spec.diag);
            None
        }
        HubTab::Wifi => {
            wifi::render_wifi_tab(ui, layout.body, spec.wifi);
            None
        }
    }
}
