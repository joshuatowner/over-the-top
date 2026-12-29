//! GN5: the 3D globe lens — a wireframe orthographic projection over the
//! same socket rows as the GN4 map (E15 §1.1 lens-first contract + the
//! `global_net_3d_globe_1280x760.png` reference).
//!
//! Contract:
//!
//! - **Lens, not surface (E15 §1.1):** the globe paints *inside* the GN3
//!   lens frame over the same rows; the ledger stays the primary surface.
//! - **Orthographic, computed:** a true orthographic projection centered on
//!   the design home (40.7°N 74°W) with a `30°` graticule; drag on the body
//!   rotates yaw/pitch (the view lives on [`super::GlobalNetworkState`]).
//! - **Elevated great-circle arcs (U2):** ESTABLISHED rows with a resolvable
//!   country draw true 3D great-circle arcs from the home marker, radially
//!   elevated by `1 + h·sin(PI·t)` (the lift `h` scaling with the sweep) and
//!   projected through the camera frame ([`Ortho::project_vec`]): the sine
//!   envelope pins both endpoints strictly on the sphere surface (never
//!   ending in space), the mid-sweep arches above the limb, and a sample
//!   behind the opaque disc (`z <= 0 && x² + y² <= 1`) breaks the run — the
//!   arch dives cleanly behind the horizon. The disc radius reserves the max
//!   lift, so no drawn pixel ever clips against the body border.
//! - **Wrap-over stubs + near-side-only home (G2):** a far-side destination
//!   stays out of the near plan — no marker, no label, its rows join the
//!   `FAR SIDE (hidden by curvature)` readout — but its great circle still
//!   draws the visible near-side stretch from the home up to the horizon limb
//!   (`far_arcs`), so rotating the globe reveals arcs wrapping around the
//!   back of the sphere to the hidden cities. The `HOME` marker itself paints
//!   only while `HOME` is on the near side — never a ghost at the disc centre.
//! - **One arc per destination (G1):** rows sharing a destination —
//!   `(city, cc)` for City DBs, bare `cc` for Country DBs — dedupe into a
//!   single arc + marker landing directly on the exact coordinates (zero fan
//!   ring); the aggregated count rides the tooltip, and the whole group's
//!   side (near/far) follows its one landing point.
//! - **Dim, not hide (r2 discord render):** while a filter is active,
//!   non-matching arcs / markers dim to `#5C5C5C` — never hidden.
//! - **Hover lock (QW6c):** the pointer over the lens body locks the nearest
//!   endpoint marker (6px) or great-circle sweep (4px) — the row's arc +
//!   marker light up together (hover outranks the filter dim) and the crisp
//!   tooltip (`CC · n` / `PROC` · `IP:port`) rides on top, clamped
//!   inside the body; a mid-drag pointer is committed to the view, not a
//!   target. The hit seam is pure ([`hover`]) and rides the 2D map's
//!   tolerances / tooltip grammar (one source).
//! - **Wheel zoom (NM3):** `1.0×`–`2.5×` scroll-wheel zoom rides
//!   [`GlobeView::zoom`] — [`Ortho::new`] scales the disc radius by it, so
//!   every seam magnifies through the one projection; the near/far split
//!   stays angular, so zooming never moves the horizon. The lens meta
//!   carries the live factor while zoomed, and a double-click resets the
//!   whole view ([`zoom::apply_interactions`]).
//! - **Sharp grammar (P0.1):** 0px corners, monochrome inks; `#c40606` never
//!   fires (no critical net state in this feature).

mod arcs;
mod bands;
/// QW6c: the pure pointer-hit seam (nearest-target selection over the
/// great-circle runs + the shared tooltip grammar) — the painter stays thin,
/// the hit contract unit-testable. Pub like the 2D map's seam (one source).
pub mod hover;
mod land;
/// QW6c line-budget split: the globe body painter (rim → graticule → surface
/// → arcs → markers → home) + the hover layer; [`paint_lens`] owns the frame.
mod world;
/// NM3: the zoom seam — the wheel-zoom clamps + the lens's single egui
/// interaction surface (drag rotate + wheel zoom + double-click reset).
mod zoom;
/// NM3: the zoom re-exports (the task-bounds grammar, one source).
pub use zoom::{ZOOM_MAX, ZOOM_MIN};

