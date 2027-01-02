//! UN5 / v01310 DF2: the first-party DNS node on the Opt 3 symmetric
//! split fork. DNS gets the exact chrome of the chain's framed glyph
//! nodes — a 24x24px sharp-bordered box, the Circle-in-Circle beacon
//! glyph (outer ring `r=6.2` + inner hollow ring `r=2.6`, one 1.4px pen,
//! mathematically centered) — with a bold `DNS` title and the dim
//! resolver IP beneath (the quiet `STUB` cue on a loopback resolver).
//!
//! Fork grammar (approved Opt 3 mock): the owning node splits into the
//! upper branch (the physical chain, SOLID WHITE in every state) and a
//! mirrored lower orthogonal bus into the DNS node — the drop starts
//! below the owner's sub-line (never piercing text), and the DNS latency
//! seats on the exact same horizontal inline-bridge grammar as the chain
//! (`── 11.2 MS ──`). The fork owner is honest: a stub resolver forks
//! from LOCAL, a router-hosted or public resolver from ROUTER (so public
//! DNS runs parallel to INTERNET with zero additive-RTT confusion).
//!
//! Monochrome discipline: `#c40606` fires ONLY on the failed DNS
//! (`TIMEOUT` / `SERVFAIL` / `REFUSED` / `NO RESOLVER`) — the fork line,
//! node and value all turn red while the main physical chain stays solid
//! white.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::chain::{
    chain_xs, tone_color, BRIDGE_W, BUS_DY, GLYPH_W, NODE, NODE_HALF, SUB_DY, TITLE_DY,
};
use super::diag_data::{dns_bridge_token, dns_fork_owner, dns_node_addr, DiagData, Tone};

/// The orthogonal drop's start below the bus line (clears the owner's
/// sub-line — the bridge never pierces text).
pub const FORK_DROP_DY: f32 = 44.0;
/// The fork bus line (the DNS node's row) below the bus line.
pub const FORK_DY: f32 = 76.0;
/// The lower fork's horizontal step into the next span.
pub const FORK_DX: f32 = 120.0;
/// Circle-in-Circle glyph: the outer ring radius.
pub const DNS_RING_R: f32 = 6.2;
/// Circle-in-Circle glyph: the inner hollow ring radius.
pub const DNS_CORE_R: f32 = 2.6;
/// The seated value's label clearance on the fork line.
const VALUE_CLEAR: f32 = 8.0;
/// Gap between the resolver IP and the quiet `STUB` cue.
const STUB_GAP: f32 = 4.0;

/// Renders the DNS fork + first-party node into the tab body `rect`
/// (the chain geometry is shared: the bus line sits [`BUS_DY`] below the
/// body top, the node centres ride [`chain_xs`]).
pub fn paint_fork(ui: &mut egui::Ui, rect: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.min.y + BUS_DY;
    let xs = chain_xs(rect.min.x, rect.max.x);
    // The fork owner: stub → LOCAL, router/public → ROUTER (the default).
    let ox = xs[dns_fork_owner(&data.dns)];
    let by = cy + FORK_DY;
    // The node steps into the next span, clamped inside the body.
    let dx = (ox + FORK_DX)
        .clamp(rect.min.x + NODE_HALF, rect.max.x - NODE_HALF)
        .max(ox + NODE_HALF);

    // The value + tone: the chain bridge's exact inline grammar.
    let (value, tone) = dns_bridge_token(&data.dns);
    // Red ONLY on the failed DNS; dim before the first probe; the fork
    // line otherwise rides the chain's solid white.
    let fork_col = match tone {
        Tone::Broken => theme::ERROR,
        Tone::Dim => theme::INK_DIM,
        _ => theme::INK_PRIMARY,
    };
    let stroke = Stroke::new(BRIDGE_W, fork_col);
    // The orthogonal drop: below the owner's sub-line, never piercing it.
    painter.vline(ox, (cy + FORK_DROP_DY)..=by, stroke);
    // The horizontal run with the value seated in a clean gap ON the line.
    let b = dx - NODE_HALF;
    if b > ox {
        let mid = (ox + b) / 2.0;
        let font = theme::exo_medium(11.0);
        let tw = processes::measure(ctx, font.clone(), &value);
        let gap = tw / 2.0 + VALUE_CLEAR;
        painter.hline(ox..=(mid - gap), by, stroke);
        painter.hline((mid + gap)..=b, by, stroke);
        label_node(ctx, &value);
        painter.text(
            Pos2::new(mid, by),
            Align2::CENTER_CENTER,
            &value,
            font,
            tone_color(tone),
        );
    }

    // The 24px framed Circle-in-Circle DNS node — the chain's chrome.
    let box_rect =
        Rect::from_min_size(Pos2::new(dx - NODE_HALF, by - NODE_HALF), Vec2::splat(NODE));
    painter.rect_stroke(
        box_rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, fork_col),
        egui::StrokeKind::Middle,
    );
    let glyph = Stroke::new(GLYPH_W, fork_col);
    painter.circle(Pos2::new(dx, by), DNS_RING_R, Color32::TRANSPARENT, glyph);
    painter.circle(Pos2::new(dx, by), DNS_CORE_R, Color32::TRANSPARENT, glyph);

    // Bold `DNS` title + the dim resolver sub-line beneath the node.
    label_node(ctx, "DNS");
    painter.text(
        Pos2::new(dx, by + TITLE_DY),
        Align2::CENTER_CENTER,
        "DNS",
        theme::exo_bold(10.0),
        theme::INK_PRIMARY,
    );
    paint_sub(ctx, painter, dx, by + SUB_DY, data);
}

/// The resolver sub-line: the IP in secondary ink with the quiet dim
/// `STUB` cue on a loopback resolver, or the honest dim diagnosis state.
fn paint_sub(ctx: &egui::Context, painter: &egui::Painter, cx: f32, cy: f32, data: &DiagData) {
    let (addr, addr_tone, stub) = dns_node_addr(&data.dns);
    let font = theme::exo(9.0);
    if !stub {
        label_node(ctx, &addr);
        painter.text(
            Pos2::new(cx, cy),
            Align2::CENTER_CENTER,
            &addr,
            font,
            tone_color(addr_tone),
        );
        return;
    }
    // `127.0.0.53 STUB` — the cue rides dimmer ink than the address.
    let cue = "STUB";
    let w_addr = processes::measure(ctx, font.clone(), &addr);
    let w_cue = processes::measure(ctx, font.clone(), cue);
    let mut x = cx - (w_addr + STUB_GAP + w_cue) / 2.0;
    label_node(ctx, &addr);
    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        &addr,
        font.clone(),
        theme::INK_SUB,
    );
    x += w_addr + STUB_GAP;
    label_node(ctx, cue);
    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        cue,
        font,
        theme::INK_DIM,
    );
}
