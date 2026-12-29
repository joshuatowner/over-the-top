//! GN4: the 2D map lens — sharp-framed equirectangular (plate carrée)
//! dot-matrix world projection with live bezier arcs from the home marker
//! (E15 §1.4/§6 + the `global_net_2d_map_1280x760.png` reference).
//!
//! Contract:
//!
//! - **Lens, not surface (E15 §1.1):** the map paints *inside* the GN3 lens
//!   frame over the same socket rows; the ledger stays the primary surface.
//!   Arcs / markers cover ESTABLISHED rows with a resolvable country; LOCAL,
//!   unresolved and listener rows stay ledger-only (the legend says so).
//! - **One arc per destination (G1):** ESTABLISHED rows sharing a destination
//!   — `(city, cc)` when the City DB resolved one, bare `cc` for Country-DB
//!   rows — dedupe into a single arc + marker landing directly on the exact
//!   coordinates (zero fan ring); the aggregated count rides the tooltip.
//! - **Dim, not hide (r2 discord render):** while a filter is active,
//!   non-matching arcs / markers dim to `#5C5C5C` — never hidden.
//! - **GEO-OFFLINE (E15 §3.4):** continent geometry + arcs hide behind the
//!   centered one-click install stack (PA10 [`crate::widgets::geo_install`]);
//!   the tally band keeps honest counts.
//! - **Hover lock (QW5d):** the pointer over the lens body locks the nearest
//!   endpoint dot (6px) or arc sweep (4px) — the row's arc + marker light up
//!   together (hover outranks the filter dim) and the crisp tooltip (`CC · n`
//!   / `PROC` · `IP:port`) rides on top, clamped inside the body.
//! - **Interactive zoom & pan (NM2):** wheel zoom (`1.0×`–`8.0×`, cursor-
//!   centered), drag pan (bounds-clamped) + double-click / pill reset ride
//!   the shared [`Map2DView`] on [`super::GlobalNetworkState`]; the view
//!   rides [`Projection`], so the arcs, markers, proximity clustering
//!   (AB2 complete linkage at `R = 13.5 px`, splitting clusters naturally as
//!   the zoom opens) and hover hit-testing all read the same zoomed screen
//!   geometry.
//! - **Bundled trunks + quiet labels (AB2):** a tight cluster draws ONE
//!   trunk arc from HOME to its hub (the busiest member) instead of N
//!   overlapping parallel arcs, and the static text is at most
//!   [`labels::LABEL_BUDGET`] well-spaced quiet country codes (≥
//!   [`labels::LABEL_CLEAR`] clearance) — no count badges, no city names.
//! - **Weighted halo + hover focus (AB3):** every multi-city hub carries a
//!   subtle √-weighted halo ring ([`halo::halo_radius`]); hovering a cluster
//!   blooms the full weighted halo, fans silver sub-lines toward each member
//!   city at relaxed true bearings, dims everything else to the quiet
//!   [`halo::FOCUS_DIM_INK`] floor and parks the anchored metro roster clear
//!   of the hub — all in the existing monochrome inks, no color.
//! - **Sharp grammar (P0.1):** 0px corners, 1px frames, monochrome inks;
//!   `#c40606` never fires (no critical net state in this feature).
//!
//! Projection: true plate carrée over the frame body — longitude linear over
//! −180..180, latitude linear over a +78..−58 crop (the r2 sheet's framing;
//! the high Arctic / Antarctica fall outside the lens). The home marker sits
//! at the r2 design home (40.7°N 74°W): v1 has no home geolocation (LOCAL
//! rows reveal nothing), so the constant is the documented design default.