/// G2: the opposite-side-of-sphere pins — the near-side-only HOME marker and
/// the far destinations' limb wrap-over stubs.
#[cfg(test)]
mod far_tests;
#[cfg(test)]
mod hover_tests;
/// T2: the equal-area Fibonacci land surface — band-uniform spacing tests.
#[cfg(test)]
mod land_tests;
/// U2: the elevated-arc pins — endpoints on the sphere surface, the mid-sweep
/// lift, the camera-frame occlusion rule and the body containment sweep.
#[cfg(test)]
mod lift_tests;
#[cfg(test)]
mod tests;
/// NM3: the zoom-seam pins — the clamps, the orthographic magnification, the
/// meta prefix + the headless wheel/reset wiring.
#[cfg(test)]
mod zoom_tests;

use eframe::egui::{Pos2, Rect, Vec2};

use crate::widgets::global_network::{chrome, map_2d, GlobalNetworkState};

/// Graticule step in degrees for meridians *and* parallels (task spec).
pub const GRATICULE_STEP: f32 = 30.0;
/// Sample step along each graticule line (degrees).
pub const GRATICULE_SAMPLE: f32 = 3.0;
/// Rim inset from the lens body half-min-side (px).
pub const RIM_PAD: f32 = 14.0;
/// Yaw degrees per pixel of horizontal drag.
pub const YAW_PER_PX: f32 = 0.3;
/// Far-side readout caption (r2 verbatim).
pub const FAR_SIDE_CAP: &str = "FAR SIDE (hidden by curvature):";
/// Far-side readout anchor: fraction of the lens body height above its
/// bottom edge (the r2 lower-right quadrant; keeps the text off the limb).
pub const FAR_SIDE_LOW_FRAC: f32 = 0.18;
/// Legend tail (r2 grammar).
pub const LEGEND_TAIL: &str = "· hidden far-side endpoints stay in the ledger";

/// The globe view: yaw / pitch (degrees) off the design-home center + the
/// NM3 wheel-zoom factor. The drag handler accumulates into it;
/// [`GlobeView::center`] is the projection center after clamping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobeView {
    /// Horizontal rotation about the globe axis (degrees).
    pub yaw: f32,
    /// Vertical tilt (degrees), clamped so the center stays on the sphere.
    pub pitch: f32,
    /// NM3: the wheel-zoom factor (`1.0×`–`2.5×`; every seam clamps).
    pub zoom: f32,
}

impl Default for GlobeView {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            zoom: zoom::ZOOM_MIN,
        }
    }
}

impl GlobeView {
    /// The pitch clamp keeping the center latitude on the sphere.
    fn pitch_bounds() -> (f32, f32) {
        (-(map_2d::HOME_LAT + 89.0), 89.0 - map_2d::HOME_LAT)
    }

    /// The center `(lat, lon)` after yaw/pitch (degrees).
    pub fn center(&self) -> (f32, f32) {
        let lat = (map_2d::HOME_LAT + self.pitch).clamp(-89.0, 89.0);
        (lat, map_2d::HOME_LON + self.yaw)
    }

    /// Apply one drag delta (screen px): a right drag slides the surface
    /// right (center longitude decreases), a down drag tilts it down.
    pub fn apply_drag(&mut self, delta: Vec2) {
        self.yaw -= delta.x * YAW_PER_PX;
        self.pitch += delta.y * YAW_PER_PX;
        let (lo, hi) = Self::pitch_bounds();
        self.pitch = self.pitch.clamp(lo, hi);
    }
}

/// Wrap a longitude into `[-180, 180)`.
fn wrap180(lon: f32) -> f32 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

/// The orthographic projection: the sphere centered on [`GlobeView::center`],
/// rim-inset into a disc inside `body`. Near-side points map linearly; the
/// far side projects to [`None`] (never a wrong dot).
#[derive(Debug, Clone, Copy)]
pub struct Ortho {
    /// The lens body rect.
    pub body: Rect,
    /// The active view.
    pub view: GlobeView,
    /// The disc radius (px).
    pub radius: f32,
    /// The disc center (screen px).
    pub at: Pos2,
}

