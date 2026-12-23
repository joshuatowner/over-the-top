//! UN4: the tabbed hub shell — the persistent compact summary band +
//! `[GLOBAL │ PORTS │ DIAG │ WI-FI]` tab bar over the GN6 pop-out
//! `detail_shell` (SYNTHESIS §1, §3.2–§3.3).
//!
//! Contract:
//!
//! - **One shell, four questions:** GLOBAL = who is talking now (+ geo);
//!   PORTS = what is bound and who owns it; DIAG = can the machine reach
//!   out; WI-FI = the radio's own state. The hub *extends* the shipped
//!   pop-out — no new dashboard slot, no second data path, no new layout
//!   gate; every tab renders over the one shared [`GlobalNetworkState`].
//! - **Summary band (SYNTHESIS §3.3):** the persistent strip above the
//!   tab bar — `LINK iface · oper · rates │ PING │ LIS · ownership` —
//!   each cell degrades per its data source: a cell whose source has no
//!   reading this frame is **hidden**, never `0.0.0.0` / `0 ms` / a
//!   fabricated number. The gateway-RTT cell rides the DIAG probe lane
//!   (UN5) — hidden until then, never a placeholder number.
//! - **Wi-Fi auto-hide (SYNTHESIS §4):** the `WI-FI` tab disappears
//!   unless [`ott_core::net_wifi`] confirms an 802.11 interface — never
//!   a dimmed-empty tab, never a stub. `Absent` and `Unsupported` both
//!   render the 3-tab bar.
//! - **GLOBAL identity (UN4):** the GLOBAL tab renders the shipped GN
//!   body pipeline unchanged (`render_body`) over the same shared state —
//!   2D map / 3D globe / GeoIP download / process-filtered ledger.
//! - **Monochrome discipline:** no `#c40606` anywhere in this lane;
//!   degrade states are dim ink (SYNTHESIS §5 never-list).

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::{net_wifi::WifiDetection, OwnerCoverage};

