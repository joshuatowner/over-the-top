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
//! - **Radial-bow arcs:** ESTABLISHED rows with a resolvable country draw
//!   quadratic radial-bow arcs from the home marker; endpoints hidden by the
//!   sphere are counted in the `FAR SIDE (hidden by curvature)` readout and
//!   stay ledger-only.
//! - **Dim, not hide (r2 discord render):** while a filter is active,
//!   non-matching arcs / markers dim to `#5C5C5C` — never hidden.
//! - **Sharp grammar (P0.1):** 0px corners, monochrome inks; `#c40606` never
//!   fires (no critical net state in this feature).

mod bands;

#[cfg(test)]
mod tests;

use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::SocketState;

use crate::{
    theme,
    widgets::{
        global_network::{chrome, label_node, map_2d, GlobalNetworkState, LOCAL, UNRESOLVED},
        processes,
    },
};

/// Graticule step in degrees for meridians *and* parallels (task spec).
pub const GRATICULE_STEP: f32 = 30.0;
/// Sample step along each graticule line (degrees).
pub const GRATICULE_SAMPLE: f32 = 3.0;
/// Rim inset from the lens body half-min-side (px).
pub const RIM_PAD: f32 = 14.0;
/// Yaw degrees per pixel of horizontal drag.
pub const YAW_PER_PX: f32 = 0.3;
/// Radial-bow fraction of the chord length, clamped to the band (px).
pub const BOW_FRAC: f32 = 0.25;
pub const BOW_MIN: f32 = 8.0;
pub const BOW_MAX: f32 = 48.0;
/// Far-side readout caption (r2 verbatim).
pub const FAR_SIDE_CAP: &str = "FAR SIDE (hidden by curvature):";
/// Far-side readout anchor: fraction of the lens body height above its
/// bottom edge (the r2 lower-right quadrant; keeps the text off the limb).
pub const FAR_SIDE_LOW_FRAC: f32 = 0.18;
/// Legend tail (r2 grammar).
pub const LEGEND_TAIL: &str = "· hidden far-side endpoints stay in the ledger";

/// The globe view: yaw / pitch (degrees) off the design-home center. The
/// drag handler accumulates into it; [`GlobeView::center`] is the projection
/// center after clamping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobeView {
    /// Horizontal rotation about the globe axis (degrees).
    pub yaw: f32,
    /// Vertical tilt (degrees), clamped so the center stays on the sphere.
    pub pitch: f32,
}

impl Default for GlobeView {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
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
    /// Build over a body rect + view.
    pub fn new(body: Rect, view: GlobeView) -> Self {
        let radius = (body.width().min(body.height()) / 2.0 - RIM_PAD).max(8.0);
        Self {
            body,
            view,
            radius,
            at: body.center(),
        }
    }

    /// `cos` of the great-circle angle between the view center and
    /// `(lon, lat)` — `> 0` marks the near side.
    fn cos_c(&self, lon: f32, lat: f32) -> f32 {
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

/// One drawable near-side arc: the row's country + marker point + crispness.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobeArc {
    /// Country label of the arc's remote endpoint.
    pub cc: String,
    /// Marker point (centroid + same-country fan-out).
    pub at: Pos2,
    /// Crisp (`true`) vs dimmed (`false`) ink under the active filter.
    pub crisp: bool,
}

/// The globe arc plan: near-side arcs + the far-side hidden tally.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlobeArcPlan {
    /// Near-side arcs (home → endpoint, radial bow).
    pub near: Vec<GlobeArc>,
    /// Far-side EST rows per country, count-desc (the `FAR SIDE` readout).
    pub far: Vec<(String, usize)>,
}

/// Split the EST rows with a resolvable country into near-side arcs and the
/// far-side hidden tally (the r2 `FAR SIDE` readout source; same fan-out and
/// dim-not-hide grammar as the 2D map).
pub fn arc_plan(state: &GlobalNetworkState, ortho: &Ortho) -> GlobeArcPlan {
    let mut plan = GlobeArcPlan::default();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for row in state.rows() {
        if row.row.state != SocketState::Established {
            continue;
        }
        if row.cc == LOCAL || row.cc == UNRESOLVED {
            continue;
        }
        let Some((lat, lon)) = map_2d::centroid(&row.cc) else {
            continue;
        };
        let crisp = !state.filters().is_active() || state.filters().matches(row);
        match ortho.project(lon, lat) {
            Some(base) => {
                let ordinal = bump(&mut seen, row.cc.as_str());
                plan.near.push(GlobeArc {
                    cc: row.cc.clone(),
                    at: fan(base, ordinal),
                    crisp,
                });
            }
            None => bump_tally(&mut plan.far, row.cc.clone()),
        }
    }
    plan.far.sort_by_key(|c| std::cmp::Reverse(c.1));
    plan
}