impl Ortho {
    /// Build over a body rect + view. U2: the disc reserves the max arc lift
    /// — an elevated great circle arches to `(1 + LIFT_MAX) × radius` above
    /// the limb, so the radius shrinks by that factor and every drawn sample
    /// keeps `RIM_PAD` of clearance inside the body border (the arch never
    /// clips abruptly against the top/bottom frame edge). NM3: the radius
    /// scales with the view zoom (× 1.0 is exact — the identity geometry
    /// never shifts); the lift headroom scales with it, so the arc invariant
    /// survives the magnification (the body clip takes over containment).
    pub fn new(body: Rect, view: GlobeView) -> Self {
        let radius = (((body.width().min(body.height()) / 2.0 - RIM_PAD)
            / (1.0 + arcs::LIFT_MAX as f32))
            .max(8.0))
            * zoom::clamp_zoom(view.zoom);
        Self {
            body,
            view,
            radius,
            at: body.center(),
        }
    }

    /// `cos` of the great-circle angle from the view center; `> 0` = near side.
    pub(super) fn cos_c(&self, lon: f32, lat: f32) -> f32 {
        let (lat0, lon0) = self.view.center();
        let (p0, dl) = (lat0.to_radians(), wrap180(lon - lon0).to_radians());
        let p = lat.to_radians();
        p0.sin() * p.sin() + p0.cos() * p.cos() * dl.cos()
    }

    /// Whether `(lon, lat)` sits on the near side of the sphere.
    pub fn visible(&self, lon: f32, lat: f32) -> bool {
        self.cos_c(lon, lat) > 0.0
    }

    /// Project a near-side `(lon, lat)` to screen px; `None` on the far side.
    pub fn project(&self, lon: f32, lat: f32) -> Option<Pos2> {
        if !self.visible(lon, lat) {
            return None;
        }
        let (lat0, lon0) = self.view.center();
        let (p0, dl) = (lat0.to_radians(), wrap180(lon - lon0).to_radians());
        let p = lat.to_radians();
        let x = self.radius * p.cos() * dl.sin();
        let y = self.radius * (p0.cos() * p.sin() - p0.sin() * p.cos() * dl.cos());
        Some(Pos2::new(self.at.x + x, self.at.y - y))
    }

    /// U2: project a world-space 3D point (globe radius = 1.0 — the elevated
    /// arc samples' frame, [`arcs::elevated_arc`]) through the camera's
    /// orthographic basis: `+z` faces the viewer, the opaque disc is the unit
    /// circle in `(x, y)`. A point is visible on the front hemisphere
    /// (`z > 0`) **or** while arching visibly above the silhouette limb
    /// (`x² + y² > 1`); it is occluded ONLY behind the disc (`z <= 0 &&
    /// x² + y² <= 1`) — `None` there breaks the arc's run. On unit vectors
    /// this rides [`Ortho::project`] exactly (the surface seam's rule).
    pub fn project_vec(&self, v: [f64; 3]) -> Option<Pos2> {
        let (lat0, lon0) = self.view.center();
        let (p0, l0) = (lat0.to_radians() as f64, lon0.to_radians() as f64);
        let (sp, cp) = (p0.sin(), p0.cos());
        let (sl, cl) = (l0.sin(), l0.cos());
        // The view basis (east / north / toward-viewer) dotted into the world
        // vector — the same frame [`Ortho::project`] derives from lat/lon.
        let x = v[1] * cl - v[0] * sl;
        let y = cp * v[2] - sp * (v[0] * cl + v[1] * sl);
        let z = sp * v[2] + cp * (v[0] * cl + v[1] * sl);
        if z <= 0.0 && x * x + y * y <= 1.0 {
            return None;
        }
        Some(Pos2::new(
            self.at.x + (self.radius as f64 * x) as f32,
            self.at.y - (self.radius as f64 * y) as f32,
        ))
    }
}

/// One graticule polyline: a visible run of a meridian / parallel.
#[derive(Debug, Clone, PartialEq)]
pub struct GraticuleLine {
    /// Screen points (≥ 2).
    pub points: Vec<Pos2>,
    /// The equator steps up one ink tier (the 2D-map grid grammar).
    pub equator: bool,
}

/// The `30°` graticule: 12 meridians + 5 parallels, each split into visible
/// runs wherever the sphere limb breaks it.
pub fn graticule(ortho: &Ortho) -> Vec<GraticuleLine> {
    let mut out = Vec::new();
    let mut lon = -180.0;
    while lon < 180.0 {
        push_runs(ortho, &mut out, |t| (lon, t), -90.0..=90.0, false);
        lon += GRATICULE_STEP;
    }
    let mut lat = -60.0;
    while lat <= 60.0 {
        push_runs(ortho, &mut out, |t| (t, lat), -180.0..=180.0, lat == 0.0);
        lat += GRATICULE_STEP;
    }
    out
}

