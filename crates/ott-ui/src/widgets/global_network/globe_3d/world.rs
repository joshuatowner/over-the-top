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
            map_2d::{self, arc_style, halo},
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
    // splits at the horizon instead of warping across the disc. NC5: home
    // is the locator-resolved city (design default until it settles) — the
    // same answer the view centers on (`state.globe().home`, kept in sync
    // by `set_home`), so the arc origin and the disc center never diverge.
    let home_geo = state.home_geo();
    // G2 fix 1: the home marker is near-side-only — a far-side home projects
    // to `None` and paints nothing (the old `unwrap_or(ortho.at)` ghosted a
    // HOME crosshair at the disc centre whenever the view rotated away).
    let home = ortho.project(home_geo.1, home_geo.0);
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
    let pointer_hot = pointer
        .and_then(|p| hover::hit_test_drawn(p, ortho, plan, home_geo, &drawn))
        .map(hover::Hit::index);
    // NC9: the ledger's hovered row resolves to its destination's near-side
    // plan entry (the synthetic hover; a far-side destination has no near
    // marker — the `FAR SIDE` readout + ledger carry it, an honest no-op).
    let ledger_hot = map_2d::hover_dest_key(state)
        .and_then(|(cc, city)| plan.near.iter().position(|a| a.cc == cc && a.city == city));
    let hot = pointer_hot.or(ledger_hot);
    let hot_of = |i: usize| hot.is_some_and(|h| h == i || dense.same_cluster(h, i));
    // AB3: the focus gate (multi-city hovers only — an isolated marker keeps
    // the single-target grammar) + the idle weighted-halo entries, riding
    // the 2D map's grammar (one source, `map_2d::halo`).
    let (focus, halo_entries) = halo::focus_and_idle_halos(&dense, hot, |i| plan.near[i].at);
    let floor = focus.is_some();
    halo::paint_idle_halos(&painter, &halo_entries, floor, halo::HALO_SCALE_FULL);
    // G2 fix 2: a far-side destination's great circle still draws its visible
    // near-side stretch — the run wraps from the home up to the horizon limb,
    // so rotating the globe reveals arcs continuing around the back of the
    // sphere to the hidden cities. Only the near-side home anchors the wrap:
    // with the home behind the limb there is no visible start, so no stub
    // draws (fix 1 keeps the disc clean). Far stubs never join the clusters
    // (their landings stay occluded), so they keep drawing per destination —
    // AB3: they step down to the focus floor with the other non-hot trunks.
    if home.is_some() {
        paint_far_stubs(&painter, ortho, home_geo, plan, floor);
    }
    for (i, arc) in plan.near.iter().enumerate() {
        if !drawn[i] {
            continue;
        }
        let (ink, w) = if floor && !hot_of(i) {
            (halo::FOCUS_DIM_INK, 1.0)
        } else {
            arc_style(trunk_crisp[dense.cluster(i)], hot_of(i))
        };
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
    let mut placed = label_seed_boxes(ui.ctx(), plan, home, host);
    let mut labelled: Vec<&str> = Vec::new();
    paint_near_markers(
        ui,
        &painter,
        ortho,
        plan,
        &dense,
        &hot_of,
        floor,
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
    // W2 + AB3: a multi-city cluster hover instead blooms the weighted halo
    // + the sub-line fan and parks the anchored roster clear of the hub;
    // isolated cities keep the single-city pointer tooltip unchanged. NC9:
    // the bloom/roster rides ANY hot source (the pointer OR the ledger's
    // hovered row); the pointer-position tooltip stays pointer-only.
    if let Some(h) = focus {
        paint_cluster_hover(ui, &painter, ortho.body, home, host, plan, &dense, h);
    } else if let (Some(idx), Some(p)) = (pointer_hot, pointer) {
        viz::paint_tooltip(ui, ortho.body, p, &hover_tooltip(plan, &dense, idx));
    }
}

/// AB3: the multi-city hover layer on the globe (the 2D map's grammar, one
/// source): the bloom (full √-weighted halo + faint focus halo) and the
/// sub-line fan pointing at each member city's true screen bearing, then the
/// anchored metro roster parked in the first slot that clears the hub, its
/// sub-lines (all inside `reach`) and every near-side marker (the home
/// readout joins the avoid set while the home marker paints). A slot-less
/// cluster skips the panel honestly — the bloom and the ledger still carry
/// the story.
#[allow(clippy::too_many_arguments)]
fn paint_cluster_hover(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    body: Rect,
    home: Option<Pos2>,
    host: &str,
    plan: &GlobeArcPlan,
    dense: &clusters::DenseGroups,
    hovered: usize,
) {
    let hub = dense.hub(hovered);
    let hub_at = plan.near[hub].at;
    let r_halo = halo::halo_radius(dense.cluster_total(hovered), true);
    let fan = halo::sub_line_fan(
        hub_at,
        &dense
            .cluster_roster(hovered)
            .into_iter()
            .flatten()
            .filter(|&m| m != hub)
            .map(|m| (m, plan.near[m].at, plan.near[m].count))
            .collect::<Vec<_>>(),
    );
    halo::paint_hover_bloom(painter, hub_at, r_halo, &fan);
    let lines = hover_tooltip(plan, dense, hovered);
    let panel = halo::roster_panel_size(ui.ctx(), &lines);
    // The hub's full hover footprint: the ring + the start gap + the longest
    // sub-line + its tip dot — the roster panel parks clear of all of it.
    let reach = r_halo
        + halo::SUB_START_GAP
        + fan.iter().map(|s| s.length).fold(0.0, f32::max)
        + halo::SUB_TIP_R
        + 2.0;
    let mut avoid: Vec<Rect> = plan.near.iter().map(|a| map_2d::marker_box(a.at)).collect();
    if let Some(home) = home {
        avoid.push(Rect::from_center_size(home, Vec2::splat(24.0)));
        let caption = format!("HOME · {host}");
        let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), &caption);
        avoid.push(Rect::from_min_size(
            Pos2::new(home.x - cap_w / 2.0, home.y + 11.0),
            Vec2::new(cap_w, 10.0),
        ));
    }
    if let Some(slot) = halo::roster_slot(hub_at, reach, panel, body, &avoid) {
        halo::paint_roster_panel(ui, slot, panel, r_halo, hub_at, &lines);
    }
}

