//! AB3 (Algo 3): the weighted-halo hover grammar both lenses share —
//! reference `refactor/research/v0134_ux/v4_grouping_and_labels/`
//! (`algos34.py` / `render3.py`). At rest every multi-city hub carries a
//! subtle √-weighted halo ring ([`halo_radius`] idle: `3.0 + 0.8·√total`,
//! clamped so nearby hubs never clash); hovering a cluster blooms the full
//! weighted halo (`7.0 + 1.35·√total`) over a faint focus halo, fans crisp
//! silver hairline **sub-lines** from the hub center toward each member
//! city's true screen bearing (relaxed minimally when two members crowd
//! within [`SUB_MIN_SEP`] or sit coincident, each ending past the ring in a
//! small tip dot), dims every other trunk / hub / marker to the quiet
//! [`FOCUS_DIM_INK`] background tier, and parks the anchored metro roster
//! in the first slot ([`roster_slot`]) that clears the hub, its sub-lines
//! and every marker — never obscuring any of them.
//!
//! Every seam here is pure (no ui, no state) except the three thin painters,
//! so the halo contract stays unit-testable (the `hover` precedent) and both
//! lenses ride one source. Monochrome discipline: the halo / sub-line inks
//! are the existing silver tier, the focus floor is [`theme::GUIDE_PRIMARY`]
//! — no new ink, no color.
//!
//! W3: the idle grammar scales per lens — [`idle_halo_radius`] /
//! [`idle_halo_layout`] / [`paint_idle_halos`] take a lens scale: the full
//! sheet + the globe ride [`HALO_SCALE_FULL`] (bit-identical to the tune the
//! √ grammar was calibrated at), the compact embedded mini-map rides
//! [`HALO_SCALE_COMPACT`] so the heaviest ring stays subtle over the ~118px
//! body (the shared base term keeps every ring clear of the hub marker).

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::{
    theme,
    widgets::global_network::{clusters, label_node},
};

use super::world::ARC_SOFT;

/// Idle halo base radius (px): the small resting ring the study keeps so
/// nearby hub pairs (Bay↔SoCal / NY↔DC) never clash at world scale.
pub const HALO_R0: f32 = 3.0;
/// Idle √-weight coefficient (px per `√connections`).
pub const HALO_IDLE_K: f32 = 0.8;
/// Idle halo clamp (px): a huge metro's ring never balloons into a clash —
/// the weight story keeps reading (the task's "clamped cleanly" bound).
pub const HALO_IDLE_MAX: f32 = 9.0;
/// Hovered halo base radius (px) — the bloom's full weighted ring.
pub const HALO_HOT_R0: f32 = 7.0;
/// Hovered √-weight coefficient (px per `√connections`).
pub const HALO_HOT_K: f32 = 1.35;
/// Hovered halo clamp (px).
pub const HALO_HOT_MAX: f32 = 18.0;
/// Minimum angular separation (degrees) between two sub-lines: members
/// crowding within it (or coincident) relax minimally to stay distinct
/// while every sub-line keeps its true direction as long as it can.
pub const SUB_MIN_SEP: f32 = 20.0;
/// Sub-line length floor (px) beyond the halo ring.
pub const SUB_LEN_BASE: f32 = 9.0;
/// Sub-line length per connection (px) — the tick weights by count.
pub const SUB_LEN_K: f32 = 0.5;
/// Sub-line start gap (px) past the halo ring (the tick never touches it).
pub const SUB_START_GAP: f32 = 2.0;
/// Tip-dot radius (px): the small white dot capping each sub-line.
pub const SUB_TIP_R: f32 = 1.5;
/// Minimum clear space (px) between two idle halo rings (the layout guard).
pub const HALO_CLEAR: f32 = 4.0;
/// Hub-marker footprint (px) an idle halo must never swallow (the r2 lock
/// ring's 5.5px radius).
pub const HALO_MARKER_R: f32 = 5.5;
/// The focus-dim ink (AB3): while a multi-city cluster owns the pointer,
/// every other trunk / hub / marker steps down to this quiet background
/// tier (`#4D4D4D` — one step below the dim-not-hide `#5C5C5C`), so the
/// hovered cluster pops cleanly without introducing any color.
pub const FOCUS_DIM_INK: Color32 = theme::GUIDE_PRIMARY;
/// W3: the full-sheet lens scale — the 2D map + the globe ride `1.0`, the
/// tune the √ grammar was calibrated at (idle: `3.0 + 0.8·√total`, clamped
/// at [`HALO_IDLE_MAX`]).
pub const HALO_SCALE_FULL: f32 = 1.0;
/// W3: the compact embedded lens's idle-halo tune — the ~360×118px mini-map
/// body is a fraction of the full sheet's, so the weight term + clamp ride
/// `0.7×` (heaviest ring 7.2px instead of 9.0) while the shared base term
/// stays verbatim: the base is the marker-hug floor (every ring clears the
/// 3px hub marker ring — the shared px marker grammar at every lens scale),
/// and the compressed weight band keeps more rings drawable at the compact
/// scale's denser hub spacing (the clash guard skips less).
pub const HALO_SCALE_COMPACT: f32 = 0.7;

