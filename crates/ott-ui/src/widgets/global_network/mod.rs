//! GN3: Global Network endpoint ledger — the process-grouped ledger surface
//! over the GN1 socket table and the GN2 geo lens (E15 §1.4/§2–§4).
//!
//! Contract per `06_global_network/FEASIBILITY.md` and the
//! `06_global_network_r2` reference renders:
//!
//! - **Ledger-first (E15 §1.1/§1.4):** the process-grouped endpoint table
//!   (System Informer grammar) is the surface; the map/globe lenses
//!   (GN4/GN5) are *lenses over the same rows*, never the only view.
//! - **Filter = dim, not hide (r2 discord render):** the process filter
//!   (NC7 declutter retired the proto / state / country facets — the
//!   toolbar pills are the surface's only filter now); matching rows keep
//!   their ink, the rest dim — "nothing is filtered out of the table". The
//!   ledger meta reports `N of M rows` while the filter is active.
//! - **Honesty (E15 §3.4/§4):** the `GEO-OFFLINE` annunciator is the only
//!   chip left (Q4 retired `GEO LOADED` / `PARTIAL-OWNERSHIP` + the
//!   ledger's `OWNERSHIP`/`GEO`/`CHURN` footnotes; NC7 retired the `SCOPE`
//!   band) — the footer keeps the one quiet DB-IP CC BY 4.0 credit.
//! - **Sharp grammar (P0.1):** rectilinear `0px` filter pills / cells,
//!   1px `#5C5C5C` frames, white-inverted active cell; `#c40606` never fires
//!   (no critical net state in this feature).
//!
//! Grouping rule (documented, deterministic): rows gather into per-process
//! groups; groups carrying at least one remote endpoint ride ahead of the
//! local-only groups (N3), count-desc with first-appearance tiebreak within
//! each tier, and the unresolved `—` group always sorts last; within a
//! group remote rows ride ahead of the LOCAL tail (`cc == LOCAL` or no
//! remote endpoint — N3), state rank (EST first, TIME_WAIT churn and
//! LISTEN/UDP tails after — the r2 ledger grammar) inside each partition,
//! stable within a rank. Red never fires; dim tones carry the caveat
//! states (TIME_WAIT / unresolved pid).

pub mod chrome;
/// W2: the dense nearby-city Option 4 grouping — the screen-space proximity
/// clustering + micro-pinpoint roles + the cluster roster the 2D map and the
/// 3D globe share (the `u4_dense_cities` study's shipped option).
pub mod clusters;
/// UN5 / v01310 D1: the DIAG tab body — the finalized V3+V2+DNS design
/// (framed glyph chain + inline RTT bridges + clean DNS/IPv6/RE-TEST bar).
pub mod diag;
/// GN6: the compact embedded dashboard lens + the pop-out trigger.
pub mod embedded;
pub mod globe_3d;
/// UN4: the tabbed hub shell — summary band + `[GLOBAL │ PORTS │ DIAG │ WI-FI]`.
pub mod hub;
pub mod ledger;
pub mod map_2d;
/// W2: the PORTS tab body — the OPT 1 ultra-clean sortable table over
/// the [`ott_core::net_ports`] view (port-first, inline filter only).
pub mod ports;
/// WF2: the approved `b1` Wi-Fi tab body — association / signal sparkline /
/// link rate / frame counters / channel busy% radar / scan-cache ledger
/// over the [`ott_core::net_wifi`] sweep.
pub mod wifi;

mod filters;
pub use filters::NetFilters;
/// GN6 line-budget split: the display-token + geo-resolution helpers.
mod tokens;
use hub::HubTab;
use tokens::state_rank;
pub use tokens::{geo_labels, resolve_geo_labels, state_token, GeoLabel};

