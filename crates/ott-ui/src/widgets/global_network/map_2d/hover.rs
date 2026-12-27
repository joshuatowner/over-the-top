//! QW5d: the 2D lens's pure pointer-hit seam — nearest-target selection
//! over the arc plan's endpoint dots and bezier arcs, the tooltip readout
//! grammar (`CC` / row count / `PROC` · `IP:port`) and the remote-address
//! summary the plan carries. Split out of [`super`] for the line budget;
//! every seam here is pure (no ui, no state) so the painters stay thin and
//! the hit contract stays unit-testable.

use eframe::egui::{Pos2, Rect};
use ott_core::SocketRow;

use super::{bezier_points, bow_controls_fit, ArcPlan};

/// Endpoint-dot hit radius (px): the 3.0 ring + 0.5 stroke + a pointer
/// comfort margin — a graze on the ring still locks the target.
pub const DOT_HIT_R: f32 = 6.0;
/// Arc-polyline hit tolerance (px): the 1.0 stroke half-width + margin —
/// the pointer has to actually ride the sweep, never the empty map beside it.
pub const ARC_HIT_R: f32 = 4.0;

/// The hovered target: one arc-plan entry. [`Hit::Dot`] is an endpoint-dot
/// hit, [`Hit::Arc`] a polyline hit — both address the same row, so the
/// painter highlights the arc **and** its marker together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Endpoint dot — the plan index.
    Dot(usize),
    /// Arc polyline — the plan index.
    Arc(usize),
}

impl Hit {
    /// The addressed arc-plan index (both kinds share one row target).
    pub fn index(self) -> usize {
        match self {
            Hit::Dot(i) | Hit::Arc(i) => i,
        }
    }
}

/// QW5d nearest-target selection: the pointer inside `body` locks the
/// nearest endpoint dot within [`DOT_HIT_R`], else the nearest arc polyline
/// within [`ARC_HIT_R`]. The dot is the sharper target — it wins even when
/// an arc sweep passes through the same point. Ties keep the first plan
/// entry (deterministic: no flicker under a steady pointer). `None` = the
/// pointer is off the lens or over empty map.
pub fn hit_test(pointer: Pos2, plan: &[ArcPlan], home: Pos2, body: Rect) -> Option<Hit> {
    if !body.contains(pointer) {
        return None;
    }
    if let Some(i) = nearest_dot(pointer, plan) {
        return Some(Hit::Dot(i));
    }
    nearest_arc(pointer, plan, home, body).map(Hit::Arc)
}

/// The nearest endpoint dot within [`DOT_HIT_R`], ties → first entry.
fn nearest_dot(pointer: Pos2, plan: &[ArcPlan]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, arc) in plan.iter().enumerate() {
        let d = (pointer - arc.at).length();
        if d <= DOT_HIT_R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// The nearest arc polyline within [`ARC_HIT_R`], ties → first entry. The
/// polyline is the painter's exact tessellation (same fitted bow), so the
/// hit region rides the drawn sweep pixel-for-pixel.
fn nearest_arc(pointer: Pos2, plan: &[ArcPlan], home: Pos2, body: Rect) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, arc) in plan.iter().enumerate() {
        let (c0, c1) = bow_controls_fit(home, arc.at, body);
        let d = poly_dist(pointer, &bezier_points(home, c0, c1, arc.at));
        if d <= ARC_HIT_R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Point-to-segment distance (the projection clamps to the segment).
fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}

/// Point-to-polyline distance (min over the segments). The globe lens's hit
/// seam (QW6c) rides the same distance grammar over its great-circle runs.
pub(crate) fn poly_dist(p: Pos2, pts: &[Pos2]) -> f32 {
    pts.windows(2)
        .map(|w| seg_dist(p, w[0], w[1]))
        .fold(f32::MAX, f32::min)
}

/// The remote-endpoint summary for one row (the ledger's `REMOTE ADDR :
/// PORT` grammar: `ip:port`, degrading to the local endpoint when the
/// kernel table carries no remote — never a fabricated address).
pub fn remote_summary(row: &SocketRow) -> String {
    match (row.raddr, row.rport) {
        (Some(ip), Some(port)) => format!("{ip}:{port}"),
        _ => format!("{}:{}", row.laddr, row.lport),
    }
}

/// The tooltip's bright place line (T6b): the city-qualified `city, cc`
/// (`Mountain View, US`) when the City DB resolved one, else the bare cc.
pub fn place_label(cc: &str, city: Option<&str>) -> String {
    match city.filter(|c| !c.is_empty()) {
        Some(city) => format!("{city}, {cc}"),
        None => cc.to_owned(),
    }
}

/// The shared sharp-tooltip readout grammar (QW5d): the bright place line
/// (`CC` or T6b's `city, CC`) over the dim `{n} ROW[S] · {PROC} · {IP:port}`
/// meta line — the endpoint's place, its country's plotted row count and the
/// hovered row's process + remote endpoint. Both lenses (the 2D map + the
/// QW6c globe) ride this one source.
pub fn tooltip_for(place: &str, n: usize, proc: &str, remote: &str) -> Vec<String> {
    vec![
        place.to_owned(),
        format!(
            "{} ROW{} · {} · {}",
            n,
            if n == 1 { "" } else { "S" },
            proc,
            remote
        ),
    ]
}

/// The hover tooltip readout for one plan entry: the country's plotted row
/// count over the hovered row's process + remote endpoint; the bright line
/// rides the T6b place label (city-qualified when the City DB resolved one).
pub fn tooltip_lines(plan: &[ArcPlan], idx: usize) -> Vec<String> {
    let arc = &plan[idx];
    let n = plan.iter().filter(|a| a.cc == arc.cc).count();
    tooltip_for(
        &place_label(&arc.cc, arc.city.as_deref()),
        n,
        &arc.proc,
        &arc.remote,
    )
}
