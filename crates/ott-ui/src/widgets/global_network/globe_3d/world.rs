//! The GN5 globe body painter: rim + graticule → country dot surface →
//! great-circle arcs → ringed markers → the home marker, with the QW6c hover
//! layer (nearest-target highlights + the crisp tooltip). Split out of
//! [`super`] for the line budget — [`super::paint_lens`] owns the frame +
//! bands, this module owns everything inside the lens body (the `map_2d`
//! world-painter precedent).

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{
        file_usage::viz,
        global_network::{
            label_node,
            map_2d::{self, arc_style},
            GlobalNetworkState,
        },
        processes,
    },
};

use super::{arcs, graticule, hover, land, GlobeArcPlan, Ortho};

/// The globe body: rim + graticule → country dot surface → great-circle arcs
/// (near-side arcs + the far destinations' limb wrap-over stubs, G2) → ringed
/// markers → the near-side-only home marker on top, with the QW6c hover layer — the
/// pointer locks the nearest endpoint marker / great-circle sweep (the row's
/// arc + marker light up together, hover outranking the filter dim) and the
/// crisp tooltip rides on top, clamped inside the body.
pub(super) fn paint_globe(
    ui: &mut egui::Ui,
    ortho: &Ortho,
    plan: &GlobeArcPlan,
    state: &GlobalNetworkState,
    pointer: Option<Pos2>,
) {
    let host = state.host();
    let geo = state.geo();
    // Owned clone: the globe painter carries the clip and outlives the
    // `&mut ui` hand-off to `place_cc_label` (the ui reference would not).
    let mut painter = ui.painter().clone();
    // QW5b precedent: every globe primitive clips to the lens body, so even a
    // sub-pixel graze at the frame cannot paint outside it.
    painter.set_clip_rect(ortho.body);
    painter.circle_stroke(
        ortho.at,
        ortho.radius,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    for line in graticule(ortho) {
        // PA5 GN-2: one ink tier up — at `#2B2B2B` the wireframe vanished
        // and the lens read as an empty circle.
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
    land::paint_surface(&painter, ortho, geo);
    // QW6b: each arc is a great-circle slerp from the home *geography* —
    // every sample projects inside the disc, and a far-side stretch (hidden
    // home included) splits at the limb instead of warping across the disc.
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    // G2 fix 1: the home marker is near-side-only — a far-side home projects
    // to `None` and paints nothing (the old `unwrap_or(ortho.at)` ghosted a
    // HOME crosshair at the disc centre whenever the view rotated away).
    let home = ortho.project(map_2d::HOME_LON, map_2d::HOME_LAT);
    // QW6c nearest-target selection: the hovered plan index (the pointer
    // rides [`super::apply_drag`]'s allocation — suppressed mid-drag). `None`
    // = the pointer is off the lens or over the empty disc — nothing lights.
    let hot = pointer
        .and_then(|p| hover::hit_test(p, ortho, plan, home_geo))
        .map(hover::Hit::index);
    let hot_of = |i: usize| hot.is_some_and(|h| h == i);
    // G2 fix 2: a far-side destination's great circle still draws its visible
    // near-side stretch — the run wraps from the home up to the horizon limb,
    // so rotating the globe reveals arcs continuing around the back of the
    // sphere to the hidden cities. Only the near-side home anchors the wrap:
    // with the home behind the limb there is no visible start, so no stub
    // draws (fix 1 keeps the disc clean).
    if home.is_some() {
        paint_far_stubs(&painter, ortho, home_geo, plan);
    }
    for (i, arc) in plan.near.iter().enumerate() {
        let (ink, w) = arc_style(arc.crisp, hot_of(i));
        for run in arcs::great_circle_runs(ortho, home_geo, arc.to) {
            painter.add(egui::epaint::PathShape::line(run, Stroke::new(w, ink)));
        }
    }
    // PA5 GN-1: markers + the home caption seed the placement set, then each
    // label takes the first slot that clears it (cluster spread). G1: the
    // label text is the destination's clean city name when the City DB
    // resolved one, else the bare `cc` (Country-only DBs). G2: the home boxes
    // seed the set only while the home marker paints (near side).
    let mut placed: Vec<Rect> = plan.near.iter().map(|a| map_2d::marker_box(a.at)).collect();
    if let Some(home) = home {
        let home_caption = format!("HOME · {host}");
        let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), &home_caption);
        placed.push(Rect::from_center_size(home, Vec2::splat(24.0)));
        placed.push(Rect::from_min_size(
            Pos2::new(home.x - cap_w / 2.0, home.y + 11.0),
            Vec2::new(cap_w, 10.0),
        ));
    }
    let mut labelled: Vec<String> = Vec::new();
    for (i, arc) in plan.near.iter().enumerate() {
        let is_hot = hot_of(i);
        let (ink, _) = arc_style(arc.crisp, is_hot);
        painter.circle_stroke(
            arc.at,
            3.0,
            Stroke::new(if is_hot { 1.6 } else { 1.0 }, ink),
        );
        painter.circle_filled(arc.at, 1.2, ink);
        if is_hot {
            // The lock ring: one step outside the marker grammar (the r2
            // sheet's hover vocabulary — a brighter ring, never a fill).
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
        let label = match arc.city.as_deref().filter(|c| !c.is_empty()) {
            Some(city) => map_2d::city_label(city),
            None => arc.cc.clone(),
        };
        if !labelled.contains(&label)
            && map_2d::place_cc_label(ui, ortho.body, arc.at, &label, ink, &mut placed)
        {
            labelled.push(label);
        }
    }
    // G2 fix 1: the home marker (ring + crosshair ticks + caption) paints
    // only on the near side — a far-side home draws nothing at all.
    if let Some(home) = home {
        paint_home_marker(&painter, ui.ctx(), home, host);
    }
    // QW6c: the tooltip rides last — the crisp readout on top of every globe
    // primitive, clamped inside the body (the shared sharp-tooltip grammar).
    if let (Some(idx), Some(p)) = (hot, pointer) {
        viz::paint_tooltip(ui, ortho.body, p, &hover::tooltip_lines(plan, idx));
    }
}

/// G2 fix 2: the far destinations' wrap-over stubs — each occluded landing's
/// great circle keeps its visible near-side stretch, drawn from the home up to
/// the horizon limb, so rotating the globe reveals arcs continuing around the
/// back of the sphere to the hidden cities. The landing itself stays occluded
/// (no marker, no label — the `FAR SIDE` tally + the ledger carry it), and the
/// stub never joins the hover plan, so no hit can mis-index it.
fn paint_far_stubs(
    painter: &egui::Painter,
    ortho: &Ortho,
    home_geo: (f32, f32),
    plan: &GlobeArcPlan,
) {
    for fa in &plan.far_arcs {
        let (ink, w) = arc_style(fa.crisp, false);
        for run in arcs::great_circle_runs(ortho, home_geo, fa.to) {
            painter.add(egui::epaint::PathShape::line(run, Stroke::new(w, ink)));
        }
    }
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
