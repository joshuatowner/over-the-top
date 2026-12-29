//! AL5/T9: the alerts drawer — the click-to-expand monochrome dropdown
//! under the unified title bar's alerts chip (the `08_alerts_bar_r2`
//! expanded reference, refined to the AL3 sharp grammar).
//!
//! The drawer is right-anchored under the bar band ([`layout::TOP_BAR_HEIGHT`])
//! at the r2 504px height with a sharp rectilinear drop shadow (+4/+4,
//! black 28%), the exact [`theme::BG`] fill and a 1px [`theme::GUIDE_PRIMARY`]
//! frame — the r2 `#262626`/rounded grammar is retired per the P0.1 corner
//! discipline (0px corners everywhere). Its width starts at the r2 705px,
//! but the left edge seats on the nearest boundary of the live panel layout
//! (AD-4 — [`drawer_rect`]), so the overlay reads placed against the panel
//! grid; the interior scales with the resolved width. Three columns speak
//! the refined bar tones:
//!
//! - **ACTIVE** — firing cards (crit = the only red: `#c40606` frame + LED +
//!   left bar; warn = quiet frame; acknowledged = quiet + `ACKD` chip),
//!   cooldown rows (hollow LED + re-fire suppression readout) and dormant
//!   rows (dim, "never fires" story) + the sink note.
//! - **RECENT HISTORY** — the `recent_history()` ring newest-first with
//!   sharp 4px glyph squares (filled red = fired crit, filled sub = fired
//!   warn, hollow = resolved), UTC stamps and the capped/in-memory notes.
//! - **QUICK RULES** — the live rule ledger (id + condition + sharp on/off
//!   toggle → `set_enabled`) over the `SEND TEST ALERT` / `RELOAD RULES`
//!   sharp button band and the merge-by-id note.
//!
//! The app owns every text string (the E19 §12 grammar — like
//! [`crate::widgets::header`]); this module lays out and paints the
//! [`DrawerFrame`] it is handed and reports the [`DrawerHit`]s. Overflow is
//! measure-and-stop with an honest `+N MORE` note per column (the bar's
//! overflow contract — never fake rows).

mod columns;
mod model;
mod paint;

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::{layout, widgets::processes};

pub use model::{ActiveKind, ActiveRow, DrawerFrame, DrawerHit, HistoryGlyph, HistoryRow, RuleRow};
pub use paint::paint_drawer;

#[cfg(test)]
mod tests;

/// The r2 drawer geometry: 705×504 (clamped to the screen minus margins).
pub const DRAWER_W: f32 = 705.0;
pub const DRAWER_H: f32 = 504.0;
/// Right/bottom margin — the r2 corner grammar (independent of the bar's
/// rail inset, which tracks the dashboard's lattice margin).
pub const MARGIN: f32 = 14.0;

// ── Interior layout (drawer-local, r2-derived; refined type scale) ────────

/// Content inset from the drawer edges (r2: 17.5 → 18).
const PAD: f32 = 18.0;
/// The `ALERTS & RULES` title baseline (r2: local 22.5 → 24).
const TITLE_BASELINE: f32 = 24.0;
/// The hairline under the header band (r2: local 36).
const HDR_HLINE_Y: f32 = 36.0;
/// The column-header baseline (r2: local 55.5 → 56).
const COL_HDR_BASELINE: f32 = 56.0;
/// The column separators' top (r2: local 47.5 → 48).
const SEP_TOP: f32 = 48.0;
/// The first row's top (r2: local 68).
const BODY_TOP: f32 = 68.0;
/// The footer hairline sits `FOOTER_HLINE_GAP` above the drawer's bottom
/// edge (r2: 496.5 of 503 → 40).
const FOOTER_HLINE_GAP: f32 = 40.0;
/// The footer text baseline sits `FOOTER_TEXT_GAP` above the bottom (r2).
const FOOTER_TEXT_GAP: f32 = 20.0;
/// The vertical gap between ACTIVE-column rows/cards (r2: 20).
const ROW_GAP: f32 = 20.0;
/// A firing card's height (r2: 96).
const CARD_H: f32 = 96.0;
/// A cooldown/dormant row's height (r2: 52).
const ROW_H: f32 = 52.0;
/// The RECENT HISTORY row pitch (r2: 26).
const HISTORY_PITCH: f32 = 26.0;
/// The QUICK RULES row pitch (r2: 52).
const RULE_PITCH: f32 = 52.0;
/// The column separators' local x (r2: 222 / 474).
const COL_SEP_X: [f32; 2] = [222.0, 474.0];
/// The space reserved at each column's bottom for its note (2 note lines +
/// slack).
const NOTE_RESERVE: f32 = 40.0;
/// The action button band (two 22px buttons + 8px gap) + its top gap.
const BUTTON_BAND: f32 = 62.0;
/// The note line height (CAP_SIZE text, 12px leading).
const NOTE_LINE_H: f32 = 12.0;

