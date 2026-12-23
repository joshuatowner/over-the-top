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
//! - **Dim, not hide (r2 discord render):** while a filter is active,
//!   non-matching arcs / markers dim to `#5C5C5C` — never hidden.
//! - **GEO-OFFLINE (E15 §3.4):** continent geometry + arcs hide behind the
//!   centered one-click install stack (PA10 [`crate::widgets::geo_install`]);
//!   the tally band keeps honest counts.
//! - **Sharp grammar (P0.1):** 0px corners, 1px frames, monochrome inks;
//!   `#c40606` never fires (no critical net state in this feature).
//!
//! Projection: true plate carrée over the frame body — longitude linear over
//! −180..180, latitude linear over a +78..−58 crop (the r2 sheet's framing;
//! the high Arctic / Antarctica fall outside the lens). The home marker sits
//! at the r2 design home (40.7°N 74°W): v1 has no home geolocation (LOCAL
//! rows reveal nothing), so the constant is the documented design default.

pub(crate) mod bands;
pub mod mask;

#[cfg(test)]
mod tests;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use ott_core::{GeoStatus, SocketState};

use crate::{
    theme,
    widgets::{
        global_network::{chrome, label_node, GlobalNetworkState, LOCAL, UNRESOLVED},
        processes,
    },
};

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
/// Arc bow fraction of the home→target distance (clamped below).
pub const BOW_FRAC: f32 = 0.2;
/// Arc bow clamp (px).
pub const BOW_MIN: f32 = 10.0;
pub const BOW_MAX: f32 = 80.0;
/// Bezier tessellation segment count.
pub const BEZIER_STEPS: usize = 24;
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
/// lat [`LAT_TOP`]..[`LAT_BOT`] → height). Points outside the latitude crop
/// project to [`None`] (the r2 sheet's framing).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    /// The map body rect (frame interior below the caption hairline).
    pub body: Rect,
}

impl Projection {
    /// Build over a body rect.
    pub fn new(body: Rect) -> Self {
        Self { body }
    }

    /// Project `(lon, lat)` to a body point, or `None` outside the crop.
    pub fn project(&self, lon: f32, lat: f32) -> Option<Pos2> {
        if lat > LAT_TOP || lat < LAT_BOT {
            return None;
        }
        let x = self.body.min.x + (lon + 180.0) / 360.0 * self.body.width();
        let y = self.body.min.y + (LAT_TOP - lat) / (LAT_TOP - LAT_BOT) * self.body.height();
        Some(Pos2::new(x, y))
    }
}

/// One drawable arc: the ledger row's country + its (jittered) marker point
/// + whether it keeps crisp ink under the active filter (dim-not-hide).
#[derive(Debug, Clone, PartialEq)]
pub struct ArcPlan {
    /// Country label of the arc's remote endpoint.
    pub cc: String,
    /// Marker point (centroid + same-country jitter).
    pub at: Pos2,
    /// Crisp (`true`) vs dimmed (`false`) ink under the active filter.
    pub crisp: bool,
}

/// The arc plan: one entry per ESTABLISHED row with a resolvable, plottable
/// country (LOCAL / unresolved / listener / centroid-less rows stay
/// ledger-only). Same-country rows fan out on a small jitter ring so
/// overlapping endpoints (US ×3, JP ×2) stay visible.
pub fn arc_plan(state: &GlobalNetworkState, proj: Projection) -> Vec<ArcPlan> {
    let mut out = Vec::new();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for row in state.rows() {
        if row.row.state != SocketState::Established {
            continue;
        }
        if row.cc == LOCAL || row.cc == UNRESOLVED {
            continue;
        }
        let Some((lat, lon)) = centroid(&row.cc) else {
            continue;
        };
        let Some(base) = proj.project(lon, lat) else {
            continue;
        };
        let ordinal = match seen.iter().position(|(c, _)| *c == row.cc.as_str()) {
            Some(p) => {
                seen[p].1 += 1;
                seen[p].1
            }
            None => {
                seen.push((row.cc.as_str(), 1));
                1
            }
        };
        let crisp = !state.filters().is_active() || state.filters().matches(row);
        out.push(ArcPlan {
            cc: row.cc.clone(),
            at: jitter(base, ordinal),
            crisp,
        });
    }
    out
}

/// Same-country fan-out: the first row sits on the centroid; later rows walk
/// a deterministic spiral ring (no random, no per-frame flicker). The ring
/// radius stays clear of the 6px marker diameter + cc label so the r2 sheet's
/// dense clusters (US ×3 beside home, JP ×2) never collide (GN7).
fn jitter(base: Pos2, ordinal: usize) -> Pos2 {
    if ordinal <= 1 {
        return base;
    }
    let k = ordinal as f32;
    let angle = k * 2.4;
    base + Vec2::new(angle.cos(), angle.sin()) * (6.0 + 4.5 * k)
}

