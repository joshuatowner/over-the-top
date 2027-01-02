//! UN5 / v01310 DF2: the DIAG bottom bar — quiet `IPv6 <addr or NONE>`
//! left and a crisp `RE-TEST` right (`RUNNING...` while a sweep is in
//! flight). DF2 promoted the DNS lane out of this bar into the first-party
//! Circle-in-Circle fork node ([`fork`](super::fork)); the bar keeps only
//! the quiet IPv6 state + the prominent re-test control. Zero slop: no
//! cards, no disclaimers.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::diag_data::DiagData;

/// Bottom-bar height (the button band).
pub const BAR_H: f32 = 22.0;
/// RE-TEST button side padding.
const BTN_PAD_X: f32 = 14.0;
/// Gap between the IPv6 caption and its value.
const VALUE_GAP: f32 = 8.0;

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

/// Renders the bottom bar into `rect` (vertically centred). Returns
/// nothing; the `RE-TEST` click sets [`DiagData::run_requested`].
pub fn paint_bottom_bar(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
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

    // Left IPv6 block, measured left-to-right, clamped before the button.
    let v6 = data
        .route_v6
        .as_ref()
        .map(|r| r.next_hop.to_string())
        .unwrap_or_else(|| "NONE".to_owned());
    let mut pen = Pen {
        ctx: &ctx,
        painter: ui.painter(),
        x: rect.min.x,
        cy,
    };
    pen.text("IPv6", theme::exo(9.0), theme::INK_SUB);
    pen.gap(VALUE_GAP);
    pen.text(
        &v6,
        theme::exo_medium(10.0),
        if data.route_v6.is_some() {
            theme::INK_SUB
        } else {
            theme::INK_DIM
        },
    );
}