/// The pure drawer rect: right-anchored at [`MARGIN`], top edge flush under
/// the bar band, clamped to the screen (the hit rects stay inside it).
/// AD-4: the left edge seats collinear with the nearest vertical boundary
/// of the live `panels` layout — the overlay reads placed against the
/// panel grid instead of parked mid-panel at an arbitrary inset — and the
/// width flexes to the anchor (the interior scales with the resolved
/// width, so the drawer never escapes its frame).
pub fn drawer_rect(screen: Rect, panels: &[(layout::Panel, Rect)]) -> Rect {
    let right = screen.max.x - MARGIN;
    let w = DRAWER_W.min((screen.width() - 2.0 * MARGIN).max(0.0));
    let h = DRAWER_H.min((screen.height() - layout::TOP_BAR_HEIGHT - MARGIN).max(0.0));
    let left = snap_left_to_panel_edge(right - w, right, panels);
    Rect::from_min_size(
        Pos2::new(left, layout::TOP_BAR_HEIGHT),
        Vec2::new(right - left, h),
    )
}

/// The nearest vertical panel boundary to `x` (AD-4), clamped into the
/// drawer's frame margins. A boundary only qualifies when at least one
/// lattice cell of drawer remains to its right (no sliver drawers); with
/// no qualifying boundary — or no panels at all — the natural
/// right-anchored [`DRAWER_W`] inset stands.
fn snap_left_to_panel_edge(x: f32, right: f32, panels: &[(layout::Panel, Rect)]) -> f32 {
    let mut best = x;
    let mut best_dist = f32::INFINITY;
    for (_, rect) in panels {
        for edge in [rect.left(), rect.right()] {
            let dist = (edge - x).abs();
            if dist < best_dist && right - edge >= layout::LATTICE {
                best = edge;
                best_dist = dist;
            }
        }
    }
    best.clamp(MARGIN, right - MARGIN)
}

/// The resolved drawer layout: every painted row's top and every clickable
/// target's rect, computed once so the painter and the hit tests share one
/// flow (no divergence between "what was painted" and "what is clickable").
#[derive(Debug, Clone)]
pub struct DrawerLayout {
    /// The drawer's outer rect (the shadow sits +4/+4 behind it).
    pub drawer: Rect,
    /// The header `×` hit (18×18 around the r2 10×10 cross).
    pub close: Rect,
    /// The three columns' content x (left edge).
    pub col_x: [f32; 3],
    /// The three columns' content right edge.
    pub col_right: [f32; 3],
    /// The two column separators' absolute x (scaled with the clamped
    /// width — the painter and the layout share one geometry).
    pub sep_x: [f32; 2],
    /// The first row's top (screen y).
    pub body_top: f32,
    /// The footer hairline's y.
    pub footer_hline_y: f32,
    /// The footer text baseline's y.
    pub footer_text_y: f32,
    /// Each fitted ACTIVE row's top — a prefix of `frame.active` (the rest
    /// overflow into the `+N MORE` note).
    pub active_ys: Vec<f32>,
    /// Each fitted HISTORY row's top.
    pub history_ys: Vec<f32>,
    /// Each fitted RULES row's top.
    pub rule_ys: Vec<f32>,
    /// Per `frame.active` entry: the ACK chip's rect — `Some` only for
    /// fitted firing rows (the app indexes [`DrawerHit::Ack`] straight into
    /// `frame.active`).
    pub ack_rects: Vec<Option<Rect>>,
    /// Per `frame.active` entry: the SNOOZE chip's rect (T9) — `Some` only
    /// for fitted firing rows, seated right of the ACK chip.
    pub snooze_rects: Vec<Option<Rect>>,
    /// Per `frame.rules` entry: the on/off toggle's rect — `Some` only for
    /// fitted rows.
    pub rule_toggles: Vec<Option<Rect>>,
    /// The `SEND TEST ALERT` button.
    pub test_rect: Rect,
    /// The `RELOAD RULES` button.
    pub reload_rect: Rect,
    /// The footer editor link's hit rect.
    pub editor_link: Rect,
}

