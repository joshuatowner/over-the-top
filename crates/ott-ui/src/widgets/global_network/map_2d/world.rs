//! The GN4 world painter: graticule → dot-matrix continents → bezier arcs →
//! ringed markers → the home marker, with the QW5d hover layer (nearest
//! target highlights + the crisp tooltip). Split out of [`super`] for the
//! line budget — [`super::paint_lens`] owns the frame + bands, this module
//! owns everything inside the lens body.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::{
    theme,
    widgets::{
        file_usage::viz,
        global_network::{label_node, GlobalNetworkState},
        processes,
    },
};

use super::{
    arc_plan, bezier_points, bow_controls_fit, contained, est_tally,
    hover::{hit_test, tooltip_lines},
    land_mesh, ArcPlan, Projection, HOME_LAT, HOME_LON, HOME_PAD, LAT_BOT, LAT_TOP,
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

/// QW8a-H2: the moat a placed cc label carries — the next label must clear
/// it, so adjacent labels keep a readable 2px breath instead of the old
/// 1.5px hug that fused into a glyph clump at zoom.
pub const LABEL_CLEAR: f32 = 2.0;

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

/// City-label budget (G1): a name longer than this gets its parenthetical
/// sub-district stripped before painting — the decluttered map carries the
/// short city name, never a fused sub-district run.
pub const CITY_LABEL_MAX: usize = 24;

/// G1: the clean city label for the lens label pass — strips a trailing
/// parenthetical sub-district (`Frankfurt am Main (Hessen)`) when the full
/// name runs past [`CITY_LABEL_MAX`]; short names paint verbatim. Country-only
/// DBs never reach here (their arcs ride the bare `cc`).
pub fn city_label(city: &str) -> String {
    match city.find('(') {
        Some(open) if city.len() > CITY_LABEL_MAX => {
            let head = city[..open].trim();
            if head.is_empty() {
                city.to_owned()
            } else {
                head.to_owned()
            }
        }
        _ => city.to_owned(),
    }
}

/// The QW5d highlight grammar: the hovered row's target goes PRIMARY at a
/// heavier stroke (hover is the explicit pointer intent — it outranks the
/// filter's dim-not-hide dimming); a crisp row keeps the r2 1.0px sweep.
/// The globe lens (QW6c) rides the same one source.
pub fn arc_style(crisp: bool, hot: bool) -> (Color32, f32) {
    if hot {
        (theme::PRIMARY, 1.8)
    } else if crisp {
        (theme::PRIMARY, 1.0)
    } else {
        (theme::INK_DIM, 1.0)
    }
}

/// Renders the whole world body inside the lens: faint graticule →
/// dot-matrix continents → bezier arcs → ringed markers → the home marker
/// on top, with the QW5d hover layer (the pointer locks the nearest
/// endpoint dot / arc sweep — the row's arc + marker light up together and
/// the crisp tooltip rides on top, clamped inside the body).
pub(super) fn paint_world(ui: &mut egui::Ui, proj: &Projection, state: &GlobalNetworkState) {
    // QW5d: the body's hover allocation lands first — the pointer position
    // drives the highlight + tooltip below (egui resolves hover against the
    // previous frame's rects: the same one-frame lag as every widget hover).
    let pointer = ui.allocate_rect(proj.body, Sense::hover()).hover_pos();
    // Owned clone: the world painter carries the clip and outlives the
    // `&mut ui` hand-off to `place_cc_label` (the ui reference would not).
    let mut painter = ui.painter().clone();
    // QW5b belt-and-braces: every world primitive clips to the lens body,
    // so even a sub-pixel dot graze at the frame cannot paint outside it.
    painter.set_clip_rect(proj.body);
    paint_graticule(&painter, proj);
    // P1: the static land-mask dots tessellate ONCE per (body rect, ppp) and
    // ride as one cached `Shape::Mesh` — zero per-frame circle tessellation.
    // The square-pitch resampling of the 2° mask (row count derived from the
    // column pitch, the mask rows onto the finer latitude band) lives verbatim
    // in `land_mesh`; the mesh rebuilds only on resize/move/DPI change.
    land_mesh::paint_map_2d_dots(&painter, proj.body);
    let plan = arc_plan(state, *proj);
    let home = contained(
        proj.project(HOME_LON, HOME_LAT)
            .unwrap_or_else(|| proj.body.center()),
        proj.body,
        HOME_PAD,
    );
    // QW5d nearest-target selection: the hovered plan index + the pointer
    // (the tooltip anchor). `None` = the pointer is off the lens or over
    // empty map — nothing highlights.
    let hover: Option<(usize, Pos2)> =
        pointer.and_then(|p| hit_test(p, &plan, home, proj.body).map(|h| (h.index(), p)));
    let hot_of = |i: usize| hover.is_some_and(|(h, _)| h == i);
    for (i, arc) in plan.iter().enumerate() {
        let (ink, w) = arc_style(arc.crisp, hot_of(i));
        let (c0, c1) = bow_controls_fit(home, arc.at, proj.body);
        painter.add(egui::epaint::PathShape::line(
            bezier_points(home, c0, c1, arc.at),
            Stroke::new(w, ink),
        ));
    }
    // Markers in plan order (the hover indices stay plan-locked), then the
    // cc labels in tally-priority order (QW8a-H2).
    paint_marker_rings(&painter, &plan, &hot_of);
    place_cc_labels(ui, proj.body, &plan, home, state, &hot_of);
    paint_home_marker(&painter, ui.ctx(), home, state.host(), proj.body);
    // QW5d: the tooltip rides last — the crisp readout on top of every lens
    // primitive, clamped inside the body (the shared sharp-tooltip grammar).
    if let Some((idx, p)) = hover {
        viz::paint_tooltip(ui, proj.body, p, &tooltip_lines(&plan, idx));
    }
}

/// The ringed endpoint markers in plan order (the hover indices stay
/// plan-locked) — the r2 marker grammar (1px sweep + 1.2px core), with the
/// QW5d lock ring on the hovered entry.
fn paint_marker_rings(painter: &egui::Painter, plan: &[ArcPlan], hot_of: &dyn Fn(usize) -> bool) {
    for (i, arc) in plan.iter().enumerate() {
        let hot = hot_of(i);
        let (ink, _) = arc_style(arc.crisp, hot);
        painter.circle_stroke(arc.at, 3.0, Stroke::new(if hot { 1.6 } else { 1.0 }, ink));
        painter.circle_filled(arc.at, 1.2, ink);
        if hot {
            // The lock ring: one step outside the marker grammar (the r2
            // sheet's hover vocabulary — a brighter ring, never a fill).
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
    }
}

/// The label pass (G1): the home caption and the marker boxes seed the
/// placement set, and each label takes the first slot that clears it (the
/// PA5 GN-1 cluster spread). The label text is the dedup destination's clean
/// city name when the City DB resolved one ([`city_label`]), else the bare
/// `cc` (Country-only DBs) — two cities of one country label distinctly, and
/// a label that clears nothing stays ledger-only. QW8a-H2: the placement
/// order follows the tally count descending (stable first-appearance
/// tiebreak) — in a dense plate-carrée cluster the busiest country claims the
/// first clean slot and the quiet ones take the secondary slots or skip
/// honestly, never a fused clump.
#[allow(clippy::too_many_arguments)]
fn place_cc_labels(
    ui: &mut egui::Ui,
    body: Rect,
    plan: &[ArcPlan],
    home: Pos2,
    state: &GlobalNetworkState,
    hot_of: &dyn Fn(usize) -> bool,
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
    let mut labelled: Vec<String> = Vec::new();
    for &i in &order {
        let arc = &plan[i];
        let label = match arc.city.as_deref().filter(|c| !c.is_empty()) {
            Some(city) => city_label(city),
            None => arc.cc.clone(),
        };
        if labelled.contains(&label) {
            continue;
        }
        let (ink, _) = arc_style(arc.crisp, hot_of(i));
        if place_cc_label(ui, body, arc.at, &label, ink, &mut placed) {
            labelled.push(label);
        }
    }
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