/// T6b: the city GeoIP model layer — both lenses' coordinate plotting +
/// centroid fallback and the ledger's city column (line-budget split out of
/// the per-module test files).
#[cfg(test)]
mod city_geo_tests;
/// W2: the dense-city grouping pins — proximity clustering, the
/// primary-vs-micro ranking and the roster tooltip grammar.
#[cfg(test)]
mod clusters_tests;
#[cfg(test)]
mod diag_tests;
#[cfg(test)]
mod embedded_tests;
/// N3: the ledger grouping's LOCAL-sinks-to-bottom sort pins.
#[cfg(test)]
mod group_sort_tests;
#[cfg(test)]
mod hub_tests;
#[cfg(test)]
mod ledger_hover_pipeline_tests;
/// Q2/F4b: the ledger row-hover → lens highlight seam pins + their probe harness.
#[cfg(test)]
mod ledger_hover_probes;
#[cfg(test)]
mod ledger_hover_tests;
/// NC8: the ledger's column-overflow regression pins.
#[cfg(test)]
mod ledger_tests;
#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod scroll_tests;
#[cfg(test)]
mod tests;

use eframe::egui::{self, pos2, Rect, Vec2};
use ott_core::{
    owner_coverage, GeoResolver, GeoStatus, MockGeoDb, MockSocketProvider, OwnerCoverage,
    SocketProvider, SocketRow,
};

/// The shell title (r2 title-bar grammar).
pub const TITLE: &str = "GLOBAL NETWORK";
/// Unresolved token (the r2 ledger's `—` process / pid / cc cell).
pub const UNRESOLVED: &str = "—";
/// The LOCAL geo sentinel (RFC1918/broadcast short-circuit, E15 §3.3).
pub const LOCAL: &str = "LOCAL";
/// Max process pills after `ALL` (toolbar overflow guard).
pub const MAX_PILLS: usize = 6;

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
    /// NM2: the 2D map lens's interactive view (wheel zoom / drag pan) —
    /// user-owned surface state, surviving `refresh_sample` like the globe
    /// view.
    map2d: map_2d::Map2DView,
    /// UN4: the hub's active tab (user-owned surface state — survives
    /// [`refresh_sample`](Self::refresh_sample) like the filters and lens
    /// mode; the embedded lens ignores it).
    hub_tab: HubTab,
    /// UN5: the PORTS tab's search query (user-owned surface state —
    /// survives [`refresh_sample`](Self::refresh_sample) like the filters;
    /// empty = no filter, the full grouped ledger).
    ports_query: String,
    /// W2: the PORTS tab's sort direction (user-owned surface state —
    /// survives [`refresh_sample`](Self::refresh_sample); `false` =
    /// ascending port order, the OPT 1 default).
    ports_sort_desc: bool,
    /// NC5: the dynamic home `(lat, lon)` the locator resolved from the
    /// host's cached public IP through the bundled DB-IP city table;
    /// `None` (pending/unresolved) rides the design default home.
    home: Option<(f32, f32)>,
    /// NC9: the ledger row index (into [`rows`](Self::rows)) the pointer
    /// rides right now — the lenses resolve it to its destination's arc +
    /// marker highlight (the synthetic hover); `None` = off every row.
    ledger_hover: Option<usize>,
}

