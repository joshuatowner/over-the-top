//! UN5: the DIAG tab body — the "can this machine reach out, and how
//! far?" lane (NP2, SYNTHESIS §1): the GATEWAY card, the DNS A/AAAA card
//! and the INTERNET PATH card with the hop ladder + `RUN` trigger, over
//! the honest [`DiagData`] readings the app layer accumulates from the
//! [`net_diag`](ott_core::net_diag) collectors.
//!
//! Contract (the NP2 §0 iron rules + §5 collapse grammar):
//!
//! - **Zero fake values:** every number is a real collector reading; a
//!   lane without a reading renders its honest state (`NOT RUN` /
//!   `NO REPLY` / `ICMP UNAVAILABLE` / `NO RESOLVER`), never a zero,
//!   never a placeholder, never a `MockPingProbe` number (UN1).
//! - **Per-section collapse:** no default route hides the GATEWAY card
//!   *and* the hop lane (never `0.0.0.0`); no `::/0` is the dim
//!   `NO V6 DEFAULT` sub-row; the DNS card stays as the diagnosis
//!   (`TIMEOUT` / `NO RESOLVER` are outcomes, not errors to hide).
//! - **Hops are best-effort:** silent routers are `*` with the dim
//!   `NO REPLY` chip — never `0 ms`, never interpolated; an all-silent
//!   trace carries the `HOPS FILTERED` chip.
//! - **DNS timing ≠ internet latency:** the card is labelled as such
//!   (iron rule 4); the resolver chip is `STUB` (loopback) or `DIRECT`.
//! - **`RUN` is a real trigger:** the click sets
//!   [`DiagData::run_requested`]; the app layer spawns the bounded probe
//!   sweep off the UI thread and clears the flag.
//! - **Monochrome discipline:** `#c40606` never fires in this lane —
//!   degrade states are dim chips (DIAG renders state, not a second
//!   alarm; `ping_down` is the Alerts bar's job).

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::net_diag::{RttReading, TraceReport};

use crate::{
    theme,
    widgets::{
        detail_shell::{annunciator_chip, chip_rect, paint_annunciator_chip, ChipTone},
        global_network::label_node,
    },
};

// UN5 line-budget split: the data model + the pure token helpers live in
// `diag_data.rs` — re-exported here so every call site stays put (the
// `tokens.rs` precedent).
mod diag_data;
mod ladder;
pub use diag_data::DiagData;
pub(super) use diag_data::{dns_token, resolver_chip, rtt_token};

/// GATEWAY card height (route line + RTT line + v6 sub-row).
pub const GATEWAY_H: f32 = 92.0;
/// DNS card height (caption + timing line + label note).
pub const DNS_H: f32 = 84.0;
/// Gap between the stacked cards.
pub const CARD_GAP: f32 = 12.0;
/// Hop-row pitch inside the ladder (the floor of the QW8b/M4 stretch).
pub const HOP_PITCH: f32 = 19.0;
/// QW8b/M4: ceiling of the ladder's slack-absorbing pitch stretch — a tall
/// card distributes its hops down the sheet instead of stopping above a
/// dead band, but never past twice the natural pitch.
pub const HOP_PITCH_MAX: f32 = 38.0;
/// QW8b/M4: pinned footer note band height (the PORTS sibling's grammar).
pub const FOOT_H: f32 = 20.0;
/// Ladder bar max width (scaled to the sender-side RTTs).
pub const LADDER_W: f32 = 520.0;
/// Row text inset.
pub(super) const PAD_X: f32 = 12.0;
/// Ladder bar / dashed-cell x offset (after the address column — the bar
/// must never cross the router address it scales).
const LADDER_X: f32 = 176.0;
/// Right-hand ms / `NO REPLY` token column x offset (past the bar).
const TOKEN_X: f32 = LADDER_X + 8.0;
/// Caption-row height inside a card.
const CAP_H: f32 = 20.0;

