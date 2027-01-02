//! The GN4 world painter: graticule → dot-matrix continents → bezier arcs →
//! ringed markers → the home marker, with the QW5d hover layer (nearest
//! target highlights + the crisp tooltip). Split out of [`super`] for the
//! line budget — [`super::paint_lens`] owns the frame + bands, this module
//! owns everything inside the lens body.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{
        file_usage::viz,
        global_network::{clusters, label_node, GlobalNetworkState},
        processes,
    },
};

use super::arcs::bow_controls_map;
use super::{
    arc_plan, bezier_points, contained, halo,
    hover::{hit_test_drawn, place_label, tooltip_lines},
    hover_dest_key, labels, land_mesh, view, ArcPlan, Projection, HOME_PAD,
};

/// The marker exclusion box: ring + fill footprint a cc label must clear.
/// QW8a-H2: 11px (±5.5) — one px of hug resistance beyond the 9px ring
/// footprint, so a neighbour's label can never sit 1px off this ring.
pub fn marker_box(at: Pos2) -> Rect {
    Rect::from_center_size(at, Vec2::splat(11.0))
}

/// U3 Option A: the unselected active-arc ink — soft white `#B8B8B8`, a step
/// below full white, so the arcs pop against the quiet `#454545` land dots
/// instead of glaring white-on-white over dense land (the U3 study's arc
/// tier; the embedded preview and the globe ride it too). AB3: the halo
/// rings + sub-lines ride the same silver tier.
pub(crate) const ARC_SOFT: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);

/// The U3 Option A arc-contrast grammar (QW5d highlight, shared by the 2D
/// map, the embedded preview and the 3D globe): the hovered/selected row
/// goes pure PRIMARY at 2.4pt (hover is the explicit pointer intent — it
/// outranks the filter's dim-not-hide dimming), the unselected active arcs
/// soft white at 1.6pt, and the filtered-out dim arcs the quiet
/// `theme::INK_DIM` at 1.0pt.
pub fn arc_style(crisp: bool, hot: bool) -> (Color32, f32) {
    if hot {
        (theme::PRIMARY, 2.4)
    } else if crisp {
        (ARC_SOFT, 1.6)
    } else {
        (theme::INK_DIM, 1.0)
    }
}

/// W2 Option 4: the micro-pinpoint ink — one step below the ring grammar
/// when crisp (the study's `#9A9A9A` pinpoint, so the primaries pop over
/// the neighbours), the quiet dim tier under an active filter and pure
/// PRIMARY while its cluster is hot under the pointer (dim-not-hide +
/// hover-outranks preserved).
pub fn micro_ink(crisp: bool, hot: bool) -> Color32 {
    if hot {
        theme::PRIMARY
    } else if crisp {
        theme::INK_SUB
    } else {
        theme::INK_DIM
    }
}