mod arcs;
pub(crate) mod bands;
/// AB3 (Algo 3): the weighted-halo hover grammar — √-weighted idle halo
/// rings, the focus-dim floor ink, the sub-line fan at relaxed true
/// bearings and the anchored roster placement. Every seam is pure except
/// the three thin painters (the `hover` precedent); the globe lens rides
/// the same source.
pub mod halo;
/// NM2: the interactive view — cursor-centered zoom / bounds-clamped pan /
/// reset + the quiet `N.N× · RESET` pill. Every seam is pure; the single
/// egui surface is [`view::apply_interactions`].
mod view;
pub use view::{wheel_factor, Map2DView, ZOOM_MAX, ZOOM_MIN};
/// QW5d: the pure pointer-hit seam (nearest-target selection + the tooltip
/// readout grammar) — the painters stay thin, the hit contract testable.
pub mod hover;
/// P1: the static land-mask dot mesh cache — both 2D lenses tessellate the
/// world dots once per (body rect, ppp) and ride one `Shape::Mesh` per frame.
pub(crate) mod land_mesh;
pub mod mask;
/// The world painter split (the line-budget precedent): everything inside
/// the lens body — graticule / continents / arcs / markers / the hover layer.
mod world;
pub use world::{arc_style, marker_box, micro_ink};
/// The quiet-label pass split (the line-budget precedent): the label slots,
/// the clearance declutter + the tally-priority cc budget.
mod labels;
pub use labels::{label_slot_box, pick_label_slot, place_cc_label, LABEL_BUDGET, LABEL_CLEAR};

pub use arcs::{
    bezier_points, bow_controls, bow_controls_fit, contained, ARC_PAD, BEZIER_STEPS, BOW_FRAC,
    BOW_MAX, BOW_MIN, HOME_PAD, MARKER_PAD,
};

/// AB3: the weighted-halo sizing, sub-line bearing relaxation, idle-halo
/// collision guard and anchored roster placement pins.
#[cfg(test)]
mod halo_tests;
#[cfg(test)]
mod hover_tests;
#[cfg(test)]
mod ink_tests;
#[cfg(test)]
mod land_mesh_tests;
#[cfg(test)]
mod tally_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use ott_core::{GeoStatus, SocketState};

use crate::widgets::global_network::{chrome, GlobalNetworkState, LOCAL, UNRESOLVED};

/// Design home latitude (r2 reference; v1 has no home geolocation).
pub const HOME_LAT: f32 = 40.7;
/// Design home longitude (r2 reference).
pub const HOME_LON: f32 = -74.0;
/// Latitude crop top of the lens (the r2 sheet frames 78°N..58°S).
pub const LAT_TOP: f32 = 78.0;
/// Latitude crop bottom of the lens.
pub const LAT_BOT: f32 = -58.0;
/// Land-dot radius (the r2 pattern's ~1.1px dots at a 7px pitch).
pub const DOT_R: f32 = 1.2;
/// U3 Option A (v0133 W4): the quieter land-dot ink — the study's `#454545`
/// tier, a step below `theme::INK_DIM`'s `#5C5C5C`, so the white/silver arc
/// grammar pops against the continents at both the embedded and the pop-out
/// scales. The 2° mask and [`DOT_R`] stay verbatim — only the ink steps down.
pub const LAND_INK: Color32 = Color32::from_rgb(0x45, 0x45, 0x45);
/// Tally band height (`REMOTE COUNTRIES` caption + chips).
pub const TALLY_H: f32 = 30.0;
/// Legend band height (glyph swatches + the ledger-only note).
pub const LEGEND_H: f32 = 16.0;
/// Gap between the stacked lens bands.
pub const BAND_GAP: f32 = 8.0;
/// Chip side padding (the r2 chip grammar).
pub const CHIP_PAD_X: f32 = 8.0;
/// Gap between a chip's cc label and its count.
pub const CHIP_GAP: f32 = 8.0;
/// Gap between adjacent tally chips.
pub const CHIP_STEP: f32 = 8.0;
/// Tally caption (r2 verbatim).
pub const REMOTE_COUNTRIES: &str = "REMOTE COUNTRIES";

