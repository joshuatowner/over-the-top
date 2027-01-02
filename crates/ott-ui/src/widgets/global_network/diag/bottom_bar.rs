//! UN5 / v01310 DF2 → v01311 N1 (Diag Option C): the DIAG bottom bar —
//! a crisp `RE-TEST` right (`RUNNING...` while a sweep is in flight) and
//! the quiet `LAST RUN <age> AGO` left when a trace has landed. N1 moved
//! the IPv6 state up into the LINK & ROUTE column ([`lower`](super::lower))
//! — the bar keeps the re-test control + the run age only. DF2 had already
//! promoted the DNS lane out of this bar into the first-party Circle-in-
//! Circle fork node ([`fork`](super::fork)). Zero slop: no cards, no
//! disclaimers.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::diag_data::DiagData;

/// Bottom-bar height (the button band).
pub const BAR_H: f32 = 22.0;
/// RE-TEST button side padding.
const BTN_PAD_X: f32 = 14.0;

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

    // Left quiet run age — `LAST RUN 4 MIN AGO` once a trace has landed
    // (N1: the IPv6 state lives in LINK & ROUTE now; never a fake zero).
    if let Some(age) = &data.trace_age {
        let token = format!("LAST RUN {age} AGO");
        label_node(&ctx, &token);
        ui.painter().text(
            Pos2::new(rect.min.x, cy),
            Align2::LEFT_CENTER,
            &token,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
}
