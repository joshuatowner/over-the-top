//! UN5 / v01310 D1: the DIAG hero chain — three 24x24px sharp-bordered
//! framed glyph nodes (`LOCAL` host monitor, `ROUTER` dual-antenna box,
//! `INTERNET` globe) at 1.4px vector strokes, EXACTLY vertically centred on
//! the horizontal bus line, joined by V2 balanced inline bridges (crisp
//! 1.5px lines with a modest 11px RTT seated in a small gap ON the line).
//!
//! Monochrome discipline: `#c40606` fires ONLY on a broken/unreachable hop
//! (dashed red link + red node + red `NO REPLY`); every other tone stays
//! `#FFFFFF / #9A9A9A / #5C5C5C / #4D4D4D`. Zero slop: no cards, no
//! disclaimers, no GW/WAN echo.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::diag_data::{bridge_token, is_broken, DiagData, Tone};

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

    // V2 balanced inline bridges (LOCAL→ROUTER, ROUTER→INTERNET).
    let gw_broken = is_broken(data.gateway_rtt.as_ref());
    let in_live = matches!(
        data.internet_rtt,
        Some(ott_core::net_diag::RttReading::Measured { .. })
    );
    let (gw_label, gw_tone) = bridge_token(data.gateway_rtt.as_ref(), false);
    let (wan_label, wan_tone) = bridge_token(data.internet_rtt.as_ref(), gw_broken && !in_live);
    paint_bridge(painter, ctx, xs[0], xs[1], cy, &gw_label, gw_tone);
    paint_bridge(painter, ctx, xs[1], xs[2], cy, &wan_label, wan_tone);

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
/// gap seating the modest 11px RTT label ON the line.
#[allow(clippy::too_many_arguments)]
fn paint_bridge(
    painter: &egui::Painter,
    ctx: &egui::Context,
    xa: f32,
    xb: f32,
    cy: f32,
    label: &str,
    tone: Tone,
) {
    let a = xa + NODE_HALF + BRIDGE_GAP;
    let b = xb - NODE_HALF - BRIDGE_GAP;
    let mid = (a + b) / 2.0;
    let tw = processes::measure(ctx, theme::exo_medium(11.0), label);
    let gap = tw / 2.0 + LABEL_CLEAR;
    let line_col = match tone {
        Tone::Broken => theme::ERROR,
        Tone::Dim => theme::INK_DIM,
        _ => theme::INK_PRIMARY,
    };
    let stroke = Stroke::new(BRIDGE_W, line_col);
    if tone == Tone::Broken {
        dashed_h(painter, a, cy, mid - gap, stroke);
        dashed_h(painter, mid + gap, cy, b, stroke);
    } else {
        painter.hline(a..=(mid - gap), cy, stroke);
        painter.hline((mid + gap)..=b, cy, stroke);
    }
    label_node(ctx, label);
    painter.text(
        Pos2::new(mid, cy),
        Align2::CENTER_CENTER,
        label,
        theme::exo_medium(11.0),
        tone_color(tone),
    );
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
