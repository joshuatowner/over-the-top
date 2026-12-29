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

use super::{
    arc_plan, bezier_points, bow_controls_fit, contained, est_tally,
    hover::{hit_test_drawn, place_label, tooltip_lines},
    land_mesh, view, ArcPlan, Projection, HOME_LAT, HOME_LON, HOME_PAD,
};

/// PA5 GN-1 cluster spread: the label anchor slots tried in order from the
/// marker centre (right, left, above, below, then the two top diagonals).
/// The first slot whose text box clears every placed box wins — dense
/// clusters (GB/DE/FR/NL/IE) stop colliding without a merged badge.
/// Deterministic: no random, no flicker. QW8a-H2: every slot clears the
/// label's own marker box on both axes (the old centred `above` slot
/// overlapped it by 0.5px and was dead), and the diagonals give a four-
/// marker EU cluster distinct positions instead of a fused clump.
fn label_slots() -> [(f32, f32, Align2); 6] {
    [
        (6.0, 1.0, Align2::LEFT_CENTER),
        (-6.0, 1.0, Align2::RIGHT_CENTER),
        (0.0, -11.0, Align2::CENTER_CENTER),
        (0.0, 11.0, Align2::CENTER_CENTER),
        (7.0, -9.0, Align2::LEFT_CENTER),
        (-7.0, -9.0, Align2::RIGHT_CENTER),
    ]
}

/// AB2: the wide clearance a placed cc label carries — the next label must
/// clear it, so the quiet country codes stay well-spaced (the study's
/// `LABEL_CLEARANCE`: ≥ 44px of clear space between placed label boxes; the
/// dense plate-carrée clusters trim honestly instead of fusing into a clump).
/// Marker / home footprints stay unexpanded — a label may graze a neighbour's
/// ring, it just never hides another marker's centre or sits on the home
/// readout.
pub const LABEL_CLEAR: f32 = 44.0;
/// AB2: the quiet-label budget — at most this many cc labels ever land on a
/// lens ("one or two labels on the country if needed"; no count badges, no
/// static city names — those ride the hover tooltip + the ledger). Tally
/// priority fills the budget first; the rest skip honestly.
pub const LABEL_BUDGET: usize = 2;

/// Pure label slot geometry: the text box for `cc` of width `w` at slot
/// `slot` anchored at `at` (the [`label_slots`] grammar, h=10).
pub fn label_slot_box(at: Pos2, w: f32, slot: usize) -> Rect {
    let &(dx, dy, align) = &label_slots()[slot];
    let anchor = Pos2::new(at.x + dx, at.y + dy);
    let h = 10.0;
    let min = match align {
        Align2::LEFT_CENTER => Pos2::new(anchor.x, anchor.y - h / 2.0),
        Align2::RIGHT_CENTER => Pos2::new(anchor.x - w, anchor.y - h / 2.0),
        _ => Pos2::new(anchor.x - w / 2.0, anchor.y - h / 2.0),
    };
    Rect::from_min_size(min, Vec2::new(w, h))
}

/// Pure QW8a-H2 declutter: the first slot whose box clears every box in
/// `placed` (placed labels carry their [`LABEL_CLEAR`] moat) and stays
/// inside `body` with the label grammar's 2px margin; `None` when the label
/// skips honestly (ledger-only — the tally band still carries the cc).
pub fn pick_label_slot(at: Pos2, w: f32, body: Rect, placed: &[Rect]) -> Option<usize> {
    (0..label_slots().len()).find(|&slot| {
        let box_r = label_slot_box(at, w, slot);
        let inside = box_r.min.x >= body.min.x + 2.0
            && box_r.max.x <= body.max.x - 2.0
            && box_r.min.y >= body.min.y + 2.0
            && box_r.max.y <= body.max.y - 2.0;
        inside && !placed.iter().any(|p| p.intersects(box_r))
    })
}

/// Paint one cc label at the first slot that clears every box in `placed`
/// and stays inside `body` (the pure [`pick_label_slot`] seam); `true` when
/// the label landed (the caller marks the cc labelled — a label that clears
/// nothing stays ledger-only).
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
    let Some(slot) = pick_label_slot(at, w, body, placed) else {
        return false;
    };
    let (dx, dy, align) = label_slots()[slot];
    let box_r = label_slot_box(at, w, slot);
    label_node(ctx, cc);
    painter.text(Pos2::new(at.x + dx, at.y + dy), align, cc, font, ink);
    placed.push(box_r.expand(LABEL_CLEAR));
    true
}

/// The marker exclusion box: ring + fill footprint a cc label must clear.
/// QW8a-H2: 11px (±5.5) — one px of hug resistance beyond the 9px ring
/// footprint, so a neighbour's label can never sit 1px off this ring.
pub fn marker_box(at: Pos2) -> Rect {
    Rect::from_center_size(at, Vec2::splat(11.0))
}

