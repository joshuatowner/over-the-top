//! QW6c: the globe lens's pure pointer-hit seam — nearest-target selection
//! over the arc plan's endpoint markers and great-circle sweeps, riding the
//! 2D map's hit grammar ([`super::..map_2d::hover`]: the 6px dot / 4px arc
//! tolerances, the polyline distance, the tooltip readout). Split out of
//! [`super`] like the map's seam: every function here is pure (no ui, no
//! state) so the painter stays thin and the hit contract stays unit-testable.
//!
//! The arc probe recomputes [`super::arcs::great_circle_runs`] — the exact
//! elevated tessellation the painter draws — so the hit region rides the
//! lifted sweep pixel-for-pixel (arch included); a stretch behind the opaque
//! disc has no run and can never hit.

use eframe::egui::Pos2;

use crate::widgets::global_network::map_2d::hover::{poly_dist, ARC_HIT_R, DOT_HIT_R};

use super::{arcs, GlobeArcPlan, Ortho};

/// The hovered target: one arc-plan entry. [`Hit::Dot`] is an endpoint-marker
/// hit, [`Hit::Arc`] a great-circle sweep hit — both address the same row, so
/// the painter highlights the arc **and** its marker together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Endpoint marker — the plan index.
    Dot(usize),
    /// Great-circle sweep — the plan index.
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

/// QW6c nearest-target selection: the pointer inside the lens body locks the
/// nearest endpoint marker within [`DOT_HIT_R`], else the nearest great-circle
/// sweep within [`ARC_HIT_R`]. The marker is the sharper target — it wins even
/// when an arc sweep passes through the same point (every sweep lands exactly
/// on its marker). Ties keep the first plan entry (deterministic: no flicker
/// under a steady pointer). `None` = the pointer is off the lens or over the
/// empty disc / the hidden far side.
pub fn hit_test(
    pointer: Pos2,
    ortho: &Ortho,
    plan: &GlobeArcPlan,
    home_geo: (f32, f32),
) -> Option<Hit> {
    hit_test_inner(pointer, ortho, plan, home_geo, None)
}

/// AB2 bundled-trunk hit variant: `drawn[i]` (plan.near-aligned) gates the
/// great-circle sweep candidates to the entries whose sweep the painter
/// actually draws — a tight cluster's single trunk lands on its hub only, so
/// the hit region rides the drawn sweep pixel-for-pixel and a phantom member
/// sweep never lights. Endpoint markers stay ungated: every near-side marker
/// paints (ring or micro-pinpoint).
pub fn hit_test_drawn(
    pointer: Pos2,
    ortho: &Ortho,
    plan: &GlobeArcPlan,
    home_geo: (f32, f32),
    drawn: &[bool],
) -> Option<Hit> {
    hit_test_inner(pointer, ortho, plan, home_geo, Some(drawn))
}

fn hit_test_inner(
    pointer: Pos2,
    ortho: &Ortho,
    plan: &GlobeArcPlan,
    home_geo: (f32, f32),
    drawn: Option<&[bool]>,
) -> Option<Hit> {
    if !ortho.body.contains(pointer) {
        return None;
    }
    if let Some(i) = nearest_dot(pointer, plan) {
        return Some(Hit::Dot(i));
    }
    nearest_arc(pointer, ortho, plan, home_geo, drawn).map(Hit::Arc)
}

/// The nearest endpoint marker within [`DOT_HIT_R`], ties → first entry.
fn nearest_dot(pointer: Pos2, plan: &GlobeArcPlan) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, arc) in plan.near.iter().enumerate() {
        let d = (pointer - arc.at).length();
        if d <= DOT_HIT_R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// The nearest great-circle sweep within [`ARC_HIT_R`], ties → first entry.
/// The polyline is the painter's exact tessellation (same slerp sampling), so
/// the hit region rides the drawn sweep pixel-for-pixel. `drawn` (near-aligned,
/// AB2) drops the undrawn entries — a tight cluster's bundled trunk leaves
/// its member sweeps undrawn, so they leave the candidates too.
fn nearest_arc(
    pointer: Pos2,
    ortho: &Ortho,
    plan: &GlobeArcPlan,
    home_geo: (f32, f32),
    drawn: Option<&[bool]>,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, arc) in plan.near.iter().enumerate() {
        if drawn.is_some_and(|d| !d[i]) {
            continue;
        }
        let d = arcs::great_circle_runs(ortho, home_geo, arc.to)
            .iter()
            .map(|run| poly_dist(pointer, run))
            .fold(f32::MAX, f32::min);
        if d <= ARC_HIT_R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// The hover tooltip readout for one plan entry (the shared sharp-tooltip
/// grammar's first line rides bright): the T6b place label (`CC` or
/// `city, CC`) carrying the dedup destination's aggregated ` · {n}` count
/// (G1; absent at 1) over the dim `{PROC} · {IP:port}` meta line — the
/// endpoint's place + row count and the representative row's process +
/// remote endpoint.
pub fn tooltip_lines(plan: &GlobeArcPlan, idx: usize) -> Vec<String> {
    let arc = &plan.near[idx];
    let place =
        crate::widgets::global_network::map_2d::hover::place_label(&arc.cc, arc.city.as_deref());
    crate::widgets::global_network::map_2d::hover::tooltip_for(
        &place,
        arc.count,
        &arc.proc,
        &arc.remote,
    )
}
