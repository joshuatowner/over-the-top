//! GN3: Global Network endpoint ledger — the process-grouped ledger surface
//! over the GN1 socket table and the GN2 geo lens (E15 §1.4/§2–§4).
//!
//! Contract per `06_global_network/FEASIBILITY.md` and the
//! `06_global_network_r2` reference renders:
//!
//! - **Ledger-first (E15 §1.1/§1.4):** the process-grouped endpoint table
//!   (System Informer grammar) is the surface; the map/globe lenses
//!   (GN4/GN5) are *lenses over the same rows*, never the only view.
//! - **Filter = dim, not hide (r2 discord render):** process / proto / state
//!   / country filters compose (AND); matching rows keep their ink, the rest
//!   dim — "nothing is filtered out of the table". The ledger meta reports
//!   `N of M rows` while any filter is active.
//! - **Honesty chips + footnotes (E15 §3.4/§4):** `GEO LOADED` / `GEO-OFFLINE`
//!   and `PARTIAL-OWNERSHIP` annunciators, the `OWNERSHIP n/m`, `GEO` and
//!   `CHURN` footnotes, and the pinned `HONEST SCOPE` line — *per-app country
//!   / endpoints only, no per-peer MB/s without eBPF*.
//! - **Sharp grammar (P0.1):** rectilinear `0px` filter pills / cells,
//!   1px `#5C5C5C` frames, white-inverted active cell; `#c40606` never fires
//!   (no critical net state in this feature).
//!
//! Grouping rule (documented, deterministic): rows gather into per-process
//! groups; groups order by row-count descending with first-appearance
//! tiebreak, and the unresolved `—` group always sorts last; within a group
//! rows order by state rank (EST first, TIME_WAIT churn and LISTEN/UDP
//! tails after — the r2 ledger grammar), stable within a rank. Red never
//! fires; dim tones carry the caveat states (TIME_WAIT / unresolved pid).

pub mod chrome;
/// UN5: the DIAG tab body — gateway / DNS / internet-path cards over the
/// honest collector readings (per-section collapse, DIAG §5).
pub mod diag;
/// GN6: the compact embedded dashboard lens + the pop-out trigger.
pub mod embedded;
pub mod globe_3d;
/// UN4: the tabbed hub shell — summary band + `[GLOBAL │ PORTS │ DIAG │ WI-FI]`.
pub mod hub;
pub mod ledger;
pub mod map_2d;
/// UN5: the PORTS tab body — census strip + search + grouped ledger over
/// the [`ott_core::net_ports`] view (bind-scope-only chips, NP3 §4).
pub mod ports;

mod filters;
pub use filters::NetFilters;
/// GN6 line-budget split: the display-token + geo-resolution helpers.
mod tokens;
use hub::HubTab;
use tokens::state_rank;
pub use tokens::{cc_labels, resolve_cc_labels, state_token};

#[cfg(test)]
mod diag_tests;
#[cfg(test)]
mod embedded_tests;
#[cfg(test)]
mod hub_tests;
#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod tests;

use eframe::egui::{self, pos2, Rect, Vec2};
use ott_core::{
    owner_coverage, GeoResolver, GeoStatus, MockGeoDb, MockSocketProvider, OwnerCoverage, Proto,
    SocketProvider, SocketRow, SocketState,
};

/// The shell title (r2 title-bar grammar).
pub const TITLE: &str = "GLOBAL NETWORK";
/// Unresolved token (the r2 ledger's `—` process / pid / cc cell).
pub const UNRESOLVED: &str = "—";
/// The LOCAL geo sentinel (RFC1918/broadcast short-circuit, E15 §3.3).
pub const LOCAL: &str = "LOCAL";
/// Max process pills after `ALL` (toolbar overflow guard).
pub const MAX_PILLS: usize = 6;
/// Fixed display order for the state filter tokens (r2 STATE vocabulary).
pub const STATE_ORDER: [&str; 4] = ["EST", "LISTEN", "UDP", "T-WAIT"];

// UN5 line-budget split: the ledger vocabulary lives in `ledger.rs`,
// re-exported here so every call site stays put (the `tokens.rs` precedent).
pub use ledger::{LedgerRow, ProcessGroup};

/// The GN3 body-lens mode: the r2 `[2D MAP │ 3D GLOBE]` segmented toggle
/// (GN5) picks which lens paints inside the lens frame — the ledger, the
/// filters and all chrome stay shared across both modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LensMode {
    /// GN4 dot-matrix plate-carrée map.
    #[default]
    Map2D,
    /// GN5 wireframe orthographic globe.
    Globe3D,
}

