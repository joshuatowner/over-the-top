//! W1b: the title bar painter — the band chrome (exact-BG fill + 1px bottom
//! hairline), the Fastfetch-matched `user@hostname` title (dim `@`), the
//! local clock readout and the harmonized Round 4 right rail (borderless
//! alert group → Gear 4 hex-bolt → Tuck 4 mitered chevron) + the OFF-state
//! dim reopen chip. The app owns every string; this module lays out (via
//! [`title_bar_layout`]) and paints, reporting the [`HeaderHit`]s.
//!
//! Icon discipline (the mock's "one pen"): every stroked edge rides the
//! uniform [`ICON_STROKE`] width — the triangle/hex outlines are closed
//! path shapes (miter joins), the chevron is ONE open mitered stroke (zero
//! apex spike), the bore ring + tuck bar are plain strokes, and the firing
//! micro-triangle is the only filled glyph. `#c40606` fires strictly on the
//! firing state (E19 §12).

use eframe::egui::{self, Align2, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};

use super::{
    title_bar_layout, AlertState, HeaderFrame, HeaderHit, BAR_HEIGHT, BORE_R, COUNT_GAP, HEX_R,
    ICON_STROKE, ICON_W, MICRO_SCALE, TRI_DY, TRI_HW, TUCK_APEX_DY, TUCK_BAR_DY, TUCK_CH_H,
    TUCK_CH_W, TUCK_SPAN,
};
use crate::theme;

/// The hover underline's offset below the title's box (2px — inside the
/// band, clear of the bottom hairline).
const TITLE_UNDERLINE_GAP: f32 = 2.0;

/// Paints the ON-state title bar into `ui`'s full rect: the band chrome +
/// the `user@hostname` title + the right rail. Returns the clicked hit (if
/// any).
pub fn paint_title_bar(ui: &mut egui::Ui, frame: &HeaderFrame<'_>) -> Option<HeaderHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    let layout = title_bar_layout(&ctx, screen, frame);
    // Hit senses first (the two-pass pattern: the painter's immutable borrow
    // of `ui` must never outlive a mutable `allocate_rect`).
    let mut hit = None;
    let mut title_hovered = false;
    for (rect, kind) in [
        (layout.title, HeaderHit::Hostname),
        (layout.alerts, HeaderHit::Drawer),
        (layout.gear, HeaderHit::Gear),
        (layout.tuck, HeaderHit::Tuck),
    ] {
        let resp = ui
            .allocate_rect(rect, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            hit = Some(kind);
        }
        if kind == HeaderHit::Hostname {
            title_hovered = resp.hovered();
        }
    }
    let painter = ui.painter();
    paint_band_chrome(painter, screen);
    // Band-local vertical anchor (the band is the top `BAR_HEIGHT` of the
    // screen — same anchor as [`title_bar_layout`]).
    let cy = screen.min.y + BAR_HEIGHT / 2.0;
    // The `user@hostname` title: the clickable left title (the hover
    // underlines; the click opens the SysInfo detail view).
    paint_title(painter, layout.title, frame, title_hovered);
    // The local clock readout (the W1a 12/24-hour grammar).
    painter.text(
        Pos2::new(layout.clock.min.x, cy),
        Align2::LEFT_CENTER,
        frame.clock,
        super::clock_font(),
        theme::INK_PRIMARY,
    );
    // The borderless alert group + the harmonized icon pair.
    paint_alert_group(painter, layout.alerts, frame.count);
    paint_gear(painter, layout.gear.center());
    paint_tuck(painter, layout.tuck.center());
    hit
}

