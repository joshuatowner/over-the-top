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
            clusters, label_node,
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
    // U2: each arc is an elevated great-circle slerp from the home
    // *geography* — the endpoints sit exactly on the sphere surface, the
    // mid-sweep arches above the limb, and a stretch behind the opaque disc
    // splits at the horizon instead of warping across the disc.
    let home_geo = (map_2d::HOME_LAT, map_2d::HOME_LON);
    // G2 fix 1: the home marker is near-side-only — a far-side home projects
    // to `None` and paints nothing (the old `unwrap_or(ortho.at)` ghosted a
    // HOME crosshair at the disc centre whenever the view rotated away).
    let home = ortho.project(map_2d::HOME_LON, map_2d::HOME_LAT);
    // AB2: the complete-linkage proximity grouping over the near-side
    // markers — tight clusters keep their busiest city ringed (the hub), the
    // neighbours drop to micro-pinpoints, and hovering any member lights the
    // whole group and fans the roster tooltip (the 2D map's grammar).
    let markers: Vec<(Pos2, usize)> = plan.near.iter().map(|a| (a.at, a.count)).collect();
    let dense = clusters::group_dense(&markers, clusters::CLUSTER_R);
    // AB2 bundled trunks: exactly one marker per cluster (the hub) draws its
    // HOME→hub great circle; the cluster's other members ride it. The trunk's
    // ink gate ORs the members' filter flags — a cluster is crisp when ANY
    // member matches (the dim-not-hide group OR, the `dest_groups` precedent).
    let drawn: Vec<bool> = (0..plan.near.len()).map(|i| dense.is_hub(i)).collect();
    let mut trunk_crisp = vec![false; dense.cluster_count()];
    for (i, arc) in plan.near.iter().enumerate() {
        if arc.crisp {
            trunk_crisp[dense.cluster(i)] = true;
        }
    }
    // QW6c nearest-target selection: the hovered plan index (the pointer
    // rides [`super::apply_drag`]'s allocation — suppressed mid-drag). `None`
    // = the pointer is off the lens or over the empty disc — nothing lights.
    // AB2: the sweep candidates ride the drawn trunks only (`drawn`).
    let hot = pointer
        .and_then(|p| hover::hit_test_drawn(p, ortho, plan, home_geo, &drawn))
        .map(hover::Hit::index);
    let hot_of = |i: usize| hot.is_some_and(|h| h == i || dense.same_cluster(h, i));
    // G2 fix 2: a far-side destination's great circle still draws its visible
    // near-side stretch — the run wraps from the home up to the horizon limb,
    // so rotating the globe reveals arcs continuing around the back of the
    // sphere to the hidden cities. Only the near-side home anchors the wrap:
    // with the home behind the limb there is no visible start, so no stub
    // draws (fix 1 keeps the disc clean). Far stubs never join the clusters
    // (their landings stay occluded), so they keep drawing per destination.
    if home.is_some() {
        paint_far_stubs(&painter, ortho, home_geo, plan);
    }
    for (i, arc) in plan.near.iter().enumerate() {
        if !drawn[i] {
            continue;
        }
        let (ink, w) = arc_style(trunk_crisp[dense.cluster(i)], hot_of(i));
        for run in arcs::great_circle_runs(ortho, home_geo, arc.to) {
            painter.add(egui::epaint::PathShape::line(run, Stroke::new(w, ink)));
        }
    }
    // PA5 GN-1: markers + the home caption seed the placement set, then each
    // label takes the first slot that clears it (cluster spread). The static
    // globe text is the bare 2-letter country code — AB2's quiet-label
    // budget caps it at [`map_2d::LABEL_BUDGET`] well-spaced codes (the city
    // name rides only the hover tooltip + the ledger's CITY column; painting
    // city names crowds the disc). G2: the home boxes seed the set only while
    // the home marker paints (near side).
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
    let mut labelled: Vec<&str> = Vec::new();
    paint_near_markers(
        ui,
        &painter,
        ortho,
        plan,
        &dense,
        &hot_of,
        &mut placed,
        &mut labelled,
    );
    // G2 fix 1: the home marker (ring + crosshair ticks + caption) paints
    // only on the near side — a far-side home draws nothing at all.
    if let Some(home) = home {
        paint_home_marker(&painter, ui.ctx(), home, host);
    }
    // QW6c: the tooltip rides last — the crisp readout on top of every globe
    // primitive, clamped inside the body (the shared sharp-tooltip grammar).
    // W2: a marker inside a tight cluster fans the multi-city roster;
    // isolated cities keep the single-city readout unchanged.
    if let (Some(idx), Some(p)) = (hot, pointer) {
        viz::paint_tooltip(ui, ortho.body, p, &hover_tooltip(plan, &dense, idx));
    }
}

