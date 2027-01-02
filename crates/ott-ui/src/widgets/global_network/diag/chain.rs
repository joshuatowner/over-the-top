//! UN5 / v01310 D1+DF2: the DIAG hero chain — three 24x24px sharp-bordered
//! framed glyph nodes (`LOCAL` host monitor, `ROUTER` dual-antenna box,
//! `INTERNET` globe) at 1.4px vector strokes, EXACTLY vertically centred on
//! the horizontal bus line, joined by V2 balanced inline bridges (crisp
//! 1.5px lines with a modest 11px RTT seated in a small gap ON the line).
//!
//! DF2: each bridge also seats the quieter ± jitter run right beside the
//! crisp RTT (`0.9 MS ±0.2`) whenever the 5-ping burst has two or more
//! replies, and carries a quiet `#c40606` `<n>% LOSS` tag under the line
//! ONLY when the burst dropped a ping (completely hidden at 0% loss).
//!
//! Monochrome discipline: `#c40606` fires ONLY on a broken/unreachable hop
//! (dashed red link + red node + red `NO REPLY`) or a lossy burst; every
//! other tone stays `#FFFFFF / #9A9A9A / #5C5C5C / #4D4D4D`. Zero slop: no
//! cards, no disclaimers, no GW/WAN echo.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use ott_core::net_diag::BurstReading;

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::diag_data::{bridge_token, is_broken, BridgeLabel, DiagData, Tone};

/// The framed glyph node box edge (24px; `HALF = 12`).
pub const NODE: f32 = 24.0;
/// Half the node box edge.
pub const NODE_HALF: f32 = NODE / 2.0;
/// The minimal vector HUD glyph stroke (1.4px).
pub const GLYPH_W: f32 = 1.4;
/// The inline bridge connecting-line stroke (1.5px).
pub const BRIDGE_W: f32 = 1.5;
/// Gap between the node box edge and the bridge line start.
pub const BRIDGE_GAP: f32 = 6.0;
/// Extra clearance around the seated RTT label on the line.
pub const LABEL_CLEAR: f32 = 8.0;
/// Gap between the crisp RTT run and the quieter ± jitter run.
pub const RUN_GAP: f32 = 3.0;
/// The `<n>% LOSS` tag's offset under the bridge line.
pub const LOSS_DY: f32 = 12.0;
/// Bus line offset below the body top.
pub const BUS_DY: f32 = 22.0;
/// Node-centre edge margin inside the body.
pub const NODE_MARGIN: f32 = 64.0;
/// Title baseline offset below the bus line.
pub const TITLE_DY: f32 = 24.0;
/// Sub (IP/host) baseline offset below the bus line.
pub const SUB_DY: f32 = 37.0;

/// Maps a [`Tone`] to its monochrome HUD ink. `Broken` is the only red.
pub fn tone_color(tone: Tone) -> Color32 {
    match tone {
        Tone::Ink => theme::INK_PRIMARY,
        Tone::Sub => theme::INK_SUB,
        Tone::Dim => theme::INK_DIM,
        Tone::Broken => theme::ERROR,
    }
}

/// Pure chain layout: the three node centres across `[x0, xr]` with
/// generous edge margins (the mock's `chain_xs`).
pub fn chain_xs(x0: f32, xr: f32) -> [f32; 3] {
    [x0 + NODE_MARGIN, (x0 + xr) / 2.0, xr - NODE_MARGIN]
}

/// Renders the hero chain into `rect` (the bus line sits [`BUS_DY`] below
/// the body top; titles/subs stack beneath it).
pub fn paint_chain(ui: &mut egui::Ui, rect: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.min.y + BUS_DY;
    let xs = chain_xs(rect.min.x, rect.max.x);

    // V2 balanced inline bridges (LOCAL→ROUTER, ROUTER→INTERNET), each
    // seating its burst label (crisp RTT + ± jitter + loss tag).
    let gw_broken = is_broken(data.gateway_rtt.as_ref());
    let in_live = matches!(data.internet_rtt, Some(BurstReading::Measured { .. }));
    let gw_label = bridge_token(data.gateway_rtt.as_ref(), false);
    let wan_label = bridge_token(data.internet_rtt.as_ref(), gw_broken && !in_live);
    paint_bridge(ui, xs[0], xs[1], cy, &gw_label);
    paint_bridge(ui, xs[1], xs[2], cy, &wan_label);

    // 24px framed glyph nodes — box + inner glyph centred on the bus line.
    let in_broken = is_broken(data.internet_rtt.as_ref());
    let node_tones = [
        Tone::Ink,
        if gw_broken { Tone::Broken } else { Tone::Ink },
        if in_broken {
            Tone::Broken
        } else if in_live {
            Tone::Ink
        } else {
            Tone::Dim
        },
    ];
    let glyphs = [paint_host, paint_router, paint_internet];
    for (i, (&gx, &tone)) in xs.iter().zip(node_tones.iter()).enumerate() {
        let col = tone_color(tone);
        let box_rect =
            Rect::from_min_size(Pos2::new(gx - NODE_HALF, cy - NODE_HALF), Vec2::splat(NODE));
        painter.rect_stroke(
            box_rect,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, col),
            egui::StrokeKind::Middle,
        );
        glyphs[i](painter, gx, cy, col);
    }

    // Aligned titles (bold) + IP/host subs (dim) beneath each node.
    let titles = ["LOCAL", "ROUTER", "INTERNET"];
    let title_tones = [Tone::Ink, Tone::Ink, node_tones[2]];
    for (i, &gx) in xs.iter().enumerate() {
        let t = titles[i];
        label_node(ctx, t);
        painter.text(
            Pos2::new(gx, cy + TITLE_DY),
            Align2::CENTER_CENTER,
            t,
            theme::exo_bold(10.0),
            tone_color(title_tones[i]),
        );
    }
    let subs = [
        data.local_host.clone().unwrap_or_else(|| "—".to_owned()),
        data.route_v4
            .as_ref()
            .and_then(|r| r.gateway)
            .map(|g| g.to_string())
            .unwrap_or_else(|| "—".to_owned()),
        if data.internet_target.is_empty() {
            "—".to_owned()
        } else {
            data.internet_target.clone()
        },
    ];
    let sub_tones = [
        Tone::Sub,
        Tone::Sub,
        if in_live { Tone::Sub } else { Tone::Dim },
    ];
    for (i, &gx) in xs.iter().enumerate() {
        let s = &subs[i];
        label_node(ctx, s);
        painter.text(
            Pos2::new(gx, cy + SUB_DY),
            Align2::CENTER_CENTER,
            s,
            theme::exo(9.0),
            tone_color(sub_tones[i]),
        );
    }
}

