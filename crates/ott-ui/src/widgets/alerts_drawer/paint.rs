//! P3: the alerts drawer painter — the floating Var 4B card's chrome
//! (subtle dark drop shadow, exact-BG fill, crisp 1px `#4D4D4D` frame, the
//! `EVENT FEED` header band, the footer configure link) plus the hit
//! senses and the [`DrawerHit`] dispatch. [`super::layout_for`] resolves
//! the flow once; [`super::feed`] paints the rows.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use super::feed::paint_feed;
use super::{
    layout_for, DrawerFrame, DrawerHit, DrawerLayout, CONFIGURE_LINK_TEXT, FOOTER_H, HEADER_H, PAD,
};
use crate::{theme, widgets::processes};

/// Paints the drawer into `ui` (the full screen rect — the card floats 8px
/// below the bar band, right edge under the alert group). Returns the
/// clicked target.
pub fn paint_drawer(ui: &mut egui::Ui, frame: &DrawerFrame<'_>) -> Option<DrawerHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    let layout = layout_for(&ctx, screen, frame);
    // Hit senses first (the two-pass pattern: the painter's immutable
    // borrow of `ui` must never outlive a mutable `allocate_rect`).
    let mut hit = None;
    let close = ui
        .allocate_rect(layout.close, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let ack_clicked = clicked_index(&layout.ack_rects, ui);
    let link = ui
        .allocate_rect(layout.link_rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    paint_chrome(painter, &layout, frame);
    paint_feed(painter, &layout, frame);
    paint_footer(painter, &layout);
    // Dispatch in a fixed priority order (the targets never overlap, but
    // the order keeps the contract explicit).
    if close.clicked() {
        hit = Some(DrawerHit::Close);
    } else if let Some(i) = ack_clicked {
        hit = Some(DrawerHit::Ack(i));
    } else if link.clicked() {
        hit = Some(DrawerHit::OpenEditor);
    }
    hit
}

/// The first clicked index among the layout's hit rects (the two-pass
/// pattern: the senses are allocated here, the paint pass follows).
fn clicked_index(rects: &[Option<Rect>], ui: &mut egui::Ui) -> Option<usize> {
    for (i, rect) in rects.iter().enumerate() {
        if let Some(rect) = rect {
            let resp = ui
                .allocate_rect(*rect, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                return Some(i);
            }
        }
    }
    None
}

/// The card chrome: the subtle dark elevation shadow, the BG fill + the
/// crisp 1px `#4D4D4D` frame, the `EVENT FEED` header band (title + count
/// chip + close cross) and its hairline. Zero stem line, zero pointer —
/// the Var 4B floating grammar.
fn paint_chrome(painter: &egui::Painter, layout: &DrawerLayout, frame: &DrawerFrame<'_>) {
    let d = layout.drawer;
    // The shadow: the sharp +4/+4 offset rect, black 28% (the P0.1
    // rectilinear elevation grammar — subtle, never a glow).
    painter.rect_filled(
        Rect::from_min_size(d.min + Vec2::new(4.0, 4.0), d.size()),
        theme::RADIUS_SHARP,
        Color32::from_black_alpha(71),
    );
    // The card body: the exact-BG fill + the crisp 1px `#4D4D4D` frame.
    painter.rect_filled(d, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        d,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    // The header band: the `EVENT FEED` title + the live count chip + the
    // close cross, over a crisp hairline.
    let title_y = d.top() + HEADER_H / 2.0;
    let title_font = theme::exo_medium(theme::MICRO_SIZE);
    painter.text(
        Pos2::new(d.left() + PAD, title_y),
        Align2::LEFT_CENTER,
        "EVENT FEED",
        title_font.clone(),
        theme::INK_PRIMARY,
    );
    let title_w = processes::measure(painter.ctx(), title_font, "EVENT FEED");
    paint_count_box(
        painter,
        Pos2::new(d.left() + PAD + title_w + 10.0, title_y - 9.0),
        frame.count,
    );
    let cross = layout.close.center();
    for (a, b) in [
        (
            Pos2::new(cross.x - 5.0, cross.y - 5.0),
            Pos2::new(cross.x + 5.0, cross.y + 5.0),
        ),
        (
            Pos2::new(cross.x + 5.0, cross.y - 5.0),
            Pos2::new(cross.x - 5.0, cross.y + 5.0),
        ),
    ] {
        painter.line_segment([a, b], Stroke::new(1.0, theme::INK_SUB));
    }
    let hline_y = d.top() + HEADER_H - 0.5;
    painter.hline(
        d.left()..=d.right(),
        hline_y,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
}

/// The footer: the hairline and the quiet `CONFIGURE RULES →` link (the
/// `OpenEditor` hit) — the only chrome left where the rule ledger lived.
fn paint_footer(painter: &egui::Painter, layout: &DrawerLayout) {
    let d = layout.drawer;
    painter.hline(
        d.left()..=d.right(),
        layout.footer_hline_y - 0.5,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    painter.text(
        Pos2::new(d.left() + PAD, layout.footer_hline_y + FOOTER_H / 2.0),
        Align2::LEFT_CENTER,
        CONFIGURE_LINK_TEXT,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}

/// The header's live count chip: the 1px-framed 22×18 box with the centred
/// visible-firing count.
fn paint_count_box(painter: &egui::Painter, min: Pos2, count: usize) {
    let box_ = Rect::from_min_size(min, Vec2::new(22.0, 18.0));
    painter.rect_stroke(
        box_,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    painter.text(
        box_.center(),
        Align2::CENTER_CENTER,
        count.to_string(),
        theme::exo(theme::TAG_SIZE),
        theme::INK_PRIMARY,
    );
}