/// Renders the whole world body inside the lens: faint graticule →
/// dot-matrix continents → bezier arcs → ringed markers → the home marker
/// on top, with the QW5d hover layer (the pointer locks the nearest
/// endpoint dot / arc sweep — the row's arc + marker light up together and
/// the crisp tooltip rides on top, clamped inside the body).
///
/// NM2: `pointer` arrives from [`super::paint_lens`]'s interaction
/// allocation (the drag rect owns the body — wheel zoom / pan / reset ride
/// it), `None` mid-drag suppressing the hover layer.
///
/// NC9: the ledger's hovered row ([`super::hover_dest_key`] → the plan
/// entry) rides the same hot gate as the pointer — its destination's arc +
/// marker light up (the whole tight cluster, W2) and everything else steps
/// down to the [`halo::FOCUS_DIM_INK`] focus floor. F4b: the floor opens
/// for ANY plottable row — an isolated single-city destination carries no
/// `focus`, but the resting ink still steps down so the row pops
/// unmistakably. The pointer-position tooltip stays pointer-only (the
/// ledger row carries the readout).
pub(super) fn paint_world(
    ui: &mut egui::Ui,
    proj: &Projection,
    state: &GlobalNetworkState,
    pointer: Option<Pos2>,
) {
    // Owned clone: the world painter carries the clip and outlives the
    // `&mut ui` hand-off to `place_cc_label` (the ui reference would not).
    let mut painter = ui.painter().clone();
    // QW5b belt-and-braces: every world primitive clips to the lens body,
    // so even a sub-pixel dot graze at the frame cannot paint outside it.
    painter.set_clip_rect(proj.body);
    paint_graticule(&painter, proj);
    // P1 + H2: the static land-mask dots emit directly ONCE per (body rect,
    // ppp, exact view) and ride as one cached `Shape::Mesh` — zero per-frame
    // circle tessellation and zero quantization jitter (a wheel frame
    // rebuilds, an idle frame hits); the square-pitch resampling of the 2°
    // mask lives verbatim in `land_mesh`.
    land_mesh::paint_map_2d_dots(&painter, proj.body, proj.view);
    let plan = arc_plan(state, *proj);
    // NM2: the home containment is the identity view's contract; under zoom
    // home keeps its true screen position (arcs sweep in from off-lens, the
    // clip rect owns the edge). NC5: home is the locator-resolved city
    // (design default until it settles) — every arc origin + the home marker
    // ride the one answer.
    let (home_lat, home_lon) = state.home_geo();
    let home_base = proj
        .project(home_lon, home_lat)
        .unwrap_or_else(|| proj.body.center());
    let home = if proj.view.is_identity() {
        contained(home_base, proj.body, HOME_PAD)
    } else {
        home_base
    };
    // AB2: the complete-linkage proximity grouping over the deduped city
    // markers — tight clusters keep their busiest city ringed (the hub), the
    // neighbours drop to micro-pinpoints, and hovering any member lights the
    // whole group and fans the roster tooltip.
    let markers: Vec<(Pos2, usize)> = plan.iter().map(|a| (a.at, a.count)).collect();
    let dense = clusters::group_dense(&markers, clusters::CLUSTER_R);
    // AB2 bundled trunks: exactly one marker per cluster (the hub) draws its
    // HOME→hub sweep; the cluster's other members ride it (no N overlapping
    // parallel arcs to every sub-city). The trunk's ink gate ORs the members'
    // filter flags — a cluster is crisp when ANY member matches (the
    // dim-not-hide group OR, the `dest_groups` precedent).
    let drawn: Vec<bool> = (0..plan.len()).map(|i| dense.is_hub(i)).collect();
    let mut trunk_crisp = vec![false; dense.cluster_count()];
    for (i, arc) in plan.iter().enumerate() {
        if arc.crisp {
            trunk_crisp[dense.cluster(i)] = true;
        }
    }
    // QW5d nearest-target selection: the hovered plan index + the pointer
    // (the tooltip anchor). `None` = the pointer is off the lens or over
    // empty map — nothing highlights. AB2: the arc candidates ride the drawn
    // trunks only (`drawn`), so the hit region rides the sweep pixel-for-pixel.
    let pointer_hover: Option<(usize, Pos2)> =
        pointer.and_then(|p| hit_test_drawn(p, &plan, home, proj, &drawn).map(|h| (h.index(), p)));
    // NC9 + F4b: the ledger's hovered row resolves to its destination's plan
    // entry — a synthetic hover (the pointer stays on the ledger; the pointer
    // hover wins when both are live). The row's whole cluster lights + the
    // floor dims the rest: exactly the pointer-hover grammar below — and F4b
    // opens the floor for ANY plottable row, an isolated single-city
    // destination included (it carries no `focus`, but the resting ink still
    // steps down so the row's arc + marker pop unmistakably).
    let ledger_hot = hover_dest_key(state)
        .and_then(|(cc, city)| plan.iter().position(|a| a.cc == cc && a.city == city));
    let hot_idx = pointer_hover.map(|(h, _)| h).or(ledger_hot);
    // W2: the hot gate rides the whole tight cluster — a hovered member
    // lights every cluster member (isolated markers keep the single-target
    // grammar); the hub's trunk lights with its cluster.
    let hot_of = |i: usize| hot_idx.is_some_and(|h| h == i || dense.same_cluster(h, i));
    // AB3: the focus gate (multi-city hovers only — an isolated marker keeps
    // the single-target grammar) + the idle weighted-halo entries (one
    // √-weighted ring per *other* multi-city hub, the focused hub's ring
    // yielding to its bloom), drawn under the trunks.
    let (focus, halo_entries) = halo::focus_and_idle_halos(&dense, hot_idx, |i| plan[i].at);
    // F4b: the focus floor opens under a multi-city cluster focus OR any
    // plottable ledger row hover — every non-hot trunk / marker / halo ring /
    // label steps down to the quiet [`halo::FOCUS_DIM_INK`] tier together,
    // so the hovered destination pops without any color.
    let floor = focus.is_some() || ledger_hot.is_some();
    halo::paint_idle_halos(&painter, &halo_entries, floor, halo::HALO_SCALE_FULL);
    for (i, arc) in plan.iter().enumerate() {
        if !drawn[i] {
            continue;
        }
        // AB3 + F4b: under an open floor every non-hot trunk steps down to
        // the quiet background ink, so the hovered destination pops.
        let (ink, w) = if floor && !hot_of(i) {
            (halo::FOCUS_DIM_INK, 1.0)
        } else {
            arc_style(trunk_crisp[dense.cluster(i)], hot_of(i))
        };
        // NC1: the bow is pinned to map space — the controls ride the
        // identity frame and project through the live view, so the sweep
        // scales/pans rigidly with the surface instead of re-bowing to the
        // screen chord every frame (the `hover` hit test reads the same one).
        let (c0, c1) = bow_controls_map(home, arc.at, proj.body, &proj.view);
        painter.add(egui::epaint::PathShape::line(
            bezier_points(home, c0, c1, arc.at),
            Stroke::new(w, ink),
        ));
    }
    // Markers in plan order (the hover indices stay plan-locked), then the
    // cc labels in tally-priority order (QW8a-H2).
    paint_marker_rings(&painter, &plan, &dense, &hot_of, floor);
    labels::place_cc_labels(ui, proj.body, &plan, home, state, &hot_of, &dense, floor);
    paint_home_marker(&painter, ui.ctx(), home, state.host(), proj.body);
    // NM2: the quiet `N.N× · RESET` pill rides the lens chrome (the hit
    // region resolves geometrically on the body allocation — no overlapping
    // widget); the tooltip stays the topmost primitive.
    view::paint_zoom_pill(ui, proj.body, &proj.view);
    // QW5d: the tooltip rides last — the crisp readout on top of every lens
    // primitive, clamped inside the body (the shared sharp-tooltip grammar).
    // W2 + AB3: a multi-city cluster hover instead blooms the weighted halo
    // + the sub-line fan and parks the anchored roster clear of the hub;
    // isolated cities keep the single-city pointer tooltip unchanged. NC9:
    // the bloom/roster rides ANY hot source (the pointer OR the ledger's
    // hovered row); the pointer-position tooltip stays pointer-only.
    if let Some(h) = focus {
        paint_cluster_hover(
            ui,
            &painter,
            proj.body,
            home,
            state.host(),
            &plan,
            &dense,
            h,
        );
    } else if let Some((idx, p)) = pointer_hover {
        viz::paint_tooltip(ui, proj.body, p, &hover_tooltip(&plan, &dense, idx));
    }
}

