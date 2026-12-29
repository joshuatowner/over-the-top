//! The GN4 quiet-label pass (AB2 grammar, split out of [`super::world`] for
//! the line budget): the marker-spread label slots, the wide-clearance
//! declutter and the tally-priority cc-label budget — the static map text is
//! the bare 2-letter country code, nothing else (no count badges, no city
//! names; those ride the hover tooltip + the ledger). AB3: under a
//! multi-city hover focus the non-hot labels step down to the quiet
//! [`halo::FOCUS_DIM_INK`] background tier with their trunks and markers.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};

use crate::{
    theme,
    widgets::{
        global_network::{clusters, label_node, GlobalNetworkState},
        processes,
    },
};

use super::{arc_style, est_tally, halo::FOCUS_DIM_INK, world::marker_box, ArcPlan};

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
/// carries every cc), never a fused clump. AB3: `focus` steps the non-hot
/// labels down to the quiet background ink while a multi-city cluster owns
/// the pointer.
#[allow(clippy::too_many_arguments)]
pub(super) fn place_cc_labels(
    ui: &mut egui::Ui,
    body: Rect,
    plan: &[ArcPlan],
    home: Pos2,
    state: &GlobalNetworkState,
    hot_of: &dyn Fn(usize) -> bool,
    dense: &clusters::DenseGroups,
    focus: bool,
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
        let ink = if focus && !hot_of(i) {
            FOCUS_DIM_INK
        } else {
            arc_style(arc.crisp, hot_of(i)).0
        };
        if place_cc_label(ui, body, arc.at, &arc.cc, ink, &mut placed) {
            labelled.push(&arc.cc);
        }
    }
}