use crate::{
    format, theme,
    widgets::{
        detail_shell::segmented_toggle,
        global_network::{chrome, diag, label_node, ports, render_body, GlobalNetworkState},
        net_status::BadgeOutcome,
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

    /// The honest pending note for the one tab whose surface build is
    /// still pending (the P3 Wi-Fi radio lane): a dim caption stating the
    /// lane is not wired yet — never an empty frame, never stub data
    /// posing as a ledger. UN5 shipped the PORTS + DIAG bodies; GLOBAL is
    /// the shipped GN pipeline.
    fn pending_note(self) -> &'static str {
        match self {
            HubTab::Wifi => "WI-FI LANE · PENDING",
            _ => "",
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

// ── Summary band ───────────────────────────────────────────────────────────

/// The persistent summary band height (the ~64px strip, SYNTHESIS §3.3).
pub const BAND_H: f32 = 64.0;
/// The tab-bar row height (the toggle rides inside it, vertically centered).
pub const TAB_ROW_H: f32 = 36.0;
/// The segmented-toggle height inside the tab row.
pub const TAB_H: f32 = 24.0;
/// Vertical gap between the band / tab row / body.
pub const HUB_GAP: f32 = 8.0;
/// Cell side padding (the P0.1 cell grammar).
const CELL_PAD_X: f32 = 9.0;
/// Gap between adjacent band cells (the hairline divider rides the midpoint).
const BAND_CELL_GAP: f32 = 28.0;
/// The label-row center offset inside the band.
const BAND_LABEL_Y: f32 = 20.0;
/// The value-row center offset inside the band.
const BAND_VALUE_Y: f32 = 42.0;
/// Divider inset from the band top/bottom edges.
const DIVIDER_INSET: f32 = 14.0;

/// The hub's resolved layout for one frame (measure-then-paint): the band,
/// the tab row and the active tab's body, stacked with [`HUB_GAP`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HubLayout {
    /// The persistent summary band (top of the content rect).
    pub band: Rect,
    /// The tab-bar row (below the band).
    pub tabs: Rect,
    /// The active tab's body rect (below the tab row).
    pub body: Rect,
}

/// Pure hub layout for `content` (unit-testable): band → tab row → body,
/// each below the last with [`HUB_GAP`]; degenerate rects clamp instead of
/// inverting.
pub fn hub_layout(content: Rect) -> HubLayout {
    let band = Rect::from_min_size(content.min, Vec2::new(content.width(), BAND_H));
    let tabs = Rect::from_min_size(
        Pos2::new(content.min.x, band.max.y + HUB_GAP),
        Vec2::new(content.width(), TAB_ROW_H),
    );
    let body_top = (tabs.max.y + HUB_GAP).min(content.max.y);
    let body = Rect::from_min_max(Pos2::new(content.min.x, body_top), content.max);
    HubLayout { band, tabs, body }
}

/// One summary band cell: caption + value + liveness. [`BandData::cells`]
/// builds these; the painter stays dumb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandCell {
    /// The cell caption (micro-caps, dim ink): `LINK` / `PING` / `LIS`.
    pub label: &'static str,
    /// The cell value line.
    pub value: String,
    /// `true` = a live reading (primary ink); `false` = a dim degrade
    /// state (`ERR` / `ICMP UNAVAILABLE` / `PARTIAL-OWNERSHIP` — state,
    /// never a second alarm, NP2 iron rule 6).
    pub live: bool,
}

/// The summary band's data inputs for one frame. The app assembles these
/// from the live widget states; every source degrades to a **hidden** cell
/// when it has no reading (SYNTHESIS §3.3: hidden row → hidden cell, never
/// `0.0.0.0` / `0 ms`).
#[derive(Debug, Clone)]
pub struct BandData {
    /// Resolved interface name (empty → the LINK cell hides: never a
    /// fabricated interface).
    pub interface: String,
    /// Operational-state display name (`UP`/`DOWN`/…; `None` → omitted —
    /// the driver reported none).
    pub oper_state: Option<String>,
    /// Up (TX) / down (RX) rates in bytes/sec (the LINK cell's chevron run).
    pub up_bps: f64,
    pub down_bps: f64,
    /// The latest ping badge label (empty until the first probe result →
    /// the PING cell hides).
    pub ping_value: String,
    /// The ping badge's outcome class (the UN1 honesty grammar).
    pub ping_outcome: BadgeOutcome,
    /// TCP LISTEN count over the sample (0 rows → the LIS cell hides).
    pub listeners: usize,
    /// Ownership coverage over the sample rows (the `PARTIAL-OWNERSHIP`
    /// grammar).
    pub ownership: OwnerCoverage,
    /// Rows with a resolved owning pid / total rows (the `n/m` ratio).
    pub resolved: usize,
    pub total: usize,
}

impl Default for BandData {
    /// The unsampled frame: every source empty → every cell hidden. The
    /// ownership default matches the core's empty-table semantics
    /// (`owner_coverage(&[]) == Full`, vacuously true; the LIS cell hides
    /// on `total == 0` regardless).
    fn default() -> Self {
        Self {
            interface: String::new(),
            oper_state: None,
            up_bps: 0.0,
            down_bps: 0.0,
            ping_value: String::new(),
            ping_outcome: BadgeOutcome::default(),
            listeners: 0,
            ownership: OwnerCoverage::Full,
            resolved: 0,
            total: 0,
        }
    }
}

impl BandData {
    /// The band cells in synthesis order, sources without a reading
    /// dropped whole (never a zeroed placeholder).
    pub fn cells(&self) -> Vec<BandCell> {
        let mut cells = Vec::new();
        if !self.interface.is_empty() {
            cells.push(self.link_cell());
        }
        if let Some(cell) = self.ping_cell() {
            cells.push(cell);
        }
        if self.total > 0 {
            cells.push(self.listeners_cell());
        }
        cells
    }

    /// The `LINK` cell: `iface · oper · TX tx/s · RX rx/s` (the v1
    /// `tx_sec`/`rx_sec` vocabulary — the Exo face carries no `∧`/`∨`
    /// glyph, so the band stays text-only; `oper` drops when the driver
    /// reports none).
    fn link_cell(&self) -> BandCell {
        let up = format::format_rate(self.up_bps);
        let down = format::format_rate(self.down_bps);
        let mut value = self.interface.clone();
        if let Some(oper) = &self.oper_state {
            value.push_str(&format!(" · {oper}"));
        }
        value.push_str(&format!(" · TX {up}/s · RX {down}/s"));
        BandCell {
            label: "LINK",
            value,
            live: true,
        }
    }

    /// The `PING` cell: the shipped T28 probe's last outcome — `Ok` is a
    /// real ms reading, `Err` the measured-failure vocabulary,
    /// `Unavailable` the dim `ICMP UNAVAILABLE` capability state (never a
    /// fabricated latency, UN1); `Pending` (no result yet) hides the cell.
    fn ping_cell(&self) -> Option<BandCell> {
        if self.ping_value.is_empty() {
            return None;
        }
        let (value, live) = match self.ping_outcome {
            BadgeOutcome::Ok => (format!("{} ms", self.ping_value), true),
            BadgeOutcome::Err => ("ERR".to_owned(), false),
            BadgeOutcome::Unavailable => ("ICMP UNAVAILABLE".to_owned(), false),
            BadgeOutcome::Pending => return None,
        };
        Some(BandCell {
            label: "PING",
            value,
            live,
        })
    }

    /// The `LIS` cell: the listener count + the ownership caveat ratio —
    /// dim while coverage is not [`OwnerCoverage::Full`] (the state, not
    /// an alarm).
    fn listeners_cell(&self) -> BandCell {
        let (qualifier, live) = match self.ownership {
            OwnerCoverage::Full => ("OWNERSHIP", true),
            OwnerCoverage::Partial => ("PARTIAL-OWNERSHIP", false),
            OwnerCoverage::None => ("NO-OWNERSHIP", false),
        };
        BandCell {
            label: "LIS",
            value: format!(
                "{} · {qualifier} {}/{}",
                self.listeners, self.resolved, self.total
            ),
            live,
        }
    }
}

/// Paints the persistent summary band into `band`: cells (caption + value)
/// left-to-right with 1px hairline dividers at the cell midpoints, over a
/// bottom hairline separating the band from the tab row.
pub fn paint_band(ui: &mut egui::Ui, band: Rect, data: &BandData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.hline(
        (band.min.x)..=(band.max.x),
        band.max.y,
        Stroke::new(1.0, theme::SECONDARY),
    );
    let cells = data.cells();
    let label_font = theme::exo(theme::CAP_SIZE);
    let value_font = theme::exo(theme::TAG_SIZE);
    let mut x = band.min.x;
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            let dx = x - BAND_CELL_GAP / 2.0;
            painter.vline(
                dx,
                (band.min.y + DIVIDER_INSET)..=(band.max.y - DIVIDER_INSET),
                Stroke::new(1.0, theme::GUIDE_PRIMARY),
            );
        }
        label_node(ctx, cell.label);
        painter.text(
            Pos2::new(x, band.min.y + BAND_LABEL_Y),
            Align2::LEFT_CENTER,
            cell.label,
            label_font.clone(),
            theme::INK_DIM,
        );
        let ink = if cell.live {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        };
        label_node(ctx, &cell.value);
        painter.text(
            Pos2::new(x, band.min.y + BAND_VALUE_Y),
            Align2::LEFT_CENTER,
            &cell.value,
            value_font.clone(),
            ink,
        );
        let w = processes::measure(ctx, value_font.clone(), &cell.value).max(processes::measure(
            ctx,
            label_font.clone(),
            cell.label,
        ));
        x += w + BAND_CELL_GAP;
    }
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