/// U3 Option A: the unselected active-arc ink — soft white `#B8B8B8`, a step
/// below full white, so the arcs pop against the quiet `#454545` land dots
/// instead of glaring white-on-white over dense land (the U3 study's arc
/// tier; the embedded preview and the globe ride it too).
const ARC_SOFT: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);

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
    // P1: the static land-mask dots tessellate ONCE per (body rect, ppp,
    // view) and ride as one cached `Shape::Mesh` — zero per-frame circle
    // tessellation. NM2: the view rides the cache key (a zoom/pan rebuilds,
    // an idle frame hits); the square-pitch resampling of the 2° mask lives
    // verbatim in `land_mesh`.
    land_mesh::paint_map_2d_dots(&painter, proj.body, proj.view);
    let plan = arc_plan(state, *proj);
    // NM2: the home containment is the identity view's contract; under zoom
    // home keeps its true screen position (arcs sweep in from off-lens, the
    // clip rect owns the edge).
    let home_base = proj
        .project(HOME_LON, HOME_LAT)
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
    let hover: Option<(usize, Pos2)> = pointer
        .and_then(|p| hit_test_drawn(p, &plan, home, proj.body, &drawn).map(|h| (h.index(), p)));
    // W2: the hot gate rides the whole tight cluster — a hovered member
    // lights every cluster member (isolated markers keep the single-target
    // grammar); the hub's trunk lights with its cluster.
    let hot_of = |i: usize| hover.is_some_and(|(h, _)| h == i || dense.same_cluster(h, i));
    for (i, arc) in plan.iter().enumerate() {
        if !drawn[i] {
            continue;
        }
        let (ink, w) = arc_style(trunk_crisp[dense.cluster(i)], hot_of(i));
        let (c0, c1) = bow_controls_fit(home, arc.at, proj.body);
        painter.add(egui::epaint::PathShape::line(
            bezier_points(home, c0, c1, arc.at),
            Stroke::new(w, ink),
        ));
    }
    // Markers in plan order (the hover indices stay plan-locked), then the
    // cc labels in tally-priority order (QW8a-H2).
    paint_marker_rings(&painter, &plan, &dense, &hot_of);
    place_cc_labels(ui, proj.body, &plan, home, state, &hot_of, &dense);
    paint_home_marker(&painter, ui.ctx(), home, state.host(), proj.body);
    // NM2: the quiet `N.N× · RESET` pill rides the lens chrome (the hit
    // region resolves geometrically on the body allocation — no overlapping
    // widget); the tooltip stays the topmost primitive.
    view::paint_zoom_pill(ui, proj.body, &proj.view);
    // QW5d: the tooltip rides last — the crisp readout on top of every lens
    // primitive, clamped inside the body (the shared sharp-tooltip grammar).
    // W2: a marker inside a tight cluster fans the multi-city roster;
    // isolated cities keep the single-city readout unchanged.
    if let Some((idx, p)) = hover {
        viz::paint_tooltip(ui, proj.body, p, &hover_tooltip(&plan, &dense, idx));
    }
}

/// QW5d + G1 + W2: the hover tooltip readout for one plan entry — a tight
/// cluster's marker fans the multi-city roster (`CLUSTER · {n} CITIES` over
/// the members' `{place} · {count}` lines, count-desc), an isolated city
/// keeps the single-city `CC · n` / meta readout unchanged.
fn hover_tooltip(plan: &[ArcPlan], dense: &clusters::DenseGroups, idx: usize) -> Vec<String> {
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
/// competing outer ring — so overlapping metro cities stay legible.
fn paint_marker_rings(
    painter: &egui::Painter,
    plan: &[ArcPlan],
    dense: &clusters::DenseGroups,
    hot_of: &dyn Fn(usize) -> bool,
) {
    for (i, arc) in plan.iter().enumerate() {
        let hot = hot_of(i);
        if dense.role(i) == clusters::MarkerRole::Micro {
            painter.circle_filled(arc.at, clusters::MICRO_R, micro_ink(arc.crisp, hot));
        } else {
            let (ink, _) = arc_style(arc.crisp, hot);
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

/// The label pass: the home caption and the marker boxes seed the placement
/// set, and each label takes the first slot that clears it (the PA5 GN-1
/// cluster spread). The static map text is the bare 2-letter country code —
/// ultra-minimal under AB2: **no count badges, no static city names**, at
/// most [`LABEL_BUDGET`] quiet codes (the city name rides only the hover
/// tooltip + the ledger's CITY column), each keeping the wide [`LABEL_CLEAR`]
/// clearance from every other placed label. QW8a-H2: the placement order
/// follows the tally count descending (stable first-appearance tiebreak) —
/// the busiest countries claim the budget first and the rest skip honestly
/// (a label that clears nothing stays ledger-only; the tally band still
/// carries every cc), never a fused clump.
#[allow(clippy::too_many_arguments)]
fn place_cc_labels(
    ui: &mut egui::Ui,
    body: Rect,
    plan: &[ArcPlan],
    home: Pos2,
    state: &GlobalNetworkState,
    hot_of: &dyn Fn(usize) -> bool,
    dense: &clusters::DenseGroups,
) {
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
    let tally = est_tally(state);
    let rank = |cc: &str| {
        tally
            .iter()
            .position(|(c, _)| c == cc)
            .unwrap_or(usize::MAX)
    };
    let mut order: Vec<usize> = (0..plan.len()).collect();
    order.sort_by_key(|&i| rank(plan[i].cc.as_str()));
    let mut labelled: Vec<&str> = Vec::new();
    for &i in &order {
        // AB2: the quiet-label budget — once [`LABEL_BUDGET`] codes land the
        // pass stops (the rest skip honestly; the tally band carries them).
        if labelled.len() >= LABEL_BUDGET {
            break;
        }
        let arc = &plan[i];
        // W2: the micro-pinpoints skip the label pass — the primaries label
        // (the study's honest skip: a cc whose every city is a micro-pinpoint
        // stays ledger-only, the tally band still carries its count).
        if dense.role(i) == clusters::MarkerRole::Micro {
            continue;
        }
        if labelled.contains(&arc.cc.as_str()) {
            continue;
        }
        let (ink, _) = arc_style(arc.crisp, hot_of(i));
        if place_cc_label(ui, body, arc.at, &arc.cc, ink, &mut placed) {
            labelled.push(&arc.cc);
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