/// The weighted halo ring radius (px) for a cluster's aggregated connection
/// count: √-scaled so weight reads at a glance without the busiest metro
/// ballooning to four times a mid one's area. Idle: `3.0 + 0.8·√total`
/// clamped to [`HALO_IDLE_MAX`] (nearby hubs never clash); hovered:
/// `7.0 + 1.35·√total` clamped to [`HALO_HOT_MAX`] (the bloom dominates
/// the focus floor without eating the lens).
pub fn halo_radius(total: usize, hovered: bool) -> f32 {
    let root = (total as f32).sqrt();
    if hovered {
        (HALO_HOT_R0 + HALO_HOT_K * root).min(HALO_HOT_MAX)
    } else {
        (HALO_R0 + HALO_IDLE_K * root).min(HALO_IDLE_MAX)
    }
}

/// W3: the idle halo ring radius (px) at a lens scale — the shared √ grammar
/// with the weight term + clamp riding `scale` while the base term stays
/// verbatim (the base is the marker-hug floor: every ring clears the 3px hub
/// marker ring at every lens scale). [`HALO_SCALE_FULL`] is bit-identical to
/// [`halo_radius`]'s idle tier; [`HALO_SCALE_COMPACT`] compresses the weight
/// band for the compact embedded mini-map.
pub fn idle_halo_radius(total: usize, scale: f32) -> f32 {
    let root = (total as f32).sqrt();
    let max = HALO_R0 + (HALO_IDLE_MAX - HALO_R0) * scale;
    (HALO_R0 + HALO_IDLE_K * scale * root).min(max)
}

/// The screen-space bearing hub → `p` (degrees, `0°` = east, clockwise with
/// the screen's y-down axis — the study's `bearing_deg` grammar).
pub fn bearing_deg(hub: Pos2, p: Pos2) -> f32 {
    (p - hub).angle().to_degrees().rem_euclid(360.0)
}

/// Angular separation (degrees) between two bearings, in `[0, 180]`.
fn sep_deg(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// One radiating sub-line around a hovered hub (degrees / px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubLine {
    /// The bearing from the hub center (degrees, 0° = east, clockwise).
    pub bearing: f32,
    /// The line's length (px) beyond the halo ring's start gap.
    pub length: f32,
}

