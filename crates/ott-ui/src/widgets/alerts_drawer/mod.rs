//! P3 (v0.13.10 Part 2): the alerts drawer — the floating Var 4B event
//! feed card under the unified title bar's alert group.
//!
//! Var 4B's connection grammar (the approved
//! `v0139_design/alerts_mocks/alerts_opt4_r3_4vars.png` reference): a
//! cleanly detached card seated 8px below the 44px Top Bar band, right edge
//! under the alert icon ([`header::alerts_rect`]), a subtle dark drop
//! shadow and a crisp 1px `#4D4D4D` frame — zero stem line, zero pointer.
//! The interior is a pure event feed:
//!
//! - **FIRED** — firing rows pinned on top: sharp 4px LED + rule title +
//!   the unmistakable severity badge (crit = the only `#c40606`: filled red
//!   badge; warn = crisp bordered badge; acked = dim muted badge), the
//!   duration right-anchored, the detail line and the inline ACK chip
//!   below — generous symmetric row padding so nothing reads congested.
//! - **RECENTLY CLEARED** — under a clean 1px hairline, the ring newest
//!   first with monochrome filled/hollow glyph squares (never red); a
//!   clean `ALL QUIET — NOTHING FIRING` row stands in when nothing fires.
//! - **FOOTER** — the quiet `CONFIGURE RULES →` link (Settings is the only
//!   editing surface).
//!
//! The app owns every text string (the E19 §12 grammar — like
//! [`crate::widgets::header`]); this module lays out and paints the
//! [`DrawerFrame`] it is handed and reports the [`DrawerHit`]s. Overflow is
//! measure-and-stop with an honest `+N MORE` note (the bar's overflow
//! contract — never fake rows).

mod feed;
mod model;
mod paint;

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::{layout, widgets::header};

pub use model::{ActiveKind, ActiveRow, DrawerFrame, DrawerHit, HistoryGlyph, HistoryRow};
pub use paint::paint_drawer;

#[cfg(test)]
mod tests;

/// The card's width — the mock's 400px feed card, clamped to the screen
/// margins.
pub const FEED_W: f32 = 400.0;
/// Var 4B: the clean 8px gap between the Top Bar band and the card top.
pub const BAR_GAP: f32 = 8.0;
/// Right/bottom clamp margin (the floating card keeps air off the screen
/// edges like every overlay).
pub const MARGIN: f32 = 14.0;

// ── Interior layout (drawer-local, mock-derived; the type scale pinned) ────

/// The header band (title + count chip + close cross).
pub const HEADER_H: f32 = 30.0;
/// A firing row's height — generous, symmetric padding (P3 note 4).
pub const ROW_H: f32 = 52.0;
/// The vertical gap between consecutive firing rows.
pub const ROW_GAP: f32 = 6.0;
/// Row line centers: line 1 (LED + title + badge + duration) and line 2
/// (detail + inline ACK chip).
pub const LINE1_DY: f32 = 16.0;
pub const LINE2_DY: f32 = 34.0;
/// The ALL-QUIET empty row's height.
pub const EMPTY_H: f32 = 34.0;
/// The gap between the firing block and the cleared divider hairline.
pub const DIVIDER_GAP: f32 = 8.0;
/// The `RECENTLY CLEARED` label band.
pub const CLEARED_LABEL_H: f32 = 18.0;
/// The cleared row pitch (the compact log's rhythm).
pub const CLEARED_PITCH: f32 = 18.0;
/// The footer band (hairline + the configure link).
pub const FOOTER_H: f32 = 26.0;
/// The horizontal inset inside the card (the mock's 12–14px padding).
pub const PAD: f32 = 14.0;
/// The honest overflow note's line-height reserve.
pub const MORE_NOTE_H: f32 = 22.0;

/// The pure drawer rect: right edge under the alert group's right edge,
/// top edge 8px below the bar band, clamped to the screen. The height is
/// content-driven — [`desired_h`] sizes the card to its rows, capped at the
/// screen.
pub fn drawer_rect(ctx: &egui::Context, screen: Rect, count: usize, height: f32) -> Rect {
    let right = header::alerts_rect(ctx, screen, count)
        .max
        .x
        .min(screen.max.x - MARGIN);
    let w = FEED_W.min((screen.width() - 2.0 * MARGIN).max(0.0));
    let h = height.min((screen.height() - layout::TOP_BAR_HEIGHT - BAR_GAP - MARGIN).max(0.0));
    let left = (right - w).max(screen.min.x + MARGIN);
    Rect::from_min_size(
        Pos2::new(left, screen.min.y + layout::TOP_BAR_HEIGHT + BAR_GAP),
        Vec2::new(w, h),
    )
}