/// The band chrome: the exact-BG fill (merged into the canvas) + the 1px
/// `#4D4D4D` bottom hairline at the band's lower edge.
fn paint_band_chrome(painter: &egui::Painter, screen: Rect) {
    let band = Rect::from_min_size(screen.min, Vec2::new(screen.width(), BAR_HEIGHT));
    painter.rect_filled(band, theme::RADIUS_SHARP, theme::BG);
    painter.hline(
        screen.min.x..=screen.max.x,
        band.max.y - 0.5,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// The `user@hostname` title: the user + host halves ride the primary ink
/// with the `@` dimmed one step (the Fastfetch match), left-anchored in
/// `rect`. The hover affordance draws a subtle underline below the box — the
/// click opens the SysInfo detail view. With no username the single label
/// (host or brand wordmark) paints whole.
fn paint_title(painter: &egui::Painter, rect: Rect, frame: &HeaderFrame<'_>, hovered: bool) {
    let ctx = painter.ctx();
    let font = super::title_font();
    let cy = rect.center().y;
    let user = frame.username.trim();
    let host = frame.hostname.trim();
    let mut x = rect.min.x;
    if !user.is_empty() && !host.is_empty() {
        for (text, ink) in [(user, theme::INK_PRIMARY), ("@", theme::INK_DIM)] {
            let w = crate::widgets::processes::measure(ctx, font.clone(), text);
            painter.text(
                Pos2::new(x, cy),
                Align2::LEFT_CENTER,
                text,
                font.clone(),
                ink,
            );
            x += w;
        }
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            host,
            font,
            theme::INK_PRIMARY,
        );
    } else {
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            frame.title(),
            super::title_font(),
            theme::INK_PRIMARY,
        );
    }
    if hovered {
        let y = rect.max.y + TITLE_UNDERLINE_GAP;
        painter.line_segment(
            [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
            Stroke::new(1.0, theme::INK_SUB),
        );
    }
}

/// The borderless alert group: the warning triangle centered in the glyph
/// column + the count. Quiet keeps the hollow dim grammar; firing flips the
/// outline, the nested solid micro-triangle and the count to `#c40606`
/// (E19 §12 — the bar's only red). Zero outer box/border.
fn paint_alert_group(painter: &egui::Painter, rect: Rect, count: usize) {
    let state = AlertState::of(count);
    let ink = state.ink();
    let cy = rect.center().y;
    let cx = rect.min.x + ICON_W / 2.0;
    let tri = [
        Pos2::new(cx, cy - TRI_DY),
        Pos2::new(cx - TRI_HW, cy + TRI_DY),
        Pos2::new(cx + TRI_HW, cy + TRI_DY),
    ];
    painter.add(Shape::closed_line(tri.to_vec(), stroke(ink)));
    if state == AlertState::Firing {
        // The nested inner micro-triangle, scaled about the glyph centroid
        // so the echo stays concentric with the outer outline.
        let cdy = TRI_DY / 3.0;
        let iy = cy + cdy;
        let micro = [
            Pos2::new(cx, iy - (TRI_DY + cdy) * MICRO_SCALE),
            Pos2::new(cx - TRI_HW * MICRO_SCALE, iy + (TRI_DY - cdy) * MICRO_SCALE),
            Pos2::new(cx + TRI_HW * MICRO_SCALE, iy + (TRI_DY - cdy) * MICRO_SCALE),
        ];
        painter.add(Shape::convex_polygon(
            micro.to_vec(),
            theme::ERROR,
            egui::epaint::PathStroke::NONE,
        ));
    }
    painter.text(
        Pos2::new(rect.min.x + ICON_W + COUNT_GAP, cy),
        Align2::LEFT_CENTER,
        count.to_string(),
        super::count_font(),
        ink,
    );
}

/// The Gear 4 glyph: the flat-top hex-bolt outline (one pen) + the inner
/// bore ring — the machined settings vector (Exo lacks the glyph).
fn paint_gear(painter: &egui::Painter, center: Pos2) {
    let pts: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::FRAC_PI_3;
            center + Vec2::new(angle.cos(), angle.sin()) * HEX_R
        })
        .collect();
    painter.add(Shape::closed_line(pts, stroke(theme::INK_SUB)));
    painter.circle_stroke(center, BORE_R, Stroke::new(ICON_STROKE, theme::INK_SUB));
}

/// The Tuck 4 glyph: the bold top bar + the up chevron — the chevron rides
/// ONE open mitered stroke (epaint's path join, zero stray apex spike where
/// the old two-line draw overlapped its line caps).
fn paint_tuck(painter: &egui::Painter, center: Pos2) {
    let bar_y = center.y + TUCK_BAR_DY;
    painter.line_segment(
        [
            Pos2::new(center.x - TUCK_SPAN, bar_y),
            Pos2::new(center.x + TUCK_SPAN, bar_y),
        ],
        Stroke::new(ICON_STROKE, theme::INK_SUB),
    );
    let apex_y = center.y + TUCK_APEX_DY;
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - TUCK_CH_W, apex_y + TUCK_CH_H),
            Pos2::new(center.x, apex_y),
            Pos2::new(center.x + TUCK_CH_W, apex_y + TUCK_CH_H),
        ],
        stroke(theme::INK_SUB),
    ));
}

/// The one pen's [`Stroke`] for a given ink (the uniform icon width).
fn stroke(ink: eframe::egui::Color32) -> Stroke {
    Stroke::new(ICON_STROKE, ink)
}

/// Paints the OFF-state dim reopen chip (`ALERTS <n> · ALT+A`) floating
/// top-right in the lattice margin — the subtle corner toggle for the hidden
/// chrome (0px reserved gap, the bar-free layout untouched). Returns
/// [`HeaderHit::Reopen`] when the chip is clicked.
pub fn paint_reopen_chip(ui: &mut egui::Ui, count: usize) -> Option<HeaderHit> {
    let screen = ui.max_rect();
    let rect = super::reopen_chip_rect(ui.ctx(), screen, count);
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
        StrokeKind::Middle,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("ALERTS {count} · ALT+A"),
        theme::exo(theme::LABEL_SIZE),
        theme::INK_DIM,
    );
    if resp.clicked() {
        Some(HeaderHit::Reopen)
    } else {
        None
    }
}