/// Approximate country centroids for the marker lens (`cc → (lat, lon)`).
/// A cc absent from the table draws no marker / arc — the ledger-only
/// degrade (the E10 per-field pattern), never a wrong dot.
const CENTROIDS: [(&str, f32, f32); 14] = [
    ("US", 39.8, -98.6),
    ("CA", 56.1, -106.3),
    ("BR", -10.8, -52.0),
    ("GB", 54.0, -2.5),
    ("FR", 46.6, 2.2),
    ("DE", 51.2, 10.4),
    ("NL", 52.1, 5.3),
    ("IE", 53.4, -8.2),
    ("SG", 1.35, 103.8),
    ("JP", 36.2, 138.3),
    ("KR", 36.5, 127.8),
    ("CN", 35.9, 104.2),
    ("IN", 22.4, 78.9),
    ("AU", -25.3, 133.8),
];

/// The country centroid for `cc` (`None` = no marker, ledger-only).
pub fn centroid(cc: &str) -> Option<(f32, f32)> {
    CENTROIDS
        .iter()
        .find(|(c, _, _)| *c == cc)
        .map(|(_, lat, lon)| (*lat, *lon))
}

/// The lens projection: plate carrée over `body` (lon −180..180 → width,
/// lat [`LAT_TOP`]..[`LAT_BOT`] → height), with the NM2 interactive view
/// (zoom/pan) riding the projection — every consumer (arc plan, markers,
/// clustering, graticule, land mesh, hover hit-testing) reads the same
/// screen-space geometry. Points outside the latitude crop project to
/// [`None`] (the r2 sheet's framing); under zoom the view window crops the
/// extent honestly (the clip rect owns the body edge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    /// The map body rect (frame interior below the caption hairline).
    pub body: Rect,
    /// NM2: the interactive view — the default is the identity full-extent
    /// view (the embedded lens + every frozen pin ride it byte-verbatim).
    pub view: Map2DView,
}

impl Projection {
    /// Build over a body rect with the identity view.
    pub fn new(body: Rect) -> Self {
        Self {
            body,
            view: Map2DView::default(),
        }
    }

    /// Build over a body rect + view (the interactive pop-out lens).
    pub fn with_view(body: Rect, view: Map2DView) -> Self {
        Self { body, view }
    }

    /// Project `(lon, lat)` to a body point, or `None` outside the crop.
    /// Identity-verbatim: the plate-carrée base fraction rides
    /// [`view::map_to_screen`], which collapses to the frozen formula
    /// bit-identically at the identity view.
    pub fn project(&self, lon: f32, lat: f32) -> Option<Pos2> {
        if lat > LAT_TOP || lat < LAT_BOT {
            return None;
        }
        let m = Vec2::new((lon + 180.0) / 360.0, (LAT_TOP - lat) / (LAT_TOP - LAT_BOT));
        Some(view::map_to_screen(m, self.body, &self.view))
    }

    /// The map-extent fraction under a screen position — the zoom anchor's
    /// inverse (may leave `[0,1]²`; the caller crops honestly).
    pub fn to_map(&self, screen: Pos2) -> Vec2 {
        view::screen_to_map(screen, self.body, &self.view)
    }
}

/// One drawable arc: a dedup destination — the group's country (+ city when
/// the City DB resolved one), the exact landing point, the aggregated row
/// count, the crisp/dim filter ink and the QW5d tooltip payload (the
/// representative row's process + remote-endpoint summary).
#[derive(Debug, Clone, PartialEq)]
pub struct ArcPlan {
    /// Country label of the arc's remote endpoint.
    pub cc: String,
    /// City name of the endpoint (T6b; City DBs only — the tooltip's bright
    /// line rides `city, cc` when present).
    pub city: Option<String>,
    /// Marker point: the exact destination coordinates (City DB) or the
    /// country centroid (Country DB), contained in the body — G1: one deduped
    /// landing per destination, zero jitter.
    pub at: Pos2,
    /// The aggregated EST row count landing here (G1; `1` = a single row).
    pub count: usize,
    /// Crisp (`true`) vs dimmed (`false`) ink under the active filter — G1:
    /// crisp when *any* row in the group matches.
    pub crisp: bool,
    /// The representative row's process-group name (QW5d tooltip; `—` when
    /// unresolved).
    pub proc: String,
    /// The representative row's remote-endpoint summary (QW5d tooltip; the
    /// ledger's `IP:port` grammar).
    pub remote: String,
}