/// The hovered cluster's sub-line fan: one hairline per member city
/// (excluding the hub), radiating from the hub center toward each member's
/// **true screen bearing**. The busiest member (ties → marker order) anchors
/// at its true bearing; each following member keeps its true bearing while
/// it clears every placed sub-line by [`SUB_MIN_SEP`], else it is pushed to
/// the nearest free angle (the *minimal* relaxation — coincident members
/// anchor east, since a zero-length bearing has no true direction). The
/// separation scales down to `360°/n` when the crowd exceeds the circle, so
/// every sub-line stays distinct at any cluster size. Length weights by
/// connection count (`9 + 0.5·count`, the study's tick grammar).
pub fn sub_line_fan(hub: Pos2, members: &[(usize, Pos2, usize)]) -> Vec<SubLine> {
    let mut order: Vec<&(usize, Pos2, usize)> = members.iter().collect();
    order.sort_by_key(|&&(i, _, c)| (std::cmp::Reverse(c), i));
    let sep = SUB_MIN_SEP.min(360.0 / order.len().max(1) as f32);
    let mut placed: Vec<f32> = Vec::new();
    let mut out = Vec::new();
    for &(_, p, count) in order.iter().copied() {
        let delta = p - hub;
        // A coincident member (zero-length delta) has no true bearing — it
        // anchors east and the relaxation keeps it distinct.
        let anchor = if delta.length() > 0.5 {
            bearing_deg(hub, p)
        } else {
            0.0
        };
        let mut b = anchor;
        if placed.iter().any(|&o| sep_deg(b, o) < sep) {
            let mut free: Vec<f32> = Vec::new();
            for &o in &placed {
                for s in [sep, -sep] {
                    let cand = (o + s).rem_euclid(360.0);
                    if placed.iter().all(|&q| sep_deg(cand, q) >= sep - 1e-3) {
                        free.push(cand);
                    }
                }
            }
            if let Some(best) = free
                .iter()
                .min_by(|a, c| sep_deg(**a, anchor).total_cmp(&sep_deg(**c, anchor)))
            {
                b = *best;
            }
        }
        placed.push(b);
        out.push(SubLine {
            bearing: b,
            length: SUB_LEN_BASE + SUB_LEN_K * count as f32,
        });
    }
    out
}

/// The idle halo layout: one ring per multi-city entry (`(hub position,
/// aggregated connections)`), in entry order, at the lens scale `scale`
/// (W3: [`idle_halo_radius`] — [`HALO_SCALE_FULL`] verbatim,
/// [`HALO_SCALE_COMPACT`] for the compact mini-map). An entry skips honestly
/// when its ring would clash with another cluster's ring (within
/// [`HALO_CLEAR`]) or swallow its hub marker (within [`HALO_MARKER_R`]) —
/// nearby hubs never collide; the weight story still rides the hover bloom +
/// the ledger.
pub fn idle_halo_layout(entries: &[(Pos2, usize)], scale: f32) -> Vec<(Pos2, f32)> {
    let radii: Vec<f32> = entries
        .iter()
        .map(|&(_, t)| idle_halo_radius(t, scale))
        .collect();
    let mut out: Vec<(Pos2, f32)> = Vec::new();
    for (i, &(at, _)) in entries.iter().enumerate() {
        let r = radii[i];
        let clash = (0..entries.len()).any(|j| {
            if j == i {
                return false;
            }
            let d = (at - entries[j].0).length();
            d < r + radii[j] + HALO_CLEAR || d < r + HALO_MARKER_R
        });
        if !clash {
            out.push((at, r));
        }
    }
    out
}

/// The AB3 focus gate + idle halo entries for one frame (both lenses ride
/// this one source): the focus layer opens only when the hovered marker sits
/// in a multi-city cluster (`hot` = the hovered plan index, `None` = no
/// pointer target); the entries cover every *other* multi-city hub —
/// `(hub position, aggregated total)` via `at` — so the focused hub's idle
/// ring yields to its bloom and isolated markers never carry a ring.
pub fn focus_and_idle_halos(
    dense: &clusters::DenseGroups,
    hot: Option<usize>,
    at: impl Fn(usize) -> Pos2,
) -> (Option<usize>, Vec<(Pos2, usize)>) {
    let focus = hot.filter(|&h| dense.cluster_roster(h).is_some());
    // `cluster_size` / `cluster_total` ride the marker index — the cluster's
    // hub is the read handle for its id.
    let entries = (0..dense.cluster_count())
        .filter(|&id| dense.cluster_size(dense.cluster_hub(id)) >= 2)
        .filter(|&id| focus.is_none_or(|h| dense.cluster(h) != id))
        .map(|id| {
            let hub = dense.cluster_hub(id);
            (at(hub), dense.cluster_total(hub))
        })
        .collect();
    (focus, entries)
}