/// Resolve the full layout for `frame` on `screen` (measures the text the
/// hit rects depend on — the ACK chip and the editor link). `panels` is
/// the live layout's panel rects — the drawer's left edge seats on their
/// nearest boundary (AD-4); an empty slice keeps the natural inset.
pub fn layout_for(
    ctx: &egui::Context,
    screen: Rect,
    frame: &DrawerFrame<'_>,
    panels: &[(layout::Panel, Rect)],
) -> DrawerLayout {
    let drawer = drawer_rect(screen, panels);
    let close = Rect::from_center_size(
        Pos2::new(
            drawer.max.x - PAD - 3.5,
            drawer.top() + TITLE_BASELINE - 4.5,
        ),
        Vec2::splat(18.0),
    );
    // The r2 separators scale with the clamped width: each column keeps its
    // share of the interior (scale = 1 on the reference 705px drawer).
    let inner = (drawer.width() - 2.0 * PAD).max(0.0);
    let scale = inner / (DRAWER_W - 2.0 * PAD);
    let sep_x = [
        drawer.left() + COL_SEP_X[0] * scale,
        drawer.left() + COL_SEP_X[1] * scale,
    ];
    let col_x = [drawer.left() + PAD, sep_x[0] + 8.0, sep_x[1] + 8.0];
    let col_right = [sep_x[0] - 4.0, sep_x[1] - 4.0, drawer.right() - PAD];
    let body_top = drawer.top() + BODY_TOP;
    let footer_hline_y = drawer.bottom() - FOOTER_HLINE_GAP;
    let footer_text_y = drawer.bottom() - FOOTER_TEXT_GAP;
    let limit = footer_hline_y - 8.0 - NOTE_RESERVE;

    // ACTIVE: greedy flow of cards (firing) / rows (snoozed, cooldown,
    // dormant).
    let (active_ys, ack_rects, snooze_rects) =
        layout_active_column(ctx, frame, col_x[0], body_top, limit);

    // HISTORY: uniform-pitch rows.
    let history_ys = layout_history_flow(frame.history.len(), body_top, limit);

    // RULES: uniform-pitch rows with the button band + note reserved below.
    let avail = limit - body_top - 10.0 - BUTTON_BAND;
    let n = frame
        .rules
        .len()
        .min((avail / RULE_PITCH).max(0.0) as usize);
    let rule_ys: Vec<f32> = (0..n).map(|i| body_top + i as f32 * RULE_PITCH).collect();
    let rule_toggles: Vec<Option<Rect>> = frame
        .rules
        .iter()
        .enumerate()
        .map(|(i, _)| {
            if i < n {
                Some(Rect::from_min_size(
                    Pos2::new(col_right[2] - 24.0, rule_ys[i] + 4.0),
                    Vec2::new(24.0, 12.0),
                ))
            } else {
                None
            }
        })
        .collect();
    let button_y = body_top + n as f32 * RULE_PITCH + 10.0;
    // The buttons keep the r2 132px width while the (scaled) column allows
    // it; narrower drawers shrink them rather than escape the frame.
    let btn_w = (col_right[2] - col_x[2]).clamp(0.0, 132.0);
    let test_rect = Rect::from_min_size(Pos2::new(col_x[2], button_y), Vec2::new(btn_w, 22.0));
    let reload_rect =
        Rect::from_min_size(Pos2::new(col_x[2], button_y + 30.0), Vec2::new(btn_w, 22.0));

    // The footer editor link: the measured text + a click pad.
    let link_w = processes::measure(
        ctx,
        crate::theme::exo(crate::theme::CAP_SIZE),
        EDITOR_LINK_TEXT,
    ) + 6.0;
    let editor_link = Rect::from_min_size(
        Pos2::new(col_x[0], footer_text_y - 11.0),
        Vec2::new(link_w, 18.0),
    );

    DrawerLayout {
        drawer,
        close,
        col_x,
        col_right,
        sep_x,
        body_top,
        footer_hline_y,
        footer_text_y,
        active_ys,
        history_ys,
        rule_ys,
        ack_rects,
        snooze_rects,
        rule_toggles,
        test_rect,
        reload_rect,
        editor_link,
    }
}