/// One dedup destination (G1): the aggregation unit both lenses share — the
/// group's key (`city` + `cc`; bare `cc` for Country-DB rows), its exact
/// landing coordinates, the aggregated row tally, the crisp flag and the
/// representative row's tooltip payload.
#[derive(Debug, Clone, PartialEq)]
pub struct DestGroup {
    /// Country label of the destination.
    pub cc: String,
    /// City name (City DBs only; `None` on a Country DB / empty city).
    pub city: Option<String>,
    /// Landing latitude: the City DB's exact coordinates, else the centroid.
    pub lat: f32,
    /// Landing longitude.
    pub lon: f32,
    /// The aggregated EST row count landing here.
    pub count: usize,
    /// Crisp when *any* row in the group matches the active filter.
    pub crisp: bool,
    /// The representative (first-appearance) row's process group.
    pub proc: String,
    /// The representative row's remote-endpoint summary.
    pub remote: String,
}

/// G1: aggregate the EST rows with a resolvable, plottable destination into
/// dedup groups — one group per `(city, cc)` destination (bare `cc` for
/// Country-DB rows), landing **directly** on the City DB's exact coordinates
/// or the country-centroid fallback. LOCAL / unresolved / centroid-less rows
/// stay ledger-only; the representative row (first appearance, ledger order)
/// carries the tooltip payload and the group's crisp flag ORs over every
/// row's filter match (dim-not-hide at the group level).
pub fn dest_groups(state: &GlobalNetworkState) -> Vec<DestGroup> {
    let mut groups: Vec<DestGroup> = Vec::new();
    for row in state.rows() {
        if row.row.state != SocketState::Established {
            continue;
        }
        if row.cc == LOCAL || row.cc == UNRESOLVED {
            continue;
        }
        // T6b: the City DB's exact coordinates land the group directly; a
        // Country DB (lat/lon `None`) falls back to the country centroid
        // (never a wrong dot — a centroid-less cc stays ledger-only).
        let (lat, lon) = match (row.lat, row.lon) {
            (Some(lat), Some(lon)) => (lat, lon),
            _ => match centroid(&row.cc) {
                Some(ll) => ll,
                None => continue,
            },
        };
        let city = row.city.as_deref().filter(|c| !c.is_empty());
        let row_crisp = !state.filters().is_active() || state.filters().matches(row);
        match groups
            .iter_mut()
            .find(|g| g.city.as_deref() == city && g.cc == row.cc)
        {
            Some(g) => {
                g.count += 1;
                g.crisp |= row_crisp;
            }
            None => groups.push(DestGroup {
                cc: row.cc.clone(),
                city: city.map(str::to_owned),
                lat,
                lon,
                count: 1,
                crisp: row_crisp,
                proc: row.proc_group().to_owned(),
                remote: hover::remote_summary(&row.row),
            }),
        }
    }
    groups
}

/// The arc plan: one entry per dedup destination (G1) with a resolvable,
/// plottable country (LOCAL / unresolved / centroid-less rows stay
/// ledger-only). Same-destination rows fold into a single arc landing on the
/// exact coordinates — the aggregated count rides the tooltip, never a fan.
pub fn arc_plan(state: &GlobalNetworkState, proj: Projection) -> Vec<ArcPlan> {
    dest_groups(state)
        .into_iter()
        .filter_map(|g| {
            let base = proj.project(g.lon, g.lat)?;
            // NM2: the containment clamp is the identity view's contract
            // (every landing rides the full-extent frame); under zoom the
            // landing keeps its true screen position — off-window markers pan
            // out of the lens honestly (the clip rect owns the body edge).
            let at = if proj.view.is_identity() {
                contained(base, proj.body, MARKER_PAD)
            } else {
                base
            };
            Some(ArcPlan {
                cc: g.cc,
                city: g.city,
                // G1: the deduped arc lands directly on the exact destination
                // coordinates — zero jitter, one marker per city.
                at,
                count: g.count,
                crisp: g.crisp,
                proc: g.proc,
                remote: g.remote,
            })
        })
        .collect()
}