/// The roster panel's anchor side (the hairline leader's origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotSide {
    /// Left of the hub (the leader runs from the box's right edge).
    Left,
    /// Right of the hub.
    Right,
    /// Above the hub.
    Up,
    /// Below the hub.
    Down,
}

/// One anchored roster placement: the panel's top-left + its leader side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RosterSlot {
    /// The panel's top-left corner (screen px).
    pub min: Pos2,
    /// The side the hairline leader rides to the halo ring.
    pub side: SlotSide,
}

/// The anchored roster placement (AB3): the first of **L → R → U → D**
/// whose panel box (`panel` wide/tall, parked `reach` px from the hub) stays
/// inside `body` (2px margin) and clears every `avoid` rect (the marker
/// footprints + the home readout), so the roster never obscures the hub,
/// its sub-lines (all inside `reach`) or a neighbouring marker. `None` =
/// every slot is blocked — the roster skips honestly (the sub-lines, halo
/// and ledger still carry the story).
pub fn roster_slot(
    hub: Pos2,
    reach: f32,
    panel: Vec2,
    body: Rect,
    avoid: &[Rect],
) -> Option<RosterSlot> {
    let (bw, bh) = (panel.x, panel.y);
    let candidates = [
        (
            SlotSide::Left,
            Pos2::new(hub.x - reach - bw, hub.y - bh / 2.0),
        ),
        (SlotSide::Right, Pos2::new(hub.x + reach, hub.y - bh / 2.0)),
        (
            SlotSide::Up,
            Pos2::new(hub.x - bw / 2.0, hub.y - reach - bh),
        ),
        (SlotSide::Down, Pos2::new(hub.x - bw / 2.0, hub.y + reach)),
    ];
    candidates
        .into_iter()
        .find(|&(_, min)| {
            let box_r = Rect::from_min_size(min, panel);
            let inside = box_r.min.x >= body.min.x + 2.0
                && box_r.max.x <= body.max.x - 2.0
                && box_r.min.y >= body.min.y + 2.0
                && box_r.max.y <= body.max.y - 2.0;
            inside && !avoid.iter().any(|a| a.intersects(box_r))
        })
        .map(|(side, min)| RosterSlot { min, side })
}

/// The roster panel's size (px) — the shared sharp-tooltip grammar
/// (`viz::paint_tooltip`): the widest line (+16px pads) over one 13px row
/// per line (+10px), the header measured at the tag face, the rows at micro.
pub fn roster_panel_size(ctx: &egui::Context, lines: &[String]) -> Vec2 {
    let name_font = theme::exo(theme::TAG_SIZE);
    let meta_font = theme::exo(theme::MICRO_SIZE);
    let mut w: f32 = 0.0;
    for (i, line) in lines.iter().enumerate() {
        let font = if i == 0 {
            name_font.clone()
        } else {
            meta_font.clone()
        };
        w = w.max(crate::widgets::processes::measure(ctx, font, line));
    }
    Vec2::new(w + 16.0, lines.len() as f32 * 13.0 + 10.0)
}