/// Renders the DIAG tab body into `rect`: GATEWAY card (hidden without a
/// default route) → DNS card (always — it *is* the diagnosis) → INTERNET
/// PATH card with the hop ladder (hidden without a default route). Each
/// card collapses per its own lane (DIAG §5); the frame is never empty.
pub fn render_diag_tab(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    // QW8b/M4: the pinned footer note band closes the sheet's bottom (the
    // PORTS sibling's bind-scope grammar); the card stack stops above it and
    // the INTERNET PATH card takes the remaining height.
    let body = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - FOOT_H));
    let mut y = body.min.y;
    if data.route_v4.is_some() {
        let card = Rect::from_min_size(body.min, Vec2::new(body.width(), GATEWAY_H));
        paint_gateway_card(ui, card, data);
        y = card.max.y + CARD_GAP;
    }
    let dns_card = Rect::from_min_size(
        Pos2::new(body.min.x, y),
        Vec2::new(body.width(), DNS_H.min((body.max.y - y).max(0.0))),
    );
    paint_dns_card(ui, dns_card, data);
    y = dns_card.max.y + CARD_GAP;
    if data.route_v4.is_some() && y + HOP_PITCH < body.max.y {
        let path = Rect::from_min_max(Pos2::new(body.min.x, y), Pos2::new(body.max.x, body.max.y));
        paint_path_card(ui, path, data);
    }
    paint_footnote(ui, rect);
}

/// QW8b/M4: the pinned footer note band — the DIAG tab's honesty contract in
/// one dim line (W2 retired the PORTS `BIND SCOPE ONLY …` sibling footnote;
/// this tab keeps its own pinned contract).
fn paint_footnote(ui: &egui::Ui, rect: Rect) {
    let note = "SILENT HOP = FILTERED, NEVER ZERO · DNS TIMING IS RESOLVER-LOCAL, NOT INTERNET LATENCY · ONE PACKET PER HOP";
    label_node(ui.ctx(), note);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, rect.max.y - FOOT_H / 2.0),
        Align2::LEFT_CENTER,
        note,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}