/// The whole GN3 surface state: the sample rows + resolved geo labels, the
/// load states the chips report, the filters and the 60 s churn window.
#[derive(Debug, Clone)]
pub struct GlobalNetworkState {
    rows: Vec<LedgerRow>,
    geo: GeoStatus,
    host: String,
    user: String,
    filters: NetFilters,
    churn_added: usize,
    churn_closed: usize,
    lens: LensMode,
    globe: globe_3d::GlobeView,
    /// UN4: the hub's active tab (user-owned surface state — survives
    /// [`refresh_sample`](Self::refresh_sample) like the filters and lens
    /// mode; the embedded lens ignores it).
    hub_tab: HubTab,
    /// UN5: the PORTS tab's search query (user-owned surface state —
    /// survives [`refresh_sample`](Self::refresh_sample) like the filters;
    /// empty = no filter, the full grouped ledger).
    ports_query: String,
}

impl GlobalNetworkState {
    /// Assemble over an explicit sample (the GN6 app-layer seam: the sampler
    /// thread hands rows + resolved labels each tick).
    pub fn build(
        host: &str,
        user: &str,
        rows: Vec<SocketRow>,
        geo: GeoStatus,
        cc: Vec<String>,
    ) -> Self {
        let rows = rows
            .into_iter()
            .zip(cc)
            .map(|(row, cc)| LedgerRow { row, cc })
            .collect();
        Self {
            rows,
            geo,
            host: host.to_owned(),
            user: user.to_owned(),
            filters: NetFilters::default(),
            churn_added: 0,
            churn_closed: 0,
            lens: LensMode::default(),
            globe: globe_3d::GlobeView::default(),
            hub_tab: HubTab::default(),
            ports_query: String::new(),
        }
    }

    /// The E15 §6 deterministic mock (18-row table over the [`MockGeoDb`]
    /// country lens, host `ott-hud` / user `josh`, GEO LOADED + Partial
    /// ownership — the r2 sheet's exact story).
    pub fn mock() -> Self {
        let rows = MockSocketProvider::standard().sample_sockets();
        let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
        let geo = resolver.status().clone();
        let cc = resolve_cc_labels(&rows, &mut resolver);
        Self::build("ott-hud", "josh", rows, geo, cc)
    }

    /// The sample rows with their resolved geo labels.
    pub fn rows(&self) -> &[LedgerRow] {
        &self.rows
    }

    /// The geo load state (the `GEO LOADED` / `GEO-OFFLINE` chip input).
    pub fn geo(&self) -> &GeoStatus {
        &self.geo
    }

    /// The host label (the map lens's `HOME · <host>` caption).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The live filters.
    pub fn filters(&self) -> &NetFilters {
        &self.filters
    }

    /// The active body-lens mode (the `[2D MAP │ 3D GLOBE]` toggle).
    pub fn lens_mode(&self) -> LensMode {
        self.lens
    }

    /// Set the body-lens mode (the toggle click seam).
    pub fn set_lens_mode(&mut self, mode: LensMode) {
        self.lens = mode;
    }

    /// The hub's active tab (the pop-out's `[GLOBAL │ PORTS │ DIAG │ WI-FI]`
    /// bar selection).
    pub fn hub_tab(&self) -> HubTab {
        self.hub_tab
    }

    /// Set the hub's active tab (the tab-bar click seam).
    pub fn set_hub_tab(&mut self, tab: HubTab) {
        self.hub_tab = tab;
    }

    /// UN5: the PORTS tab's live search query — the search box's backing
    /// string (`TextEdit` drives it in place).
    pub fn ports_query_mut(&mut self) -> &mut String {
        &mut self.ports_query
    }

    /// UN5: the PORTS tab's search query (read seam).
    pub fn ports_query(&self) -> &str {
        &self.ports_query
    }

    /// The globe view (yaw/pitch drag rotation, GN5).
    pub fn globe(&self) -> &globe_3d::GlobeView {
        &self.globe
    }

    /// The mutable globe view (the drag handler).
    pub fn globe_mut(&mut self) -> &mut globe_3d::GlobeView {
        &mut self.globe
    }

    /// Ownership coverage over the sample (the `PARTIAL-OWNERSHIP` chip).
    pub fn coverage(&self) -> OwnerCoverage {
        let owned: Vec<SocketRow> = self.rows.iter().map(|r| r.row.clone()).collect();
        owner_coverage(&owned)
    }

    /// Set the process filter (`None` = ALL pill).
    pub fn set_process(&mut self, name: Option<&str>) {
        self.filters.process = name.map(str::to_owned);
    }

    /// Set the proto filter (`None` = ALL cell).
    pub fn set_proto(&mut self, proto: Option<Proto>) {
        self.filters.proto = proto;
    }