/// Sample one graticule line, flushing each contiguous visible run.
fn push_runs(
    ortho: &Ortho,
    out: &mut Vec<GraticuleLine>,
    at: impl Fn(f32) -> (f32, f32),
    range: std::ops::RangeInclusive<f32>,
    equator: bool,
) {
    let mut run: Vec<Pos2> = Vec::new();
    let mut t = *range.start();
    let end = *range.end();
    while t <= end {
        let (lon, lat) = at(t);
        match ortho.project(lon, lat) {
            Some(p) => run.push(p),
            None => flush(out, &mut run, equator),
        }
        t += GRATICULE_SAMPLE;
    }
    flush(out, &mut run, equator);
}

/// Flush a finished run (single points never form a line).
fn flush(out: &mut Vec<GraticuleLine>, run: &mut Vec<Pos2>, equator: bool) {
    if run.len() >= 2 {
        out.push(GraticuleLine {
            points: std::mem::take(run),
            equator,
        });
    } else {
        run.clear();
    }
}

/// One drawable near-side arc: a dedup destination's country (+ city when the
/// City DB resolved one), its on-sphere landing point, the projected marker,
/// the aggregated row count, the crispness and the QW6c tooltip payload (the
/// representative row's process group + remote-endpoint summary).
#[derive(Debug, Clone, PartialEq)]
pub struct GlobeArc {
    /// Country label of the arc's remote endpoint.
    pub cc: String,
    /// City name of the endpoint (T6b; City DBs only — the tooltip's bright
    /// line rides `city, cc` when present).
    pub city: Option<String>,
    /// The destination's landing point on the sphere (`(lat, lon)` degrees) —
    /// the great-circle arc's far endpoint (QW6b); G1: one dedup landing per
    /// destination (zero fan) — the City DB's exact coordinates when present,
    /// else the country centroid (T6b).
    pub to: (f32, f32),
    /// Marker point (the projected landing point).
    pub at: Pos2,
    /// The aggregated EST row count landing here (G1; `1` = a single row).
    pub count: usize,
    /// Crisp (`true`) vs dimmed (`false`) ink under the active filter — G1:
    /// crisp when *any* row in the group matches.
    pub crisp: bool,
    /// The representative row's process-group name (QW6c tooltip; `—` when
    /// unresolved).
    pub proc: String,
    /// The representative row's remote-endpoint summary (QW6c tooltip; the
    /// ledger's `IP:port` grammar).
    pub remote: String,
}

/// The globe arc plan: near-side arcs (one per dedup destination) + the
/// far-side hidden tally + the far destinations' wrap-over stubs (G2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlobeArcPlan {
    /// Near-side arcs (home → destination, great-circle slerp, limb-split).
    pub near: Vec<GlobeArc>,
    /// Far-side EST rows per country, count-desc (the `FAR SIDE` readout;
    /// G1: the far destinations' aggregated row counts).
    pub far: Vec<(String, usize)>,
    /// G2: one wrap-over stub per far-side destination — the occluded
    /// landing's great circle keeps its visible stretch (home → cresting the
    /// horizon limb → diving behind the disc, U2), so the arc wraps around
    /// the back of the sphere instead of vanishing at the rim. The landing
    /// itself stays marker/label-free.
    pub far_arcs: Vec<FarArc>,
}

/// One far-side destination's wrap-over stub (G2): the occluded landing's
/// great-circle geometry that stays visible on the near side — drawn from the
/// (near-side) home, cresting the horizon limb and diving behind the disc
/// (U2), while the landing point itself stays out of [`GlobeArcPlan::near`]
/// (its rows ride the `FAR SIDE` tally + the ledger).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FarArc {
    /// The occluded destination's landing point (`(lat, lon)` degrees) — the
    /// great-circle run's far endpoint.
    pub to: (f32, f32),
    /// Crisp (`true`) vs dimmed (`false`) ink under the active filter — G1:
    /// crisp when *any* row in the group matches.
    pub crisp: bool,
}