/// The EST-only country tally (the r2 `REMOTE COUNTRIES` chips): count-desc
/// with first-appearance tiebreak, then `LOCAL`, then [`Unresolved`] last.
pub fn est_tally(state: &GlobalNetworkState) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for row in state
        .rows()
        .iter()
        .filter(|r| r.row.state == SocketState::Established)
    {
        match counts.iter_mut().find(|(c, _)| *c == row.cc) {
            Some((_, n)) => *n += 1,
            None => counts.push((row.cc.clone(), 1)),
        }
    }
    let mut countries: Vec<(String, usize)> = counts
        .iter()
        .filter(|(c, _)| c != LOCAL && c != UNRESOLVED)
        .cloned()
        .collect();
    countries.sort_by_key(|c| std::cmp::Reverse(c.1));
    let mut out = countries;
    out.extend(
        counts
            .iter()
            .filter(|(c, _)| c == LOCAL || c == UNRESOLVED)
            .cloned(),
    );
    out
}

/// The map-lens body inside the GN3 frame: the frame interior below the
/// caption hairline, above the stacked tally + legend bands (the r2 sheet's
/// framing). The single geometry seam — [`paint_lens`] paints it, the hover
/// probe (QW5d) and the preview harness aim through it.
pub fn lens_body(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y + chrome::CAP_H + 1.0),
        Pos2::new(
            rect.max.x - 1.0,
            (rect.max.y - TALLY_H - LEGEND_H - 2.0 * BAND_GAP).max(rect.min.y + chrome::CAP_H),
        ),
    )
}

/// Renders the whole left lens column: the reserved GN3 frame (caption +
/// hairline), the map body inside it, the `REMOTE COUNTRIES` tally band and
/// the ledger-only legend pinned to the column bottom. NM2: the body
/// allocation doubles as the interaction surface (wheel zoom / drag pan /
/// double-click + pill reset) over the shared [`Map2DView`] on `state`. The
/// GEO-OFFLINE empty state routes through [`crate::widgets::geo_install`]
/// (PA10): the returned action fires when the `[DOWNLOAD GEOIP DB]` button
/// was clicked.
pub fn paint_lens(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_lens_frame(ui, rect, state);
    let body = lens_body(rect);
    let mut action = None;
    if body.width() > 40.0 && body.height() > 40.0 {
        if matches!(state.geo(), GeoStatus::Loaded { .. }) {
            // NM2: the interaction pass owns the body allocation — the
            // returned pointer drives the hover layer (`None` mid-drag: the
            // pointer is committed to the view, not to a target).
            let pointer = view::apply_interactions(ui, body, state.map2d_mut());
            let proj = Projection::with_view(body, *state.map2d());
            world::paint_world(ui, &proj, state, pointer);
        } else {
            action = crate::widgets::geo_install::paint_lens_offline(ui, body, geo);
        }
    }
    let tally = est_tally(state);
    let tally_band = Rect::from_min_size(
        Pos2::new(rect.min.x, body.max.y + BAND_GAP),
        Vec2::new(rect.width(), TALLY_H),
    );
    bands::paint_tally_band(ui, tally_band, &tally, state.filters().is_active());
    let legend_band = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - LEGEND_H),
        Vec2::new(rect.width(), LEGEND_H),
    );
    bands::paint_legend(ui, legend_band, &tally);
    action
}