/// The honest pending state for the one tab whose surface build is still
/// pending (the P3 Wi-Fi radio lane): a single dim centered note — never
/// an empty frame, never stub data.
fn paint_pending_body(ui: &mut egui::Ui, rect: Rect, tab: HubTab) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let note = tab.pending_note();
    if note.is_empty() {
        return;
    }
    label_node(ui.ctx(), note);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        note,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

// ── The hub shell ──────────────────────────────────────────────────────────

/// Per-frame inputs for [`render_hub`], bundled as a struct to stay under
/// the workspace `too_many_arguments` lint (the `detail_shell::ShellSpec`
/// pattern).
pub struct HubSpec<'a> {
    /// The geo install view driving the GLOBAL tab's GEO-OFFLINE empty
    /// state + `[DOWNLOAD GEOIP DB]` button.
    pub geo: &'a crate::widgets::geo_install::GeoDbView,
    /// The summary band's live readings (each source hides its cell when
    /// it has no reading this frame).
    pub band: &'a BandData,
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
}

/// Renders the tabbed hub into the shell content `rect`: the header-band
/// extras (the shipped chrome) → the summary band → the tab bar → the
/// active tab's body. The GLOBAL tab runs the shipped GN body pipeline
/// unchanged over the same shared state; PORTS and DIAG run their UN5 tab
/// bodies over the same [`HubSpec`] readings; WI-FI keeps the honest
/// pending note until the P3 radio lane lands. Returns the geo-install
/// action when the GLOBAL tab's `[DOWNLOAD GEOIP DB]` button was clicked.
pub fn render_hub(
    ui: &mut egui::Ui,
    content: Rect,
    state: &mut GlobalNetworkState,
    spec: &mut HubSpec<'_>,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_header_band(ui, content, state);
    let layout = hub_layout(content);
    paint_band(ui, layout.band, spec.band);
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
            paint_pending_body(ui, layout.body, HubTab::Wifi);
            None
        }
    }
}