/// PA5 GN-1 cluster spread: the label anchor slots tried in order from the
/// marker centre (right, left, above, below). The first slot whose text box
/// clears every placed box wins — dense clusters (GB/DE/FR/NL/IE) stop
/// colliding without a merged badge. Deterministic: no random, no flicker.
fn label_slots() -> [(f32, f32, Align2); 4] {
    [
        (6.0, 1.0, Align2::LEFT_CENTER),
        (-6.0, 1.0, Align2::RIGHT_CENTER),
        (0.0, -9.0, Align2::CENTER_CENTER),
        (0.0, 11.0, Align2::CENTER_CENTER),
    ]
}

/// Paint one cc label at the first slot that clears every box in `placed`
/// and stays inside `body`; `true` when the label landed (the caller marks
/// the cc labelled — a label that clears nothing stays ledger-only).
#[allow(clippy::too_many_arguments)]
pub fn place_cc_label(
    ui: &mut egui::Ui,
    body: Rect,
    at: Pos2,
    cc: &str,
    ink: Color32,
    placed: &mut Vec<Rect>,
) -> bool {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let font = theme::exo(theme::MICRO_SIZE);
    let w = processes::measure(ctx, font.clone(), cc);
    let h = 10.0;
    for &(dx, dy, align) in &label_slots() {
        let anchor = Pos2::new(at.x + dx, at.y + dy);
        let min = match align {
            Align2::LEFT_CENTER => Pos2::new(anchor.x, anchor.y - h / 2.0),
            Align2::RIGHT_CENTER => Pos2::new(anchor.x - w, anchor.y - h / 2.0),
            _ => Pos2::new(anchor.x - w / 2.0, anchor.y - h / 2.0),
        };
        let box_r = Rect::from_min_size(min, Vec2::new(w, h));
        let inside = box_r.min.x >= body.min.x + 2.0
            && box_r.max.x <= body.max.x - 2.0
            && box_r.min.y >= body.min.y + 2.0
            && box_r.max.y <= body.max.y - 2.0;
        if !inside || placed.iter().any(|p| p.intersects(box_r)) {
            continue;
        }
        label_node(ctx, cc);
        painter.text(anchor, align, cc, font, ink);
        placed.push(box_r);
        return true;
    }
    false
}

/// The marker exclusion box: ring + fill footprint a cc label must clear.
pub fn marker_box(at: Pos2) -> Rect {
    Rect::from_center_size(at, Vec2::splat(9.0))
}

/// Cubic-bezier control points for a home→target arc, bowing away from the
/// chord on the upper side (the r2 arcs' great-circle-like sweep; a target
/// straight down bows east). Pure seam for the painter + the tests.
pub fn bow_controls(p0: Pos2, p1: Pos2) -> (Pos2, Pos2) {
    let d = p1 - p0;
    let dist = d.length().max(1.0);
    let mut perp = Vec2::new(-d.y, d.x) / dist;
    let alt = -perp;
    if alt.y < perp.y || (alt.y == perp.y && alt.x > perp.x) {
        perp = alt;
    }
    let off = perp * (dist * BOW_FRAC).clamp(BOW_MIN, BOW_MAX);
    (p0 + d / 3.0 + off, p0 + d * (2.0 / 3.0) + off)
}