/// The card caption row: `NN TITLE` micro-caps + an optional right-side
/// dim note + the 1px section rule under it.
fn paint_caption(ui: &egui::Ui, card: Rect, title: &str, note: Option<&str>) {
    let ctx = ui.ctx();
    label_node(ctx, title);
    ui.painter().text(
        Pos2::new(card.min.x + PAD_X, card.min.y + CAP_H / 2.0),
        Align2::LEFT_CENTER,
        title,
        theme::exo(theme::CAP_SIZE),
        theme::INK_SUB,
    );
    if let Some(note) = note {
        label_node(ctx, note);
        ui.painter().text(
            Pos2::new(card.min.x + PAD_X + 150.0, card.min.y + CAP_H / 2.0),
            Align2::LEFT_CENTER,
            note,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    ui.painter().hline(
        (card.min.x + PAD_X)..=(card.max.x - PAD_X),
        card.min.y + CAP_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// A quiet chip right-anchored inside `card` (measure-then-place).
#[allow(clippy::too_many_arguments)]
fn paint_chip_right(ui: &egui::Ui, card: Rect, cy: f32, label: &str, tone: ChipTone, led: bool) {
    let w = chip_rect(ui.ctx(), Pos2::ZERO, label, led).width();
    let rect = Rect::from_min_size(
        Pos2::new(card.max.x - PAD_X - w, cy - 9.0),
        Vec2::new(w, 18.0),
    );
    paint_annunciator_chip(ui.painter(), rect, label, tone, led);
}

/// The GATEWAY card: `iface · gateway` (+ `ROUTE` chip), the gateway RTT
/// line (the honest degrade chain) and the v6 sub-row (`NO V6 DEFAULT`
/// when the host has no `::/0` — never a synthesized gateway).
fn paint_gateway_card(ui: &mut egui::Ui, card: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    paint_caption(ui, card, "01 GATEWAY", Some("DEFAULT ROUTE"));
    let route = data.route_v4.as_ref().expect("caller gates on route_v4");
    let gw = route
        .gateway
        .map(|g| g.to_string())
        .unwrap_or_else(|| "ON-LINK (NO NEXT-HOP)".to_owned());
    let line = format!("{} · {}", route.iface, gw);
    label_node(ctx, &line);
    let cy = card.min.y + CAP_H + 16.0;
    painter.text(
        Pos2::new(card.min.x + PAD_X, cy),
        Align2::LEFT_CENTER,
        &line,
        theme::exo(theme::TAG_SIZE),
        theme::INK_PRIMARY,
    );
    paint_chip_right(ui, card, cy, "ROUTE", ChipTone::Quiet, false);
    // The gateway RTT line: measured / NO REPLY / ICMP UNAVAILABLE /
    // NOT RUN — never `0 ms` (iron rule 2).
    let (token, live) = rtt_token(data.gateway_rtt.as_ref());
    let rtt_cy = cy + 22.0;
    let rtt_line = match route.gateway {
        Some(gw) => format!("{gw} · {token}"),
        None => format!("ICMP · {token}"),
    };
    label_node(ctx, &rtt_line);
    painter.text(
        Pos2::new(card.min.x + PAD_X, rtt_cy),
        Align2::LEFT_CENTER,
        &rtt_line,
        theme::exo(theme::LABEL_SIZE),
        if live {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    if matches!(data.gateway_rtt, Some(RttReading::Measured { .. })) {
        paint_chip_right(ui, card, rtt_cy, "ICMP", ChipTone::Quiet, true);
    }
    // The v6 sub-row: the real `::/0` pair, or the honest dim state.
    let v6_cy = rtt_cy + 20.0;
    match &data.route_v6 {
        Some(v6) => {
            let line = format!("{} · {}", v6.iface, v6.next_hop);
            label_node(ctx, &line);
            painter.text(
                Pos2::new(card.min.x + PAD_X, v6_cy),
                Align2::LEFT_CENTER,
                &line,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_PRIMARY,
            );
        }
        None => {
            label_node(ctx, "NO V6 DEFAULT");
            painter.text(
                Pos2::new(card.min.x + PAD_X, v6_cy),
                Align2::LEFT_CENTER,
                "NO V6 DEFAULT",
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
    }
}

/// The DNS card: `server · A … / AAAA … · rcode` + the `STUB`/`DIRECT`
/// chip, labelled **DNS timing, not internet latency** (iron rule 4).
/// The card stays as the diagnosis — `TIMEOUT` / `NO RESOLVER` are
/// outcomes, never hidden (DIAG §5 rule 3).
fn paint_dns_card(ui: &mut egui::Ui, card: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    paint_caption(
        ui,
        card,
        "02 DNS RESOLUTION",
        Some("DNS TIMING — NOT INTERNET LATENCY"),
    );
    let cy = card.min.y + CAP_H + 18.0;
    if data.dns.is_empty() {
        label_node(ctx, "NOT RUN");
        painter.text(
            Pos2::new(card.min.x + PAD_X, cy),
            Align2::LEFT_CENTER,
            "NOT RUN",
            theme::exo(theme::LABEL_SIZE),
            theme::INK_SUB,
        );
        return;
    }
    let server = data.dns.iter().find_map(|t| t.server);
    let mut line = server
        .map(|s| s.to_string())
        .unwrap_or_else(|| "NO RESOLVER".to_owned());
    for timing in &data.dns {
        let kind = match timing.kind {
            ott_core::net_diag::DnsKind::A => "A",
            ott_core::net_diag::DnsKind::Aaaa => "AAAA",
        };
        line.push_str(&format!(" · {kind} {}", dns_token(timing)));
    }
    label_node(ctx, &line);
    painter.text(
        Pos2::new(card.min.x + PAD_X, cy),
        Align2::LEFT_CENTER,
        &line,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_PRIMARY,
    );
    if !data.dns_target.is_empty() {
        let note = format!("QUERY · {}", data.dns_target);
        label_node(ctx, &note);
        painter.text(
            Pos2::new(card.min.x + PAD_X, cy + 20.0),
            Align2::LEFT_CENTER,
            &note,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    paint_chip_right(ui, card, cy, resolver_chip(server), ChipTone::Quiet, false);
}

/// The INTERNET PATH card: the internet RTT line, the `RUN` trigger +
/// `RUN <age> AGO` chips, and the hop ladder (silent hops are `*` + the
/// dim `NO REPLY` chip — never `0 ms`; an all-silent trace carries the
/// `HOPS FILTERED` chip; the lane degrades to the honest `Unsupported`
/// note off-Linux).
fn paint_path_card(ui: &mut egui::Ui, card: Rect, data: &mut DiagData) {
    // Cloned handles: the `RUN` chip needs `&mut ui` (interactive), which
    // would conflict with borrows of `ui` for the painter-only calls.
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    paint_caption(ui, card, "03 INTERNET PATH", None);
    // The `RUN` trigger (right of the caption): the click only sets the
    // flag — the app layer spawns the bounded sweep off the UI thread.
    let run_w = chip_rect(&ctx, Pos2::ZERO, "RUN", true).width();
    let run_rect = Rect::from_min_size(
        Pos2::new(card.max.x - PAD_X - run_w, card.min.y + 1.0),
        Vec2::new(run_w, 18.0),
    );
    if annunciator_chip(ui, run_rect.min, "RUN", ChipTone::Live, true).clicked() {
        data.run_requested = true;
    }
    // The age / in-flight chip stacks LEFT of the `RUN` trigger (they
    // would otherwise share the same right-anchored caption slot).
    let age_label: Option<String> = if data.probing {
        Some("RUNNING".to_owned())
    } else {
        data.trace_age.as_ref().map(|age| format!("RUN {age} AGO"))
    };
    if let Some(age_label) = &age_label {
        let w = chip_rect(&ctx, Pos2::ZERO, age_label, false).width();
        let rect = Rect::from_min_size(
            Pos2::new(card.max.x - PAD_X - run_w - 8.0 - w, card.min.y + 1.0),
            Vec2::new(w, 18.0),
        );
        paint_annunciator_chip(&painter, rect, age_label, ChipTone::Quiet, false);
    }
    // The internet RTT line (the shipped ping target's honest reading).
    let (token, live) = rtt_token(data.internet_rtt.as_ref());
    let cy = card.min.y + CAP_H + 16.0;
    let target = if data.internet_target.is_empty() {
        "—".to_owned()
    } else {
        data.internet_target.clone()
    };
    let line = format!("{target} · {token}");
    label_node(&ctx, &line);
    painter.text(
        Pos2::new(card.min.x + PAD_X, cy),
        Align2::LEFT_CENTER,
        &line,
        theme::exo(theme::TAG_SIZE),
        if live {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    if matches!(data.internet_rtt, Some(RttReading::Measured { .. })) {
        paint_chip_right(ui, card, cy, "ICMP", ChipTone::Quiet, true);
    }
    // The hop ladder.
    let y = cy + 24.0;
    match &data.trace {
        None => {
            label_node(&ctx, "NOT RUN");
            painter.text(
                Pos2::new(card.min.x + PAD_X, y),
                Align2::LEFT_CENTER,
                "NOT RUN",
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
        Some(TraceReport::Unsupported { reason }) => {
            label_node(&ctx, reason);
            painter.text(
                Pos2::new(card.min.x + PAD_X, y),
                Align2::LEFT_CENTER,
                *reason,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
        Some(TraceReport::Ran { hops, reached, .. }) => {
            // QW8b/M4: the ladder absorbs the card's slack — the hop pitch
            // stretches (capped at twice the natural pitch) so a tall card
            // distributes its trace down the sheet instead of stopping above
            // a dead band.
            let room = card.max.y - y;
            let pitch = if hops.is_empty() {
                HOP_PITCH
            } else {
                ((room - 6.0) / hops.len() as f32).clamp(HOP_PITCH, HOP_PITCH_MAX)
            };
            ladder::paint_ladder(ui, card, y, hops.as_slice(), *reached, pitch);
        }
    }
}