/// The ACTIVE column's greedy flow: each firing card ([`CARD_H`]) or
/// snoozed/cooldown/dormant row ([`ROW_H`]) + [`ROW_GAP`] while it fits
/// above `limit`; the firing rows also get their ACK + SNOOZE chips' hit
/// rects (the chips' painted width formula — the click targets never
/// diverge from the paint). Rows past the fit get no entry (the drawer is
/// honest about overflow).
fn layout_active_column(
    ctx: &egui::Context,
    frame: &DrawerFrame<'_>,
    col_x0: f32,
    body_top: f32,
    limit: f32,
) -> (Vec<f32>, Vec<Option<Rect>>, Vec<Option<Rect>>) {
    let (mut active_ys, mut ack_rects, mut snooze_rects) = (Vec::new(), Vec::new(), Vec::new());
    let mut y = body_top;
    for row in frame.active {
        let h = if row.kind.is_firing() { CARD_H } else { ROW_H };
        if y + h > limit {
            break;
        }
        if row.kind.is_firing() {
            let body = crate::theme::exo(crate::theme::MICRO_SIZE);
            let ack_w = processes::measure(ctx, body.clone(), "ACK") + 24.0;
            let ack =
                Rect::from_min_size(Pos2::new(col_x0 + 12.0, y + 68.0), Vec2::new(ack_w, 18.0));
            let snooze_w = processes::measure(ctx, body, "SNOOZE") + 24.0;
            let snooze = Rect::from_min_size(
                Pos2::new(ack.max.x + 6.0, y + 68.0),
                Vec2::new(snooze_w, 18.0),
            );
            ack_rects.push(Some(ack));
            snooze_rects.push(Some(snooze));
        } else {
            ack_rects.push(None);
            snooze_rects.push(None);
        }
        active_ys.push(y);
        y += h + ROW_GAP;
    }
    ack_rects.resize(frame.active.len(), None);
    snooze_rects.resize(frame.active.len(), None);
    (active_ys, ack_rects, snooze_rects)
}

/// The HISTORY column's uniform-pitch flow (the row's text sits 8px below
/// its top — the 6px slack keeps the last row's glyphs clear of `limit`).
fn layout_history_flow(count: usize, body_top: f32, limit: f32) -> Vec<f32> {
    let mut history_ys = Vec::new();
    let mut y = body_top;
    for _ in 0..count {
        if y + HISTORY_PITCH - 6.0 > limit {
            break;
        }
        history_ys.push(y);
        y += HISTORY_PITCH;
    }
    history_ys
}

/// The footer editor link's text (fixed chrome — the app's `OpenEditor`
/// dispatch opens the Settings rule editor section).
pub const EDITOR_LINK_TEXT: &str = "FULL EDITOR: SETTINGS · ALERT RULES";