/// Tessellate a cubic bezier into a polyline (the `PathShape::line` house
/// idiom; `BEZIER_STEPS` segments).
pub fn bezier_points(p0: Pos2, c0: Pos2, c1: Pos2, p1: Pos2) -> Vec<Pos2> {
    (0..=BEZIER_STEPS)
        .map(|i| {
            let t = i as f32 / BEZIER_STEPS as f32;
            let u = 1.0 - t;
            let v = p0.to_vec2() * (u * u * u)
                + c0.to_vec2() * (3.0 * u * u * t)
                + c1.to_vec2() * (3.0 * u * t * t)
                + p1.to_vec2() * (t * t * t);
            Pos2::new(v.x, v.y)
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

/// Renders the whole left lens column: the reserved GN3 frame (caption +
/// hairline), the map body inside it, the `REMOTE COUNTRIES` tally band and
/// the ledger-only legend pinned to the column bottom. The GEO-OFFLINE
/// empty state routes through [`crate::widgets::geo_install`] (PA10): the
/// returned action fires when the `[DOWNLOAD GEOIP DB]` button was clicked.
pub fn paint_lens(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &GlobalNetworkState,
    geo: &crate::widgets::geo_install::GeoDbView,
) -> Option<crate::widgets::geo_install::GeoAction> {
    chrome::paint_lens_frame(ui, rect, state);
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y + chrome::CAP_H + 1.0),
        Pos2::new(
            rect.max.x - 1.0,
            (rect.max.y - TALLY_H - LEGEND_H - 2.0 * BAND_GAP).max(rect.min.y + chrome::CAP_H),
        ),
    );
    let mut action = None;
    if body.width() > 40.0 && body.height() > 40.0 {
        let proj = Projection::new(body);
        match state.geo() {
            GeoStatus::Loaded { .. } => paint_world(ui, &proj, state),
            _ => {
                action = crate::widgets::geo_install::paint_lens_offline(ui, body, geo);
            }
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

/// The world body: faint graticule → dot-matrix continents → bezier arcs →
/// ringed markers → the home marker on top.
fn paint_world(ui: &mut egui::Ui, proj: &Projection, state: &GlobalNetworkState) {
    let painter = ui.painter();
    paint_graticule(painter, proj);
    // Square dot pitch: the row count is derived from the column pitch so
    // the matrix keeps the r2 pattern's uniform ~7px rhythm (the 3° mask
    // rows resample onto the finer latitude band).
    let pitch = proj.body.width() / mask::COLS as f32;
    let rows = ((proj.body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (LAT_TOP - LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / 3.0) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if let Some(p) = proj.project(-180.0 + (col as f32 + 0.5) * 3.0, lat) {
                if mask::is_land(col, mrow) {
                    painter.circle_filled(p, DOT_R, theme::INK_DIM);
                }
            }
        }
    }
    let plan = arc_plan(state, *proj);
    let home = proj
        .project(HOME_LON, HOME_LAT)
        .unwrap_or_else(|| proj.body.center());
    for arc in &plan {
        let (c0, c1) = bow_controls(home, arc.at);
        let ink = if arc.crisp {
            theme::PRIMARY
        } else {
            theme::INK_DIM
        };
        painter.add(egui::epaint::PathShape::line(
            bezier_points(home, c0, c1, arc.at),
            Stroke::new(1.0, ink),
        ));
    }
    // PA5 GN-1: markers + the home caption seed the placement set, then each
    // cc label takes the first slot that clears it (cluster spread).
    let home_caption = format!("HOME · {}", state.host());
    let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), &home_caption);
    let mut placed: Vec<Rect> = plan
        .iter()
        .map(|a| marker_box(a.at))
        .chain(std::iter::once(Rect::from_center_size(
            home,
            Vec2::splat(24.0),
        )))
        .chain(std::iter::once(Rect::from_min_size(
            Pos2::new(home.x - 9.0 - cap_w, home.y + 21.0),
            Vec2::new(cap_w, 10.0),
        )))
        .collect();
    let mut labelled: Vec<&str> = Vec::new();
    for arc in &plan {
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
            && place_cc_label(ui, proj.body, arc.at, &arc.cc, ink, &mut placed)
        {
            labelled.push(&arc.cc);
        }
    }
    paint_home_marker(ui.painter(), ui.ctx(), home, state.host());
}

/// The faint graticule: meridians every 30°, parallels every 20°; the
/// equator steps up one ink tier (the r2 grid).
fn paint_graticule(painter: &egui::Painter, proj: &Projection) {
    let grid = Stroke::new(1.0, theme::GUIDE_TERTIARY);
    for lon in (-180..=180).step_by(30) {
        let x = proj.body.min.x + (lon as f32 + 180.0) / 360.0 * proj.body.width();
        painter.line_segment(
            [Pos2::new(x, proj.body.min.y), Pos2::new(x, proj.body.max.y)],
            grid,
        );
    }
    for lat in (-60..=80).step_by(20) {
        let y = proj.body.min.y + (LAT_TOP - lat as f32) / (LAT_TOP - LAT_BOT) * proj.body.height();
        let ink = if lat == 0 {
            theme::GUIDE_SECONDARY
        } else {
            theme::GUIDE_TERTIARY
        };
        painter.line_segment(
            [Pos2::new(proj.body.min.x, y), Pos2::new(proj.body.max.x, y)],
            Stroke::new(1.0, ink),
        );
    }
}

/// The home marker: ringed dot + crosshair ticks + the `HOME · <host>`
/// caption (the r2 home grammar; never dimmed — it is the arc origin). The
/// globe lens carries its own below-marker caption variant (GN5).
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
    // Below the fan-out ring (the r2 home grammar): at the old +12px offset
    // the caption band cut straight through the US ×3 jitter cluster beside
    // home (GN7 overlap fix).
    painter.text(
        Pos2::new(at.x - 9.0, at.y + 26.0),
        Align2::RIGHT_CENTER,
        &caption,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}