/// Same-country fan-out ordinal (first-appearance tiebreak, map_2d grammar).
fn bump<'a>(seen: &mut Vec<(&'a str, usize)>, cc: &'a str) -> usize {
    match seen.iter().position(|(c, _)| *c == cc) {
        Some(p) => {
            seen[p].1 += 1;
            seen[p].1
        }
        None => {
            seen.push((cc, 1));
            1
        }
    }
}

/// Same-country fan-out for the globe: a wider deterministic spiral than the
/// 2D map's (the disc compresses same-country endpoints together — the tight
/// 2D ring would park the cc label on a sibling ring).
fn fan(base: Pos2, ordinal: usize) -> Pos2 {
    if ordinal <= 1 {
        return base;
    }
    let k = ordinal as f32;
    let angle = k * 2.4;
    base + Vec2::new(angle.cos(), angle.sin()) * (6.0 + 5.0 * k)
}

/// Count one far-side row per country.
fn bump_tally(counts: &mut Vec<(String, usize)>, cc: String) {
    match counts.iter_mut().find(|(c, _)| *c == cc) {
        Some((_, n)) => *n += 1,
        None => counts.push((cc, 1)),
    }
}

/// The radial-bow control point: the chord midpoint pushed **perpendicular**
/// to the chord, on the upward side by default and on the side farther from
/// the disc center on a tie (the outward "radial" flavor). PA5 GN-3: the old
/// outward-radial push put the control point collinear with the chord
/// whenever home sat at the disc center — every arc drew as a straight straw
/// the `radial-bow arc` legend then promised a curve against.
pub fn radial_bow(center: Pos2, p0: Pos2, p1: Pos2) -> Pos2 {
    let mid = (p0.to_vec2() + p1.to_vec2()) / 2.0;
    let d = p1.to_vec2() - p0.to_vec2();
    let mut perp = Vec2::new(-d.y, d.x) / d.length().max(1.0);
    if perp.y > 0.0 {
        perp = -perp;
    }
    // Tie (home at the disc center): keep the upward sweep.
    let away = center.to_vec2();
    let outward = (mid + perp - away).length() >= (mid - perp - away).length();
    let perp = if outward { perp } else { -perp };
    let bow = (d.length() * BOW_FRAC).clamp(BOW_MIN, BOW_MAX);
    let off = mid + perp * bow;
    Pos2::new(off.x, off.y)
}

/// Tessellate one home→target arc (quadratic via the shared cubic bezier
/// seam with coincident controls).
pub fn arc_points(ortho: &Ortho, home: Pos2, target: Pos2) -> Vec<Pos2> {
    let c = radial_bow(ortho.at, home, target);
    map_2d::bezier_points(home, c, c, target)
}

/// The lens-frame meta (r2 grammar): the live view center.
pub fn globe_meta(view: &GlobeView) -> String {
    let (lat, lon) = view.center();
    let lon = wrap180(lon);
    format!(
        "centered on {:.1}°{} {:.1}°{}",
        lat.abs(),
        if lat >= 0.0 { "N" } else { "S" },
        lon.abs(),
        if lon >= 0.0 { "E" } else { "W" },
    )
}

/// Renders the whole left lens column in globe mode: the reserved GN3 frame,
/// the orthographic body (graticule → rim → arcs → markers → home), the
/// far-side readout, the tally band and the globe legend. Dragging the body
/// rotates yaw/pitch on the shared state.
pub fn paint_lens(ui: &mut egui::Ui, rect: Rect, state: &mut GlobalNetworkState) {
    chrome::paint_lens_frame(ui, rect, state);
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y + chrome::CAP_H + 1.0),
        Pos2::new(
            rect.max.x - 1.0,
            (rect.max.y - map_2d::TALLY_H - map_2d::LEGEND_H - 2.0 * map_2d::BAND_GAP)
                .max(rect.min.y + chrome::CAP_H),
        ),
    );
    apply_drag(ui, state, body);
    if body.width() > 40.0 && body.height() > 40.0 {
        let ortho = Ortho::new(body, *state.globe());
        let plan = arc_plan(state, &ortho);
        paint_globe(ui, &ortho, &plan, state.host());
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

/// Drag-to-rotate: while the body is dragged the pointer delta feeds the
/// view (the previous position lives in egui memory; hover never rotates).
fn apply_drag(ui: &mut egui::Ui, state: &mut GlobalNetworkState, body: Rect) {
    let resp = ui.allocate_rect(body, Sense::drag());
    let id = Id::unique("globe_3d_drag_pos");
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let prev = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(id));
            ui.ctx().data_mut(|d| d.insert_temp(id, pos));
            if let Some(prev) = prev {
                state.globe_mut().apply_drag(pos - prev);
            }
        }
    } else {
        ui.ctx().data_mut(|d| {
            d.remove::<Pos2>(id);
        });
    }
}

