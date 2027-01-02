//! UN5 / v01310 D1: the DIAG clean bottom bar — left `DNS <resolver> ·
//! <ms>` (with `(STUB)` on a loopback resolver and `#c40606` ONLY on
//! `TIMEOUT` / `SERVFAIL` / `REFUSED` / `NO RESOLVER`) + a quiet `IPv6
//! <addr or NONE>`; right a crisp `RE-TEST` button (`RUNNING...` while a
//! sweep is in flight). Zero slop: no cards, no disclaimers.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::chain::tone_color;
use super::diag_data::{dns_bar_addr, dns_bar_value, DiagData};

/// Bottom-bar height (the button band).
pub const BAR_H: f32 = 22.0;
/// RE-TEST button side padding.
const BTN_PAD_X: f32 = 14.0;
/// Gap between the DNS block and the IPv6 block.
const BLOCK_GAP: f32 = 18.0;

/// A left-to-right text pen for the bottom bar (measure-then-place).
struct Pen<'a> {
    ctx: &'a egui::Context,
    painter: &'a egui::Painter,
    x: f32,
    cy: f32,
}

impl<'a> Pen<'a> {
    fn text(&mut self, s: &str, font: egui::FontId, col: Color32) {
        label_node(self.ctx, s);
        self.painter.text(
            Pos2::new(self.x, self.cy),
            Align2::LEFT_CENTER,
            s,
            font.clone(),
            col,
        );
        self.x += processes::measure(self.ctx, font, s);
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
}

/// Renders the clean bottom bar into `rect` (vertically centred). Returns
/// nothing; the `RE-TEST` click sets [`DiagData::run_requested`].
pub fn paint_dns_bar(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    let ctx = ui.ctx().clone();
    let cy = rect.center().y;

    // Right-anchored crisp RE-TEST button (the only interactive element).
    let btn_label = if data.probing {
        "RUNNING..."
    } else {
        "RE-TEST"
    };
    let btn_font = theme::exo_medium(10.0);
    let btn_w = processes::measure(&ctx, btn_font.clone(), btn_label) + 2.0 * BTN_PAD_X;
    let btn_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - btn_w, cy - BAR_H / 2.0),
        Vec2::new(btn_w, BAR_H),
    );
    let btn_resp = ui.allocate_rect(btn_rect, egui::Sense::click());
    ui.painter().rect_stroke(
        btn_rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        egui::StrokeKind::Middle,
    );
    label_node(&ctx, btn_label);
    ui.painter().text(
        btn_rect.center(),
        Align2::CENTER_CENTER,
        btn_label,
        btn_font,
        theme::INK_PRIMARY,
    );
    if btn_resp.clicked() {
        data.run_requested = true;
    }

    // Left DNS / IPv6 block, measured left-to-right, clamped before the button.
    let (addr, stub) = dns_bar_addr(&data.dns);
    let addr = if stub { format!("{addr} (STUB)") } else { addr };
    let (value, value_tone) = dns_bar_value(&data.dns);
    let v6 = data
        .route_v6
        .as_ref()
        .map(|r| r.next_hop.to_string())
        .unwrap_or_else(|| "NONE".to_owned());
    let v6_live = data.route_v6.is_some();

    let mut pen = Pen {
        ctx: &ctx,
        painter: ui.painter(),
        x: rect.min.x,
        cy,
    };
    pen.text("DNS", theme::exo(9.0), theme::INK_SUB);
    pen.gap(8.0);
    pen.text(&addr, theme::exo_medium(10.0), theme::INK_PRIMARY);
    pen.gap(8.0);
    pen.text("·", theme::exo(9.0), theme::INK_DIM);
    pen.gap(8.0);
    pen.text(&value, theme::exo_medium(10.0), tone_color(value_tone));
    pen.gap(BLOCK_GAP);
    pen.text("·", theme::exo(9.0), theme::INK_DIM);
    pen.gap(12.0);
    pen.text("IPv6", theme::exo(9.0), theme::INK_SUB);
    pen.gap(8.0);
    pen.text(
        &v6,
        theme::exo_medium(10.0),
        if v6_live {
            theme::INK_SUB
        } else {
            theme::INK_DIM
        },
    );
}
