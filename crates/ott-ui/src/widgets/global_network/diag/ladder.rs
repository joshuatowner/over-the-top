//! UN5 line-budget split: the DIAG tab's hop-ladder painter (moved out of
//! [`diag`](super::diag) verbatim) — one row per TTL with the RTT-scaled
//! bar, the dashed hollow silent-hop row and the `HOPS FILTERED` chip.

use eframe::egui::{Align2, Pos2, Rect, Shape, Stroke, Vec2};
use ott_core::net_diag::HopOutcome;

use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, paint_annunciator_chip, ChipTone},
        global_network::label_node,
    },
};

use super::{LADDER_W, LADDER_X, PAD_X, TOKEN_X};

/// The hop ladder: one row per TTL — `N  <router or *>  [bar]  <rtt or
/// NO REPLY>`. Silent hops are the dim `*` (never `0 ms`, iron rule 3);
/// the bar scales to the sender-side RTTs; an all-silent trace carries
/// the `HOPS FILTERED` chip (DIAG §5 rule 4).
///
/// `pitch` is the caller-resolved hop-row pitch (QW8b/M4: the card stretches
/// it across its slack, capped) — the rows tile it from `y` down.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_ladder(
    ui: &egui::Ui,
    card: Rect,
    mut y: f32,
    hops: &[ott_core::net_diag::TraceHop],
    reached: bool,
    pitch: f32,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let font = theme::exo(theme::MICRO_SIZE);
    let max_ms = hops
        .iter()
        .filter_map(|h| match &h.outcome {
            HopOutcome::Reply { rtt, .. } | HopOutcome::Reached { rtt, .. } => {
                Some(rtt.as_secs_f64() * 1000.0)
            }
            HopOutcome::Silent => None,
        })
        .fold(0.0_f64, f64::max);
    let all_silent = !hops.is_empty() && hops.iter().all(|h| h.outcome == HopOutcome::Silent);
    for hop in hops {
        if y + pitch > card.max.y {
            break;
        }
        let cy = y + pitch / 2.0;
        let ttl = hop.ttl.to_string();
        label_node(ctx, &ttl);
        painter.text(
            Pos2::new(card.min.x + PAD_X, cy),
            Align2::LEFT_CENTER,
            &ttl,
            font.clone(),
            theme::INK_DIM,
        );
        match &hop.outcome {
            HopOutcome::Silent => paint_silent_row(painter, card, cy, &font),
            HopOutcome::Reply { addr, rtt } | HopOutcome::Reached { addr, rtt } => {
                paint_reply_row(
                    painter,
                    card,
                    cy,
                    &font,
                    *addr,
                    rtt.as_secs_f64() * 1000.0,
                    max_ms,
                );
            }
        }
        y += pitch;
    }
    if reached && y < card.max.y {
        label_node(ctx, "REACHED");
        painter.text(
            Pos2::new(card.max.x - PAD_X, y.min(card.max.y - 6.0)),
            Align2::RIGHT_CENTER,
            "REACHED",
            font.clone(),
            theme::INK_DIM,
        );
    }
    if all_silent {
        let label = "HOPS FILTERED";
        let w = chip_rect(ctx, Pos2::ZERO, label, false).width();
        let rect = Rect::from_min_size(
            Pos2::new(card.max.x - PAD_X - w, y - pitch / 2.0 - 9.0),
            Vec2::new(w, 18.0),
        );
        paint_annunciator_chip(painter, rect, label, ChipTone::Quiet, false);
    }
}

/// One silent hop row: the dim `*` (a failure to hear, never an instant
/// success), the dashed hollow cell and the `NO REPLY` token — never
/// `0 ms` (iron rule 3).
fn paint_silent_row(painter: &egui::Painter, card: Rect, cy: f32, font: &egui::FontId) {
    let ctx = painter.ctx();
    label_node(ctx, "*");
    painter.text(
        Pos2::new(card.min.x + PAD_X + 28.0, cy),
        Align2::LEFT_CENTER,
        "*",
        font.clone(),
        theme::INK_SUB,
    );
    painter.extend(Shape::dashed_line(
        &[
            Pos2::new(card.min.x + PAD_X + LADDER_X, cy - 4.0),
            Pos2::new(card.min.x + PAD_X + LADDER_X + LADDER_W, cy - 4.0),
        ],
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        3.0,
        3.0,
    ));
    label_node(ctx, "NO REPLY");
    painter.text(
        Pos2::new(card.min.x + PAD_X + TOKEN_X + LADDER_W, cy),
        Align2::LEFT_CENTER,
        "NO REPLY",
        font.clone(),
        theme::INK_DIM,
    );
}

/// One answering hop row: the router address, the RTT-scaled bar and the
/// sender-side `N.N ms` token (the bar length is the only "chart" here —
/// every number is the real reading).
#[allow(clippy::too_many_arguments)]
fn paint_reply_row(
    painter: &egui::Painter,
    card: Rect,
    cy: f32,
    font: &egui::FontId,
    addr: std::net::IpAddr,
    ms: f64,
    max_ms: f64,
) {
    let ctx = painter.ctx();
    let token = addr.to_string();
    label_node(ctx, &token);
    painter.text(
        Pos2::new(card.min.x + PAD_X + 28.0, cy),
        Align2::LEFT_CENTER,
        &token,
        font.clone(),
        theme::INK_PRIMARY,
    );
    let frac = if max_ms > 0.0 {
        (ms / max_ms) as f32
    } else {
        0.0
    };
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(card.min.x + PAD_X + LADDER_X, cy - 2.0),
            Vec2::new((LADDER_W * frac).max(2.0), 4.0),
        ),
        theme::RADIUS_SHARP,
        theme::PRIMARY,
    );
    let rtt_token = format!("{ms:.1} ms");
    label_node(ctx, &rtt_token);
    painter.text(
        Pos2::new(card.min.x + PAD_X + TOKEN_X + LADDER_W, cy),
        Align2::LEFT_CENTER,
        &rtt_token,
        font.clone(),
        theme::INK_SUB,
    );
}