/// The card's desired content height for the frame's row counts (the
/// clamped height may stop the flow short — the fit is honest either way).
pub fn desired_h(active_n: usize, history_n: usize) -> f32 {
    let cleared = if history_n == 0 {
        0.0
    } else {
        DIVIDER_GAP + CLEARED_LABEL_H + history_n as f32 * CLEARED_PITCH
    };
    let body = if active_n == 0 {
        EMPTY_H + cleared
    } else {
        active_n as f32 * ROW_H + (active_n as f32 - 1.0) * ROW_GAP + cleared
    };
    HEADER_H + body + FOOTER_H
}

/// The resolved drawer layout: every painted row's top and every clickable
/// target's rect, computed once so the painter and the hit tests share one
/// flow (no divergence between "what was painted" and "what is clickable").
#[derive(Debug, Clone)]
pub struct DrawerLayout {
    /// The card's outer rect (the shadow sits +4/+4 behind it).
    pub drawer: Rect,
    /// The header `×` hit (18×18 around the 10×10 cross).
    pub close: Rect,
    /// Each fitted firing row's top (a prefix of `frame.active`; the rest
    /// overflow into the `+N MORE` note).
    pub active_ys: Vec<f32>,
    /// Per `frame.active` entry: the ACK chip's rect — `Some` only for
    /// fitted unacked firing rows (the app indexes [`DrawerHit::Ack`]
    /// straight into `frame.active`).
    pub ack_rects: Vec<Option<Rect>>,
    /// The `+N MORE` note's top, when the firing flow overflowed.
    pub more_note_y: Option<f32>,
    /// The ALL-QUIET empty row's top (the no-firing story).
    pub empty_y: Option<f32>,
    /// The cleared divider hairline's y (None when the header hairline
    /// already carries the line — the empty feed).
    pub divider_y: Option<f32>,
    /// The `RECENTLY CLEARED` label's center y.
    pub label_y: Option<f32>,
    /// Each fitted cleared row's top.
    pub history_ys: Vec<f32>,
    /// The footer hairline's y.
    pub footer_hline_y: f32,
    /// The `CONFIGURE RULES →` link's hit rect.
    pub link_rect: Rect,
}

/// Resolve the full layout for `frame` on `screen` (measures the text the
/// hit rects depend on — the ACK chip and the configure link).
pub fn layout_for(ctx: &egui::Context, screen: Rect, frame: &DrawerFrame<'_>) -> DrawerLayout {
    let drawer = drawer_rect(
        ctx,
        screen,
        frame.count,
        desired_h(frame.active.len(), frame.history.len()),
    );
    let close = Rect::from_center_size(
        Pos2::new(drawer.max.x - PAD - 3.5, drawer.top() + HEADER_H / 2.0),
        Vec2::splat(18.0),
    );
    let body_top = drawer.top() + HEADER_H;
    let body_bottom = drawer.bottom() - FOOTER_H;
    let (active_ys, ack_rects, more_note_y) = fit_active(ctx, frame, drawer, body_top, body_bottom);
    let (empty_y, divider_y, label_y, history_ys) =
        fit_cleared(frame, body_top, &active_ys, more_note_y, body_bottom);

    let footer_hline_y = drawer.bottom() - FOOTER_H;
    let link_w = crate::widgets::processes::measure(
        ctx,
        crate::theme::exo(crate::theme::CAP_SIZE),
        CONFIGURE_LINK_TEXT,
    ) + 8.0;
    let link_rect = Rect::from_min_size(
        Pos2::new(drawer.left() + PAD - 4.0, footer_hline_y + 2.0),
        Vec2::new(link_w, FOOTER_H - 4.0),
    );

    DrawerLayout {
        drawer,
        close,
        active_ys,
        ack_rects,
        more_note_y,
        empty_y,
        divider_y,
        label_y,
        history_ys,
        footer_hline_y,
        link_rect,
    }
}