impl GlobalNetworkState {
    /// Assemble over an explicit sample (the GN6 app-layer seam: the sampler
    /// thread hands rows + resolved labels each tick).
    pub fn build(
        host: &str,
        user: &str,
        rows: Vec<SocketRow>,
        geo: GeoStatus,
        labels: Vec<GeoLabel>,
    ) -> Self {
        let rows = rows
            .into_iter()
            .zip(labels)
            .map(|(row, geo)| zip_ledger(row, geo))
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
            map2d: map_2d::Map2DView::default(),
            hub_tab: HubTab::default(),
            ports_query: String::new(),
            ports_sort_desc: false,
            home: None,
            ledger_hover: None,
        }
    }

    /// The E15 §6 deterministic mock (18-row table over the [`MockGeoDb`]
    /// country lens, host `ott-hud` / user `josh`, GEO LOADED + Partial
    /// ownership — the r2 sheet's exact story).
    pub fn mock() -> Self {
        let rows = MockSocketProvider::standard().sample_sockets();
        let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
        let geo = resolver.status().clone();
        let labels = resolve_geo_labels(&rows, &mut resolver);
        Self::build("ott-hud", "josh", rows, geo, labels)
    }

    /// The sample rows with their resolved geo labels.
    pub fn rows(&self) -> &[LedgerRow] {
        &self.rows
    }

    /// The geo load state (the `GEO-OFFLINE` chip + lens-meta input).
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

    /// W2: the PORTS tab's sort direction (read seam).
    pub fn ports_sort_desc(&self) -> bool {
        self.ports_sort_desc
    }

    /// W2: flip the PORTS tab's sort direction (the PORT header click
    /// seam).
    pub fn toggle_ports_sort(&mut self) {
        self.ports_sort_desc = !self.ports_sort_desc;
    }

    /// NC5: the home `(lat, lon)` every lens paints through — the
    /// locator-resolved city once it settles, else the design default
    /// (40.7°N 74°W; the honest fallback, never a guessed home).
    pub fn home_geo(&self) -> (f32, f32) {
        self.home.unwrap_or((map_2d::HOME_LAT, map_2d::HOME_LON))
    }

    /// NC5: push the home locator's settled answer (the app's per-frame
    /// poll): the globe view re-centers on the resolved home, keeping the
    /// user's yaw/pitch/zoom offsets; `None` restores the design default
    /// on both seams (they never diverge).
    pub fn set_home(&mut self, home: Option<(f32, f32)>) {
        self.home = home;
        self.globe.home = home.unwrap_or((map_2d::HOME_LAT, map_2d::HOME_LON));
    }

    /// NC9: the ledger row index the pointer rides (the ledger's row-hover
    /// pass writes it every frame; `None` = off every row).
    pub fn ledger_hover(&self) -> Option<usize> {
        self.ledger_hover
    }

    /// NC9: push the ledger's hovered row (the ledger's per-frame write;
    /// the lenses resolve it to the arc + marker highlight — the synthetic
    /// hover that mirrors the pointer-hover focus grammar).
    pub fn set_ledger_hover(&mut self, row: Option<usize>) {
        self.ledger_hover = row;
    }

    /// The globe view (yaw/pitch drag rotation, GN5).
    pub fn globe(&self) -> &globe_3d::GlobeView {
        &self.globe
    }

    /// The mutable globe view (the drag handler).
    pub fn globe_mut(&mut self) -> &mut globe_3d::GlobeView {
        &mut self.globe
    }

    /// NM2: the 2D map lens's view (the zoom/pan read seam).
    pub fn map2d(&self) -> &map_2d::Map2DView {
        &self.map2d
    }

    /// NM2: the mutable 2D map view (the wheel/drag handler).
    pub fn map2d_mut(&mut self) -> &mut map_2d::Map2DView {
        &mut self.map2d
    }

    /// Ownership coverage over the sample (Q4 retired the chip that used
    /// to announce it — the model seam stays).
    pub fn coverage(&self) -> OwnerCoverage {
        let owned: Vec<SocketRow> = self.rows.iter().map(|r| r.row.clone()).collect();
        owner_coverage(&owned)
    }

    /// Set the process filter (`None` = ALL pill).
    pub fn set_process(&mut self, name: Option<&str>) {
        self.filters.process = name.map(str::to_owned);
    }

    /// Record one poll's churn deltas (the toolbar `60s churn` note).
    pub fn set_churn(&mut self, added: usize, closed: usize) {
        self.churn_added = added;
        self.churn_closed = closed;
    }

    /// GN6: swap in one fresh sample — the rows + resolved geo labels —
    /// **preserving the user-owned surface state** (filters, lens mode,
    /// globe view, NM2 map view, host/user identity; the churn window rides
    /// [`set_churn`](Self::set_churn) separately). The app layer drives
    /// this at the E15 §2.5 cadence so the embedded dashboard lens and the
    /// pop-out shell render one shared state.
    pub fn refresh_sample(&mut self, rows: Vec<SocketRow>, geo: GeoStatus, labels: Vec<GeoLabel>) {
        self.rows = rows
            .into_iter()
            .zip(labels)
            .map(|(row, geo)| zip_ledger(row, geo))
            .collect();
        self.geo = geo;
    }

    /// The process groups in ledger order: groups with at least one
    /// remote endpoint ride ahead of local-only groups, count-desc with
    /// first-appearance tiebreak within each tier, the unresolved `—`
    /// group always last; within each group remote rows ride ahead of the
    /// LOCAL tail (N3), state-rank sorted inside each partition.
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
        // Within-group order (N3): the remote rows ride above the LOCAL
        // tail (`cc == LOCAL` or no remote endpoint); inside each
        // partition the r2 state rank holds (EST first, T-WAIT churn and
        // LISTEN/UDP tails after) — stable = sample order inside a rank.
        for group in &mut groups {
            group.rows.sort_by_key(|&idx| {
                (
                    self.rows[idx].is_local(),
                    state_rank(self.rows[idx].row.state),
                )
            });
        }
        // Count-desc (stable sort → first-appearance breaks ties); groups
        // carrying at least one remote endpoint ride ahead of the
        // local-only groups (N3); `—` last.
        groups.sort_by_key(|g| {
            let has_remote = g.rows.iter().any(|&idx| !self.rows[idx].is_local());
            (!has_remote, std::cmp::Reverse(g.rows.len()))
        });
        let unresolved = groups
            .iter()
            .position(|g| g.name == UNRESOLVED)
            .map(|p| groups.remove(p));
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
}