/// AB3: the multi-city hover layer — the bloom (full √-weighted halo + faint
/// focus halo) and the sub-line fan pointing at each member city's true
/// screen bearing, then the anchored metro roster parked in the first slot
/// that clears the hub, its sub-lines (all inside `reach`) and every marker
/// (the marker footprints + the home readout seed the avoid set). A
/// slot-less cluster skips the panel honestly — the bloom and the ledger
/// still carry the story.
#[allow(clippy::too_many_arguments)]
fn paint_cluster_hover(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    body: Rect,
    home: Pos2,
    host: &str,
    plan: &[ArcPlan],
    dense: &clusters::DenseGroups,
    hovered: usize,
) {
    let hub = dense.hub(hovered);
    let hub_at = plan[hub].at;
    let r_halo = halo::halo_radius(dense.cluster_total(hovered), true);
    let fan = halo::sub_line_fan(
        hub_at,
        &dense
            .cluster_roster(hovered)
            .into_iter()
            .flatten()
            .filter(|&m| m != hub)
            .map(|m| (m, plan[m].at, plan[m].count))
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
    let mut avoid: Vec<Rect> = plan.iter().map(|a| marker_box(a.at)).collect();
    avoid.push(Rect::from_center_size(home, Vec2::splat(24.0)));
    let caption = format!("HOME · {host}");
    let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), &caption);
    avoid.push(Rect::from_min_size(
        Pos2::new(home.x - 9.0 - cap_w, home.y + 21.0),
        Vec2::new(cap_w, 10.0),
    ));
    if let Some(slot) = halo::roster_slot(hub_at, reach, panel, body, &avoid) {
        halo::paint_roster_panel(ui, slot, panel, r_halo, hub_at, &lines);
    }
}