/// The firing flow: greedy [`ROW_H`] rows + [`ROW_GAP`] while they fit
/// above the cleared reserve; unacked firing rows also get their ACK chip's
/// hit rect (the chip's painted width formula — the click targets never
/// diverge from the paint). Overflow stops at the fit and reports `+N MORE`.
fn fit_active(
    ctx: &egui::Context,
    frame: &DrawerFrame<'_>,
    drawer: Rect,
    body_top: f32,
    body_bottom: f32,
) -> (Vec<f32>, Vec<Option<Rect>>, Option<f32>) {
    // The cleared section's reserve (divider + label + the compact rows,
    // capped at 4 for the flooded-block case) so a flooded firing block
    // can never push it out of the card.
    let cleared_reserve = if frame.history.is_empty() {
        0.0
    } else {
        DIVIDER_GAP + CLEARED_LABEL_H + frame.history.len().min(4) as f32 * CLEARED_PITCH
    };
    let limit = body_bottom - cleared_reserve;
    let cap = ((limit - body_top + ROW_GAP) / (ROW_H + ROW_GAP)).max(0.0) as usize;
    let overflow = frame.active.len() > cap;
    let limit = if overflow { limit - MORE_NOTE_H } else { limit };
    let ack_font = crate::theme::exo(crate::theme::CAP_SIZE);
    let ack_w = crate::widgets::processes::measure(ctx, ack_font, "ACK") + 16.0;
    let (mut ys, mut acks) = (Vec::new(), Vec::new());
    let mut y = body_top;
    for row in frame.active.iter() {
        if y + ROW_H > limit {
            break;
        }
        ys.push(y);
        acks.push(row.kind.wants_ack().then(|| {
            Rect::from_min_size(
                Pos2::new(drawer.max.x - PAD - ack_w, y + LINE2_DY - 9.0),
                Vec2::new(ack_w, 18.0),
            )
        }));
        y += ROW_H + ROW_GAP;
    }
    acks.resize(frame.active.len(), None);
    let more = overflow.then_some(y + 2.0);
    (ys, acks, more)
}

/// The cleared section's flow: the empty row (nothing firing), the divider
/// hairline, the label and the greedy compact rows.
fn fit_cleared(
    frame: &DrawerFrame<'_>,
    body_top: f32,
    active_ys: &[f32],
    more_note_y: Option<f32>,
    body_bottom: f32,
) -> (Option<f32>, Option<f32>, Option<f32>, Vec<f32>) {
    let has_history = !frame.history.is_empty();
    if frame.active.is_empty() {
        // The header hairline already carries the top line — the clean
        // empty row sits directly under it, the label under that.
        let empty_y = Some(body_top);
        let mut y = body_top + EMPTY_H;
        let mut label_y = None;
        let mut history_ys = Vec::new();
        if has_history {
            y += DIVIDER_GAP;
            label_y = Some(y + CLEARED_LABEL_H / 2.0);
            y += CLEARED_LABEL_H;
            history_ys = fit_history_rows(frame, y, body_bottom);
        }
        return (empty_y, None, label_y, history_ys);
    }
    let last_bottom = active_ys.last().map_or(body_top, |&last| last + ROW_H);
    let flow_bottom = match more_note_y {
        Some(note) => note + MORE_NOTE_H,
        None => last_bottom,
    };
    if !has_history {
        return (None, None, None, Vec::new());
    }
    let divider_y = Some(flow_bottom + DIVIDER_GAP - 0.5);
    let label_y = Some(flow_bottom + DIVIDER_GAP + CLEARED_LABEL_H / 2.0);
    let history_ys = fit_history_rows(
        frame,
        flow_bottom + DIVIDER_GAP + CLEARED_LABEL_H,
        body_bottom,
    );
    (None, divider_y, label_y, history_ys)
}

/// The greedy compact cleared rows (uniform pitch, 4px of trailing slack).
fn fit_history_rows(frame: &DrawerFrame<'_>, start: f32, limit: f32) -> Vec<f32> {
    let mut history_ys = Vec::new();
    let mut y = start;
    for _ in 0..frame.history.len() {
        if y + CLEARED_PITCH - 4.0 > limit {
            break;
        }
        history_ys.push(y);
        y += CLEARED_PITCH;
    }
    history_ys
}

/// The footer configure link's text (fixed chrome — the app's `OpenEditor`
/// dispatch opens the Settings rule editor section).
pub const CONFIGURE_LINK_TEXT: &str = "CONFIGURE RULES →";