/// One inline bridge: a crisp (or dashed-red) 1.5px line split by a small
/// gap seating the modest 11px label ON the line — the crisp RTT token
/// with its quieter ± jitter run right beside it (DF2) — plus the quiet
/// `<n>% LOSS` tag under the line when the burst dropped any ping.
fn paint_bridge(ui: &egui::Ui, xa: f32, xb: f32, cy: f32, label: &BridgeLabel) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let a = xa + NODE_HALF + BRIDGE_GAP;
    let b = xb - NODE_HALF - BRIDGE_GAP;
    let mid = (a + b) / 2.0;
    // Measure the seated runs as one unit (`0.9 MS ±0.2`).
    let font = theme::exo_medium(11.0);
    let w_main = processes::measure(ctx, font.clone(), &label.main);
    let w_jitter = label
        .jitter
        .as_ref()
        .map(|j| processes::measure(ctx, font.clone(), j))
        .unwrap_or(0.0);
    let total = w_main + w_jitter + if label.jitter.is_some() { RUN_GAP } else { 0.0 };
    let gap = total / 2.0 + LABEL_CLEAR;
    let line_col = match label.tone {
        Tone::Broken => theme::ERROR,
        Tone::Dim => theme::INK_DIM,
        _ => theme::INK_PRIMARY,
    };
    let stroke = Stroke::new(BRIDGE_W, line_col);
    if label.tone == Tone::Broken {
        dashed_h(painter, a, cy, mid - gap, stroke);
        dashed_h(painter, mid + gap, cy, b, stroke);
    } else {
        painter.hline(a..=(mid - gap), cy, stroke);
        painter.hline((mid + gap)..=b, cy, stroke);
    }
    // The runs seat centered as a unit; the jitter rides dimmer ink.
    let mut x = mid - total / 2.0;
    label_node(ctx, &label.main);
    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        &label.main,
        font.clone(),
        tone_color(label.tone),
    );
    if let Some(jitter) = &label.jitter {
        x += w_main + RUN_GAP;
        label_node(ctx, jitter);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            jitter,
            font,
            theme::INK_DIM,
        );
    }
    // The loss tag: quiet red under the line, only when a ping dropped.
    if let Some(loss) = &label.loss {
        label_node(ctx, loss);
        painter.text(
            Pos2::new(mid, cy + LOSS_DY),
            Align2::CENTER_CENTER,
            loss,
            theme::exo(9.0),
            theme::ERROR,
        );
    }
}

/// A dashed horizontal segment (the broken-link grammar).
fn dashed_h(painter: &egui::Painter, x1: f32, y: f32, x2: f32, stroke: Stroke) {
    if x2 <= x1 {
        return;
    }
    painter.extend(Shape::dashed_line(
        &[Pos2::new(x1, y), Pos2::new(x2, y)],
        stroke,
        4.0,
        3.0,
    ));
}

/// `LOCAL` glyph — monitor + neck + base (extent `cy-5 .. cy+5`).
fn paint_host(painter: &egui::Painter, gx: f32, cy: f32, col: Color32) {
    let s = Stroke::new(GLYPH_W, col);
    painter.rect_stroke(
        Rect::from_min_size(Pos2::new(gx - 6.0, cy - 5.0), Vec2::new(12.0, 7.0)),
        theme::RADIUS_SHARP,
        s,
        egui::StrokeKind::Middle,
    );
    painter.vline(gx, (cy + 2.0)..=(cy + 5.0), s);
    painter.hline((gx - 4.0)..=(gx + 4.0), cy + 5.0, s);
}

/// `ROUTER` glyph — body + two antennas (extent `cy-5 .. cy+5`).
fn paint_router(painter: &egui::Painter, gx: f32, cy: f32, col: Color32) {
    let s = Stroke::new(GLYPH_W, col);
    painter.rect_stroke(
        Rect::from_min_size(Pos2::new(gx - 7.0, cy), Vec2::new(14.0, 5.0)),
        theme::RADIUS_SHARP,
        s,
        egui::StrokeKind::Middle,
    );
    painter.vline(gx - 4.0, (cy - 5.0)..=cy, s);
    painter.vline(gx + 4.0, (cy - 5.0)..=cy, s);
}

/// `INTERNET` glyph — globe: circle + equator + meridian (extent
/// `cy-6.5 .. cy+6.5`).
fn paint_internet(painter: &egui::Painter, gx: f32, cy: f32, col: Color32) {
    let s = Stroke::new(GLYPH_W, col);
    let r = 6.5;
    painter.circle(Pos2::new(gx, cy), r, Color32::TRANSPARENT, s);
    painter.hline((gx - r)..=(gx + r), cy, s);
    painter.vline(gx, (cy - r)..=(cy + r), s);
}