/// Split the EST rows with a resolvable country into near-side arcs and the
/// far-side hidden tally (the r2 `FAR SIDE` readout source). G1: the rows
/// first fold into dedup destination groups ([`map_2d::dest_groups`] — one
/// `(city, cc)` group landing directly on its exact coordinates, zero fan),
/// and each group's single landing point decides its side: near → one arc,
/// far → the group's row count joins the `FAR SIDE` tally. G2: a far group
/// also seeds a wrap-over stub ([`FarArc`]) carrying its landing + crispness,
/// so the painter can draw the great circle's visible stretch cresting the
/// horizon limb. The dim-not-hide grammar matches the 2D map (crisp when
/// any group row matches).
pub fn arc_plan(state: &GlobalNetworkState, ortho: &Ortho) -> GlobeArcPlan {
    let mut plan = GlobeArcPlan::default();
    for g in map_2d::dest_groups(state) {
        match ortho.project(g.lon, g.lat) {
            Some(at) => plan.near.push(GlobeArc {
                cc: g.cc,
                city: g.city,
                to: (g.lat, g.lon),
                at,
                count: g.count,
                crisp: g.crisp,
                proc: g.proc,
                remote: g.remote,
            }),
            None => {
                bump_tally(&mut plan.far, g.cc, g.count);
                plan.far_arcs.push(FarArc {
                    to: (g.lat, g.lon),
                    crisp: g.crisp,
                });
            }
        }
    }
    plan.far.sort_by_key(|c| std::cmp::Reverse(c.1));
    plan
}

/// Count a far-side destination's rows under its country (G1: the group's
/// aggregated count; first-appearance tiebreak rides the stable sort).
fn bump_tally(counts: &mut Vec<(String, usize)>, cc: String, n: usize) {
    match counts.iter_mut().find(|(c, _)| *c == cc) {
        Some((_, m)) => *m += n,
        None => counts.push((cc, n)),
    }
}

/// The lens-frame meta (r2 grammar): the live view center, carrying the NM3
/// zoom factor while zoomed (the identity view keeps the frozen grammar).
pub fn globe_meta(view: &GlobeView) -> String {
    let (lat, lon) = view.center();
    let lon = wrap180(lon);
    let center = format!(
        "centered on {:.1}°{} {:.1}°{}",
        lat.abs(),
        if lat >= 0.0 { "N" } else { "S" },
        lon.abs(),
        if lon >= 0.0 { "E" } else { "W" },
    );
    if view.zoom > zoom::ZOOM_MIN {
        format!("{:.1}× · {center}", view.zoom)
    } else {
        center
    }
}

/// Renders the whole left lens column in globe mode: the reserved GN3 frame,
/// the orthographic body (graticule → rim → arcs → markers → home), the
/// far-side readout, the tally band and the globe legend. The body allocation
/// is the lens's single interaction surface ([`zoom::apply_interactions`]):
/// dragging rotates yaw/pitch on the shared state, the wheel zooms
/// `1.0×`–`2.5×`, a double-click resets, and the same allocation carries the
/// QW6c hover probe (suppressed mid-drag).
pub fn paint_lens(ui: &mut egui::Ui, rect: Rect, state: &mut GlobalNetworkState) {
    chrome::paint_lens_frame(ui, rect, state);
    // The single geometry seam — the same lens body the 2D map frames (the
    // preview harness + the hover probe aim through it).
    let body = map_2d::lens_body(rect);
    let pointer = zoom::apply_interactions(ui, state, body);
    if body.width() > 40.0 && body.height() > 40.0 {
        let ortho = Ortho::new(body, *state.globe());
        let plan = arc_plan(state, &ortho);
        world::paint_globe(ui, &ortho, &plan, state, pointer);
        bands::paint_far_side(ui, &ortho, &plan.far);
    }
    let tally = map_2d::est_tally(state);
    let tally_band = Rect::from_min_size(
        Pos2::new(rect.min.x, body.max.y + map_2d::BAND_GAP),
        Vec2::new(rect.width(), map_2d::TALLY_H),
    );
    map_2d::bands::paint_tally_band(ui, tally_band, &tally, state.filters().is_active());
    let legend_band = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - map_2d::LEGEND_H),
        Vec2::new(rect.width(), map_2d::LEGEND_H),
    );
    bands::paint_legend(ui, legend_band);
}