/// QW5d + G1 + W2: the hover tooltip readout for one plan entry — a tight
/// cluster's marker fans the multi-city roster (`CLUSTER · {n} CITIES` over
/// the members' `{place} · {count}` lines, count-desc), an isolated city
/// keeps the single-city `CC · n` / meta readout unchanged. W3: re-exported
/// through [`super`] so the compact embedded lens rides this one source for
/// its pointer-position cluster readout (the anchored bloom + roster panel
/// belong to the full sheet's body).
pub fn hover_tooltip(plan: &[ArcPlan], dense: &clusters::DenseGroups, idx: usize) -> Vec<String> {
    match dense.cluster_roster(idx) {
        Some(members) => clusters::roster_lines(
            &members
                .iter()
                .map(|&m| {
                    (
                        place_label(&plan[m].cc, plan[m].city.as_deref()),
                        plan[m].count,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        None => tooltip_lines(plan, idx),
    }
}

/// The endpoint markers in plan order (the hover indices stay
/// plan-locked) — the r2 marker grammar (1px sweep + 1.2px core) with the
/// QW5d lock ring on the hovered entry. W2: the micro-pinpoints (a tight
/// cluster's secondary cities) drop to a clean r1.5 filled dot — no
/// competing outer ring — so overlapping metro cities stay legible. AB3 +
/// F4b: `floor` steps every non-hot marker down to the quiet
/// [`halo::FOCUS_DIM_INK`] background tier while the focus floor is open (a
/// multi-city cluster owns the pointer, OR a plottable ledger row is hovered
/// — dim-not-hide preserved, the hovered cluster keeps its full grammar).
fn paint_marker_rings(
    painter: &egui::Painter,
    plan: &[ArcPlan],
    dense: &clusters::DenseGroups,
    hot_of: &dyn Fn(usize) -> bool,
    floor: bool,
) {
    for (i, arc) in plan.iter().enumerate() {
        let hot = hot_of(i);
        let dim = floor && !hot;
        if dense.role(i) == clusters::MarkerRole::Micro {
            let ink = if dim {
                halo::FOCUS_DIM_INK
            } else {
                micro_ink(arc.crisp, hot)
            };
            painter.circle_filled(arc.at, clusters::MICRO_R, ink);
        } else {
            let (ink, _) = if dim {
                (halo::FOCUS_DIM_INK, 1.0)
            } else {
                arc_style(arc.crisp, hot)
            };
            painter.circle_stroke(arc.at, 3.0, Stroke::new(if hot { 1.6 } else { 1.0 }, ink));
            painter.circle_filled(arc.at, 1.2, ink);
        }
        if hot {
            // The lock ring: one step outside the marker grammar (the r2
            // sheet's hover vocabulary — a brighter ring, never a fill).
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
    }
}

/// The faint graticule: meridians every 30°, parallels every 20°; the
/// equator steps up one ink tier (the r2 grid). NM2: the lines ride the
/// projection — a meridian/parallel outside the view window is skipped (the
/// clip rect would eat it anyway; skipping keeps the add count honest). At
/// the identity view every line sits inside the body, verbatim.
fn paint_graticule(painter: &egui::Painter, proj: &Projection) {
    let grid = Stroke::new(1.0, theme::GUIDE_TERTIARY);
    for lon in (-180..=180).step_by(30) {
        let Some(p) = proj.project(lon as f32, 0.0) else {
            continue;
        };
        if p.x < proj.body.min.x || p.x > proj.body.max.x {
            continue;
        }
        painter.line_segment(
            [
                Pos2::new(p.x, proj.body.min.y),
                Pos2::new(p.x, proj.body.max.y),
            ],
            grid,
        );
    }
    for lat in (-60..=80).step_by(20) {
        let Some(p) = proj.project(0.0, lat as f32) else {
            continue;
        };
        if p.y < proj.body.min.y || p.y > proj.body.max.y {
            continue;
        }
        let ink = if lat == 0 {
            theme::GUIDE_SECONDARY
        } else {
            theme::GUIDE_TERTIARY
        };
        painter.line_segment(
            [
                Pos2::new(proj.body.min.x, p.y),
                Pos2::new(proj.body.max.x, p.y),
            ],
            Stroke::new(1.0, ink),
        );
    }
}

/// The home marker: ringed dot + crosshair ticks + the `HOME · <host>`
/// caption (the r2 home grammar; never dimmed — it is the arc origin). The
/// globe lens carries its own below-marker caption variant (GN5).
fn paint_home_marker(
    painter: &egui::Painter,
    ctx: &egui::Context,
    at: Pos2,
    host: &str,
    body: Rect,
) {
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
    let cap_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &caption);
    let cap_box = Rect::from_min_size(
        Pos2::new(at.x - 9.0 - cap_w, at.y + 21.0),
        Vec2::new(cap_w, 10.0),
    );
    // QW5b: the caption band only lands when it clears the frame with the
    // label grammar's 2px margin — a starved body degrades to the ringed
    // marker alone (the ledger carries the host story).
    if !body.shrink(2.0).contains_rect(cap_box) {
        return;
    }
    label_node(ctx, &caption);
    // The r2 home grammar offset: at the old +12px offset the caption band
    // cut straight through the dense endpoint cluster beside home (GN7
    // overlap fix); G1's dedupe keeps one exact landing per destination.
    painter.text(
        Pos2::new(at.x - 9.0, at.y + 26.0),
        Align2::RIGHT_CENTER,
        &caption,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}