/// The cc-label placement seed (PA5 GN-1 + G2): the near-side marker boxes,
/// plus the home footprint + caption boxes only while the home marker paints
/// (a far-side home seeds nothing — its marker draws nowhere).
fn label_seed_boxes(
    ctx: &egui::Context,
    plan: &GlobeArcPlan,
    home: Option<Pos2>,
    host: &str,
) -> Vec<Rect> {
    let mut placed: Vec<Rect> = plan.near.iter().map(|a| map_2d::marker_box(a.at)).collect();
    if let Some(home) = home {
        let home_caption = format!("HOME · {host}");
        let cap_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &home_caption);
        placed.push(Rect::from_center_size(home, Vec2::splat(24.0)));
        placed.push(Rect::from_min_size(
            Pos2::new(home.x - cap_w / 2.0, home.y + 11.0),
            Vec2::new(cap_w, 10.0),
        ));
    }
    placed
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
/// set the home caption seeds. AB3: `focus` steps every non-hot marker down
/// to the quiet [`halo::FOCUS_DIM_INK`] background tier while a multi-city
/// cluster owns the pointer (dim-not-hide preserved).
#[allow(clippy::too_many_arguments)]
fn paint_near_markers<'a>(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    ortho: &Ortho,
    plan: &'a GlobeArcPlan,
    dense: &clusters::DenseGroups,
    hot_of: &dyn Fn(usize) -> bool,
    focus: bool,
    placed: &mut Vec<Rect>,
    labelled: &mut Vec<&'a str>,
) {
    for (i, arc) in plan.near.iter().enumerate() {
        let is_hot = hot_of(i);
        let dim = focus && !is_hot;
        if dense.role(i) == clusters::MarkerRole::Micro {
            // W2: the secondary cities' clean micro-pinpoint — a filled
            // dot, no competing outer ring (the study's r1.5 pinpoint).
            let ink = if dim {
                halo::FOCUS_DIM_INK
            } else {
                map_2d::micro_ink(arc.crisp, is_hot)
            };
            painter.circle_filled(arc.at, clusters::MICRO_R, ink);
        } else {
            let (ink, _) = if dim {
                (halo::FOCUS_DIM_INK, 1.0)
            } else {
                arc_style(arc.crisp, is_hot)
            };
            painter.circle_stroke(
                arc.at,
                3.0,
                Stroke::new(if is_hot { 1.6 } else { 1.0 }, ink),
            );
            painter.circle_filled(arc.at, 1.2, ink);
            // W2: only the primaries label — the micro-pinpoints skip the
            // pass (the ledger still carries the cc). AB2: the quiet-label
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
/// mis-index it. AB3: `focus` steps the stubs down to the quiet background
/// ink with the other non-hot trunks.
fn paint_far_stubs(
    painter: &egui::Painter,
    ortho: &Ortho,
    home_geo: (f32, f32),
    plan: &GlobeArcPlan,
    focus: bool,
) {
    for fa in &plan.far_arcs {
        let (ink, w) = if focus {
            (halo::FOCUS_DIM_INK, 1.0)
        } else {
            arc_style(fa.crisp, false)
        };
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