    /// Set the state-token filter (`None` = ALL cell).
    pub fn set_state(&mut self, token: Option<&str>) {
        self.filters.state = token.map(str::to_owned);
    }

    /// Set the country-label filter (`None` = ALL cell).
    pub fn set_cc(&mut self, cc: Option<&str>) {
        self.filters.cc = cc.map(str::to_owned);
    }

    /// Record one poll's churn deltas (the toolbar `60s churn` note).
    pub fn set_churn(&mut self, added: usize, closed: usize) {
        self.churn_added = added;
        self.churn_closed = closed;
    }

    /// GN6: swap in one fresh sample — the rows + resolved geo labels —
    /// **preserving the user-owned surface state** (filters, lens mode,
    /// globe view, host/user identity; the churn window rides
    /// [`set_churn`](Self::set_churn) separately). The app layer drives
    /// this at the E15 §2.5 cadence so the embedded dashboard lens and the
    /// pop-out shell render one shared state.
    pub fn refresh_sample(&mut self, rows: Vec<SocketRow>, geo: GeoStatus, cc: Vec<String>) {
        self.rows = rows
            .into_iter()
            .zip(cc)
            .map(|(row, cc)| LedgerRow { row, cc })
            .collect();
        self.geo = geo;
    }

    /// The process groups in ledger order (count-desc, first-appearance
    /// tiebreak, unresolved last; sample order within each group).
    pub fn groups(&self) -> Vec<ProcessGroup> {
        let mut groups: Vec<ProcessGroup> = Vec::new();
        for (idx, row) in self.rows.iter().enumerate() {
            let name = row.proc_group().to_owned();
            match groups.iter_mut().find(|g| g.name == name) {
                Some(g) => g.rows.push(idx),
                None => groups.push(ProcessGroup {
                    name,
                    rows: vec![idx],
                }),
            }
        }
        // Within-group order: a group's EST rows sit above its LISTEN /
        // T-WAIT / UDP tail (the r2 ledger grammar); stable = sample order
        // inside a rank.
        for group in &mut groups {
            group
                .rows
                .sort_by_key(|&idx| state_rank(self.rows[idx].row.state));
        }
        // Count-desc (stable sort → first-appearance breaks ties); `—` last.
        let unresolved = groups
            .iter()
            .position(|g| g.name == UNRESOLVED)
            .map(|p| groups.remove(p));
        groups.sort_by_key(|g| std::cmp::Reverse(g.rows.len()));
        groups.extend(unresolved);
        groups
    }