/// The globe body: rim + graticule → radial-bow arcs → ringed markers → the
/// home marker on top (same ink grammar as the 2D map).
fn paint_globe(ui: &mut egui::Ui, ortho: &Ortho, plan: &GlobeArcPlan, host: &str) {
    let painter = ui.painter();
    painter.circle_stroke(
        ortho.at,
        ortho.radius,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    for line in graticule(ortho) {
        // PA5 GN-2: one ink tier up — at `#2B2B2B` the wireframe vanished
        // and the lens read as an empty circle; the disc already fills ~94%
        // of the lens body height, so the dead-margin read was faintness.
        let ink = if line.equator {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        painter.add(egui::epaint::PathShape::line(
            line.points,
            Stroke::new(1.0, ink),
        ));
    }
    let home = ortho
        .project(map_2d::HOME_LON, map_2d::HOME_LAT)
        .unwrap_or(ortho.at);
    for arc in &plan.near {
        let ink = if arc.crisp {
            theme::PRIMARY
        } else {
            theme::INK_DIM
        };
        painter.add(egui::epaint::PathShape::line(
            arc_points(ortho, home, arc.at),
            Stroke::new(1.0, ink),
        ));
    }
    // PA5 GN-1: markers + the home caption seed the placement set, then each
    // cc label takes the first slot that clears it (cluster spread).
    let home_caption = format!("HOME · {host}");
    let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), &home_caption);
    let mut placed: Vec<Rect> = plan.near.iter().map(|a| map_2d::marker_box(a.at)).collect();
    placed.push(Rect::from_center_size(home, Vec2::splat(24.0)));
    placed.push(Rect::from_min_size(
        Pos2::new(home.x - cap_w / 2.0, home.y + 11.0),
        Vec2::new(cap_w, 10.0),
    ));
    let mut labelled: Vec<&str> = Vec::new();
    for arc in &plan.near {
        let ink = if arc.crisp {
            theme::PRIMARY
        } else {
            theme::INK_DIM
        };
        {
            let painter = ui.painter();
            painter.circle_stroke(arc.at, 3.0, Stroke::new(1.0, ink));
            painter.circle_filled(arc.at, 1.2, ink);
        }
        if !labelled.contains(&arc.cc.as_str())
            && map_2d::place_cc_label(ui, ortho.body, arc.at, &arc.cc, ink, &mut placed)
        {
            labelled.push(&arc.cc);
        }
    }
    paint_home_marker(ui.painter(), ui.ctx(), home, host);
}

/// The globe home marker: ringed dot + crosshair ticks + the `HOME · <host>`
/// caption centered *below* the marker — the r2 3D grammar (the 2D map's
/// left-anchored caption would collide with the near-home endpoint labels).
fn paint_home_marker(painter: &egui::Painter, ctx: &egui::Context, at: Pos2, host: &str) {
    painter.circle_stroke(at, 5.0, Stroke::new(1.2, theme::PRIMARY));
    painter.circle_filled(at, 1.5, theme::PRIMARY);
    for dir in [
        Vec2::new(0.0, -1.0),
        Vec2::new(0.0, 1.0),
        Vec2::new(-1.0, 0.0),
        Vec2::new(1.0, 0.0),
    ] {
        painter.line_segment(
            [at + dir * 7.0, at + dir * 11.0],
            Stroke::new(1.0, theme::PRIMARY),
        );
    }
    let caption = format!("HOME · {host}");
    label_node(ctx, &caption);
    painter.text(
        Pos2::new(at.x, at.y + 16.0),
        Align2::CENTER_CENTER,
        &caption,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}