/// Zip one sample's rows with their resolved geo labels into ledger rows
/// (T6b: the city/coords ride along for the map lenses + the city column).
fn zip_ledger(row: SocketRow, geo: GeoLabel) -> LedgerRow {
    LedgerRow {
        row,
        cc: geo.cc,
        city: geo.city,
        lat: geo.lat,
        lon: geo.lon,
    }
}

/// Renders the whole Global Network surface into the shell content `rect`:
/// header-band extras (meta + chips) → filter toolbar → body (the active
/// lens — GN4 2D map or GN5 3D globe — left, ledger right) → the
/// decluttered footer (NC7: the one quiet DB-IP credit). PA10: the `geo`
/// install view drives the GEO-OFFLINE empty state; the returned action
/// fires when its `[DOWNLOAD GEOIP DB]` button was clicked (the app starts
/// the downloader).
pub fn render(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_header_band(ui, rect, state);
    render_body(ui, rect, state, geo)
}

/// UN4: the GN body pipeline below the header band — toolbar → lens/ledger
/// body → decluttered footer (NC7: the proto/state/cc filter band and the
/// pinned honest-scope band are retired). NC9: the ledger paints ahead of
/// the lens so its row-hover write lands the same frame. [`render`] runs
/// it over the whole content rect; the tabbed hub runs it into the GLOBAL
/// tab's body rect (identical behavior over the same shared state).
pub fn render_body(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    let toolbar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), chrome::TOOLBAR_H));
    chrome::paint_toolbar(ui, toolbar, state);
    let footer = Rect::from_min_size(
        pos2(rect.min.x, rect.max.y - chrome::FOOTER_H),
        Vec2::new(rect.width(), chrome::FOOTER_H),
    );
    chrome::paint_footer(ui, footer);
    let body_top = toolbar.max.y + 6.0;
    let body = Rect::from_min_max(
        pos2(rect.min.x, body_top),
        pos2(rect.max.x, (footer.min.y - 8.0).max(body_top)),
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
    // NC9: the ledger paints FIRST — its row-hover pass writes
    // `ledger_hover` on the shared state, and the lenses (painted after)
    // resolve it to the arc + marker highlight in the SAME frame (the two
    // columns are disjoint rects, so the paint order carries no z-order).
    ledger::paint_ledger(ui, right, state);
    match state.lens_mode() {
        LensMode::Map2D => map_2d::paint_lens(ui, left, state, geo),
        LensMode::Globe3D => {
            globe_3d::paint_lens(ui, left, state);
            None
        }
    }
}

/// Register painter-only text as an `accesskit::Role::Label` node (the
/// shared widget grammar — painter text never reaches the widget tree).
pub(crate) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("global_network_label", text)), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(text);
    });
}