    /// The ledger indices passing every active filter (the dim-not-hide
    /// highlight set).
    pub fn matched(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| self.filters.matches(r))
            .map(|(i, _)| i)
            .collect()
    }

    /// `(EST, LISTEN, UDP, TIME_WAIT)` hero counts (the header meta).
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut c = (0usize, 0usize, 0usize, 0usize);
        for row in &self.rows {
            match row.row.state {
                SocketState::Established => c.0 += 1,
                SocketState::Listen => c.1 += 1,
                SocketState::Udp => c.2 += 1,
                SocketState::TimeWait => c.3 += 1,
                _ => {}
            }
        }
        c
    }

    /// The header meta line (r2 verbatim grammar).
    pub fn header_meta(&self) -> String {
        let (est, listen, udp, twait) = self.counts();
        format!(
            "{} · user {} · socket-table layer · EST {est} · LISTEN {listen} · UDP {udp} · TIME_WAIT {twait}",
            self.host, self.user
        )
    }

    /// The ledger meta (right of the caption): `N of M rows` while a filter
    /// is active, else `M rows · 1 Hz`.
    pub fn ledger_meta(&self) -> String {
        if self.filters.is_active() {
            format!("{} of {} rows", self.matched().len(), self.rows.len())
        } else {
            format!("{} rows · 1 Hz", self.rows.len())
        }
    }

    /// The process pill labels: `ALL` + the named groups in ledger order
    /// (cap [`MAX_PILLS`]; the unresolved group has no pill).
    pub fn pills(&self) -> Vec<String> {
        let mut pills = vec!["ALL".to_owned()];
        for group in self.groups().iter().filter(|g| g.name != UNRESOLVED) {
            if pills.len() > MAX_PILLS {
                break;
            }
            pills.push(group.name.clone());
        }
        pills
    }

    /// The state filter tokens: `ALL` + the tokens present in the table, in
    /// [`STATE_ORDER`] order.
    pub fn state_options(&self) -> Vec<String> {
        let mut out = vec!["ALL".to_owned()];
        for token in STATE_ORDER {
            if self.rows.iter().any(|r| state_token(r.row.state) == token) {
                out.push((*token).to_owned());
            }
        }
        out
    }

    /// The proto filter tokens (`ALL` + the protos present in the table).
    pub fn proto_options(&self) -> Vec<String> {
        let mut out = vec!["ALL".to_owned()];
        if self.rows.iter().any(|r| r.row.proto == Proto::Tcp) {
            out.push("TCP".to_owned());
        }
        if self.rows.iter().any(|r| r.row.proto == Proto::Udp) {
            out.push("UDP".to_owned());
        }
        out
    }

    /// The country filter tokens: `ALL` + remote countries count-desc
    /// (first-appearance tiebreak), then `LOCAL`, then [`UNRESOLVED`] last.
    pub fn cc_options(&self) -> Vec<String> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for row in &self.rows {
            match counts.iter_mut().find(|(t, _)| *t == row.cc) {
                Some((_, n)) => *n += 1,
                None => counts.push((row.cc.clone(), 1)),
            }
        }
        // Remote countries count-desc (stable → first-appearance tiebreak),
        // then LOCAL, then the unresolved token last.
        let mut countries: Vec<(String, usize)> = counts
            .iter()
            .filter(|(t, _)| t != LOCAL && t != UNRESOLVED)
            .cloned()
            .collect();
        countries.sort_by_key(|c| std::cmp::Reverse(c.1));
        let mut out = vec!["ALL".to_owned()];
        out.extend(countries.into_iter().map(|(t, _)| t));
        if counts.iter().any(|(t, _)| t == LOCAL) {
            out.push(LOCAL.to_owned());
        }
        if counts.iter().any(|(t, _)| t == UNRESOLVED) {
            out.push(UNRESOLVED.to_owned());
        }
        out
    }

    /// Remote rows whose geo label degraded to [`UNRESOLVED`] (the GEO
    /// footnote's unresolved count).
    pub fn geo_unresolved(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.row.raddr.is_some() && r.cc == UNRESOLVED)
            .count()
    }

    /// The toolbar churn note (`60s churn +3 / −2`), `None` while the window
    /// is quiet (never paint a fake zero delta).
    pub fn churn_note(&self) -> Option<String> {
        (self.churn_added + self.churn_closed > 0)
            .then(|| format!("60s churn +{} / −{}", self.churn_added, self.churn_closed))
    }
}

/// Renders the whole Global Network surface into the shell content `rect`:
/// header-band extras (meta + chips) → filter toolbar → proto/state/cc
/// filter band → body (the active lens — GN4 2D map or GN5 3D globe — left,
/// ledger right) → the pinned honest-scope band. PA10: the `geo` install
/// view drives the GEO-OFFLINE empty state; the returned action fires when
/// its `[DOWNLOAD GEOIP DB]` button was clicked (the app starts the
/// downloader).
pub fn render(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_header_band(ui, rect, state);
    render_body(ui, rect, state, geo)
}

/// UN4: the GN body pipeline below the header band — toolbar → filter band
/// → lens/ledger body → pinned honest band. [`render`] runs it over the
/// whole content rect; the tabbed hub runs it into the GLOBAL tab's body
/// rect (identical behavior over the same shared state).
pub fn render_body(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    let toolbar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), chrome::TOOLBAR_H));
    chrome::paint_toolbar(ui, toolbar, state);
    let filt = Rect::from_min_size(
        pos2(rect.min.x, toolbar.max.y),
        Vec2::new(rect.width(), chrome::FILT_H),
    );
    chrome::paint_filter_band(ui, filt, state);
    let honest = Rect::from_min_size(
        pos2(rect.min.x, rect.max.y - chrome::HONEST_H),
        Vec2::new(rect.width(), chrome::HONEST_H),
    );
    chrome::paint_honest_band(ui, honest, state);
    let body_top = filt.max.y + 6.0;
    let body = Rect::from_min_max(
        pos2(rect.min.x, body_top),
        pos2(rect.max.x, (honest.min.y - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = Rect::from_min_size(body.min, Vec2::new(split, body.height()));
    let right = Rect::from_min_size(
        pos2(body.min.x + split + chrome::COL_GAP, body.min.y),
        Vec2::new(
            (body.width() - split - chrome::COL_GAP).max(0.0),
            body.height(),
        ),
    );
    let action = match state.lens_mode() {
        LensMode::Map2D => map_2d::paint_lens(ui, left, state, geo),
        LensMode::Globe3D => {
            globe_3d::paint_lens(ui, left, state);
            None
        }
    };
    ledger::paint_ledger(ui, right, state);
    action
}

/// Register painter-only text as an `accesskit::Role::Label` node (the
/// shared widget grammar — painter text never reaches the widget tree).
pub(crate) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("global_network_label", text)), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(text);
    });
}
