//! QW5d: the 2D lens's pure pointer-hit seam — nearest-target selection
//! over the arc plan's endpoint dots and bezier arcs, the tooltip readout
//! grammar (`CC · n` / `PROC` · `IP:port`) and the remote-address summary
//! the plan carries. Split out of [`super`] for the line budget; every seam
//! here is pure (no ui, no state) so the painters stay thin and the hit
//! contract stays unit-testable.

use eframe::egui::Pos2;
use ott_core::SocketRow;

use super::arcs::bow_controls_map;
use super::{bezier_points, ArcPlan, Projection};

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

/// QW5d nearest-target selection: the pointer inside the projection's body
/// locks the nearest endpoint dot within [`DOT_HIT_R`], else the nearest arc
/// polyline within [`ARC_HIT_R`]. The dot is the sharper target — it wins
/// even when an arc sweep passes through the same point. Ties keep the first
/// plan entry (deterministic: no flicker under a steady pointer). `None` =
/// the pointer is off the lens or over empty map. NC1: the arc candidates
/// ride the map-space bow the painter draws under the projection's view, so
/// the hit region stays pixel-locked at every zoom.
pub fn hit_test(pointer: Pos2, plan: &[ArcPlan], home: Pos2, proj: &Projection) -> Option<Hit> {
    hit_test_inner(pointer, plan, home, proj, None)
}

/// AB2 bundled-trunk hit variant: `drawn[i]` (plan-aligned) gates the
/// arc-sweep candidates to the entries whose sweep the painter actually
/// draws — a tight cluster's single trunk lands on its hub only, so the hit
/// region rides the drawn sweep pixel-for-pixel and a phantom member sweep
/// never lights. Endpoint dots stay ungated: every marker paints (ring or
/// micro-pinpoint).
pub fn hit_test_drawn(
    pointer: Pos2,
    plan: &[ArcPlan],
    home: Pos2,
    proj: &Projection,
    drawn: &[bool],
) -> Option<Hit> {
    hit_test_inner(pointer, plan, home, proj, Some(drawn))
}

fn hit_test_inner(
    pointer: Pos2,
    plan: &[ArcPlan],
    home: Pos2,
    proj: &Projection,
    drawn: Option<&[bool]>,
) -> Option<Hit> {
    if !proj.body.contains(pointer) {
        return None;
    }
    if let Some(i) = nearest_dot(pointer, plan) {
        return Some(Hit::Dot(i));
    }
    nearest_arc(pointer, plan, home, proj, drawn).map(Hit::Arc)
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
/// polyline is the painter's exact tessellation (same map-space bow, NC1 —
/// [`bow_controls_map`] under the projection's view), so the hit region
/// rides the drawn sweep pixel-for-pixel at every zoom. `drawn` (plan-aligned,
/// AB2) drops the undrawn entries — a tight cluster's bundled trunk leaves
/// its member sweeps undrawn, so they leave the candidates too.
fn nearest_arc(
    pointer: Pos2,
    plan: &[ArcPlan],
    home: Pos2,
    proj: &Projection,
    drawn: Option<&[bool]>,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, arc) in plan.iter().enumerate() {
        if drawn.is_some_and(|d| !d[i]) {
            continue;
        }
        let (c0, c1) = bow_controls_map(home, arc.at, proj.body, &proj.view);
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

/// The shared sharp-tooltip readout grammar (QW5d + G1): the bright place
/// line — `CC` or T6b's `city, CC` — carrying the aggregated ` · {n}` count
/// when the dedup destination folds more than one row, over the dim
/// `{PROC} · {IP:port}` meta line (the destination's process + remote
/// endpoint). Both lenses (the 2D map + the QW6c globe) ride this one source.
pub fn tooltip_for(place: &str, n: usize, proc: &str, remote: &str) -> Vec<String> {
    let place = if n > 1 {
        format!("{place} · {n}")
    } else {
        place.to_owned()
    };
    vec![place, format!("{proc} · {remote}")]
}

/// The hover tooltip readout for one plan entry (G1): the dedup destination's
/// aggregated count over the representative row's process + remote endpoint;
/// the bright line rides the T6b place label (city-qualified when the City DB
/// resolved one).
pub fn tooltip_lines(plan: &[ArcPlan], idx: usize) -> Vec<String> {
    let arc = &plan[idx];
    tooltip_for(
        &place_label(&arc.cc, arc.city.as_deref()),
        arc.count,
        &arc.proc,
        &arc.remote,
    )
}