/// QW6c + W2: the hover tooltip readout for one near-side entry — a tight
/// cluster's marker fans the multi-city roster (`CLUSTER · {n} CITIES` over
/// the members' `{place} · {count}` lines, count-desc), an isolated city
/// keeps the single-city `CC · n` / meta readout unchanged.
fn hover_tooltip(plan: &GlobeArcPlan, dense: &clusters::DenseGroups, idx: usize) -> Vec<String> {
    match dense.cluster_roster(idx) {
        Some(members) => clusters::roster_lines(
            &members
                .iter()
                .map(|&m| {
                    (
                        map_2d::hover::place_label(&plan.near[m].cc, plan.near[m].city.as_deref()),
                        plan.near[m].count,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        None => hover::tooltip_lines(plan, idx),
    }
}

/// PA5 GN-1 + W2: the near-side markers in plan order — the ringed grammar
/// (1px sweep + 1.2px core) for the primaries / isolated cities and the r1.5
/// micro-pinpoint for a tight cluster's neighbours (no competing outer
/// ring), with the QW6c lock ring on the hovered entry. The cc-label pass
/// runs for the primaries only (the micro-pinpoints skip it — the study's
/// honest skip); `placed` / `labelled` carry the cluster-spread placement
/// set the home caption seeds.
#[allow(clippy::too_many_arguments)]
fn paint_near_markers<'a>(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    ortho: &Ortho,
    plan: &'a GlobeArcPlan,
    dense: &clusters::DenseGroups,
    hot_of: &dyn Fn(usize) -> bool,
    placed: &mut Vec<Rect>,
    labelled: &mut Vec<&'a str>,
) {
    for (i, arc) in plan.near.iter().enumerate() {
        let is_hot = hot_of(i);
        if dense.role(i) == clusters::MarkerRole::Micro {
            // W2: the secondary cities' clean micro-pinpoint — a filled
            // dot, no competing outer ring (the study's r1.5 pinpoint).
            painter.circle_filled(
                arc.at,
                clusters::MICRO_R,
                map_2d::micro_ink(arc.crisp, is_hot),
            );
        } else {
            let (ink, _) = arc_style(arc.crisp, is_hot);
            painter.circle_stroke(
                arc.at,
                3.0,
                Stroke::new(if is_hot { 1.6 } else { 1.0 }, ink),
            );
            painter.circle_filled(arc.at, 1.2, ink);
            // W2: only the primaries label — the micro-pinpoints skip the
            // pass (the tally band still carries the cc). AB2: the quiet-label
            // budget caps the disc at [`map_2d::LABEL_BUDGET`] well-spaced
            // codes (the rest skip honestly).
            if labelled.len() < map_2d::LABEL_BUDGET
                && !labelled.contains(&arc.cc.as_str())
                && map_2d::place_cc_label(ui, ortho.body, arc.at, &arc.cc, ink, placed)
            {
                labelled.push(&arc.cc);
            }
        }
        if is_hot {
            // The lock ring: one step outside the marker grammar (the r2
            // sheet's hover vocabulary — a brighter ring, never a fill).
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
    }
}

/// G2 fix 2: the far destinations' wrap-over stubs — each occluded landing's
/// elevated great circle keeps its visible stretch (home → arching over the
/// limb → diving behind the disc), so rotating the globe reveals arcs
/// continuing around the back of the sphere to the hidden cities. The landing
/// itself stays occluded (no marker, no label — the `FAR SIDE` tally + the
/// ledger carry it), and the stub never joins the hover plan, so no hit can
/// mis-index it.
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