/// The idle weighted halos: a subtle √-weighted silver ring around each
/// multi-city hub (the rest tier), at the lens scale `scale` (W3:
/// [`HALO_SCALE_FULL`] for the full sheet + the globe,
/// [`HALO_SCALE_COMPACT`] for the compact embedded mini-map). Under an
/// active hover focus the non-hovered clusters' rings step down to
/// [`FOCUS_DIM_INK`] with their trunks and markers (the focus floor), so the
/// hovered hub pops cleanly.
pub fn paint_idle_halos(
    painter: &egui::Painter,
    entries: &[(Pos2, usize)],
    focus: bool,
    scale: f32,
) {
    let ink = if focus { FOCUS_DIM_INK } else { ARC_SOFT };
    for (at, r) in idle_halo_layout(entries, scale) {
        painter.circle_stroke(at, r, Stroke::new(1.0, ink));
    }
}

/// The hovered cluster's bloom layer: the full √-weighted halo ring over a
/// faint focus halo (one step outside, the study's 0.35-opacity tier), then
/// the sub-line fan — one crisp silver hairline per member city radiating at
/// its (relaxed) true bearing from past the halo ring, each ending in a
/// small white tip dot.
pub fn paint_hover_bloom(painter: &egui::Painter, hub: Pos2, r_halo: f32, fan: &[SubLine]) {
    painter.circle_stroke(hub, r_halo + 5.0, Stroke::new(1.0, theme::GUIDE_PRIMARY));
    painter.circle_stroke(hub, r_halo, Stroke::new(1.4, ARC_SOFT));
    for s in fan {
        let dir = Vec2::angled(s.bearing.to_radians());
        let start = hub + dir * (r_halo + SUB_START_GAP);
        let end = hub + dir * (r_halo + SUB_START_GAP + s.length);
        painter.line_segment([start, end], Stroke::new(1.0, ARC_SOFT));
        painter.circle_filled(end, SUB_TIP_R, theme::PRIMARY);
    }
}

/// The anchored metro roster panel: the sharp tooltip grammar (BG fill +
/// 1px frame + bright header over dim member lines, `viz::paint_tooltip`'s
/// exact readout) parked at the [`roster_slot`] that clears the hub, its
/// sub-lines and every marker, with a hairline leader from the panel edge to
/// the halo ring.
#[allow(clippy::too_many_arguments)]
pub fn paint_roster_panel(
    ui: &mut egui::Ui,
    slot: RosterSlot,
    panel: Vec2,
    r_halo: f32,
    hub: Pos2,
    lines: &[String],
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let box_r = Rect::from_min_size(slot.min, panel);
    painter.rect_filled(box_r, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        box_r,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::INK_DIM),
        StrokeKind::Middle,
    );
    // The leader: panel edge → halo ring edge, along the slot's axis.
    let (a, b) = match slot.side {
        SlotSide::Left => (
            Pos2::new(box_r.max.x, hub.y),
            Pos2::new(hub.x - r_halo - 2.0, hub.y),
        ),
        SlotSide::Right => (
            Pos2::new(box_r.min.x, hub.y),
            Pos2::new(hub.x + r_halo + 2.0, hub.y),
        ),
        SlotSide::Up => (
            Pos2::new(hub.x, box_r.max.y),
            Pos2::new(hub.x, hub.y - r_halo - 2.0),
        ),
        SlotSide::Down => (
            Pos2::new(hub.x, box_r.min.y),
            Pos2::new(hub.x, hub.y + r_halo + 2.0),
        ),
    };
    painter.line_segment([a, b], Stroke::new(1.0, theme::GUIDE_PRIMARY));
    let name_font = theme::exo(theme::TAG_SIZE);
    let meta_font = theme::exo(theme::MICRO_SIZE);
    let mut y = box_r.min.y + 5.0;
    for (i, line) in lines.iter().enumerate() {
        let (font, ink) = if i == 0 {
            (name_font.clone(), theme::PRIMARY)
        } else {
            (meta_font.clone(), theme::INK_SUB)
        };
        label_node(ctx, line);
        painter.text(
            Pos2::new(box_r.min.x + 8.0, y + 6.0),
            Align2::LEFT_CENTER,
            line,
            font,
            ink,
        );
        y += 13.0;
    }
}
