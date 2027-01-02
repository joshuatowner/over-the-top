//! W1b → v01311 R6: the title bar painter — the band chrome (exact-BG fill +
//! the D1 inset 1px bottom hairline), the Fastfetch-matched
//! `user@hostname` title + the S4 info square (dim `@`, shared SysInfo
//! trigger), the local clock readout, the harmonized Round 4 right rail
//! (borderless alert group → Gear 4 hex-bolt → Tuck 4 mitered chevron, all
//! white-on-hover) and the OFF-state C1 Minimal Corner Un-Tuck. The app
//! owns every string; this module lays out (via [`title_bar_layout`]) and
//! paints, reporting the [`HeaderHit`]s.
//!
//! Icon discipline (the mock's "one pen"): every stroked edge rides the
//! uniform [`ICON_STROKE`] width — the triangle/hex outlines are closed
//! path shapes (miter joins), the chevron is ONE open mitered stroke (zero
//! apex spike), the bore ring + tuck bar are plain strokes, and the firing
//! micro-triangle is the only filled glyph. `#c40606` fires strictly on the
//! firing state (E19 §12); hover flips the quiet inks to crisp white so
//! clickability is immediately obvious.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};

use super::{
    title_bar_layout, AlertState, HeaderFrame, HeaderHit, BAR_HEIGHT, BORE_R, CORNER_GAP,
    COUNT_GAP, HEX_R, ICON_HIT, ICON_STROKE, ICON_W, INFO_DOT_DY, INFO_DOT_R, INFO_STEM_BOT_DY,
    INFO_STEM_TOP_DY, MICRO_SCALE, TRI_DY, TRI_HW, TUCK_APEX_DY, TUCK_BAR_DY, TUCK_CH_H, TUCK_CH_W,
    TUCK_SPAN,
};
use crate::{layout, theme};

/// The hover underline's offset below the title's box (2px — inside the
/// band, clear of the bottom hairline).
const TITLE_UNDERLINE_GAP: f32 = 2.0;

/// Paints the ON-state title bar into `ui`'s full rect: the band chrome +
/// the `user@hostname` title + the S4 info square + the right rail. Returns
/// the clicked hit (if any). R6: every clickable control tracks its own
/// hover — the quiet inks flip to crisp white while the pointer rides them
/// (firing alerts keep their red).
pub fn paint_title_bar(ui: &mut egui::Ui, frame: &HeaderFrame<'_>) -> Option<HeaderHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    let layout = title_bar_layout(&ctx, screen, frame);
    // Hit senses first (the two-pass pattern: the painter's immutable borrow
    // of `ui` must never outlive a mutable `allocate_rect`).
    let mut hit = None;
    let mut title_hovered = false;
    let mut alerts_hovered = false;
    let mut gear_hovered = false;
    let mut tuck_hovered = false;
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
        match kind {
            HeaderHit::Hostname => title_hovered = resp.hovered(),
            HeaderHit::Drawer => alerts_hovered = resp.hovered(),
            HeaderHit::Gear => gear_hovered = resp.hovered(),
            HeaderHit::Tuck => tuck_hovered = resp.hovered(),
            HeaderHit::Reopen => {}
        }
    }
    // The S4 info square shares the title's SysInfo trigger + hover.
    let info_resp = ui
        .allocate_rect(layout.info, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if info_resp.clicked() {
        hit = Some(HeaderHit::Hostname);
    }
    title_hovered |= info_resp.hovered();
    let painter = ui.painter();
    paint_band_chrome(painter, screen);
    // Band-local vertical anchor (the band is the top `BAR_HEIGHT` of the
    // screen — same anchor as [`title_bar_layout`]).
    let cy = screen.min.y + BAR_HEIGHT / 2.0;
    // The `user@hostname` title + the S4 square right of it: the hover
    // underlines; the click opens the SysInfo detail view.
    paint_title(painter, layout.title, frame, title_hovered);
    paint_info(painter, layout.info, title_hovered);
    // The local clock readout (the W1a 12/24-hour grammar).
    painter.text(
        Pos2::new(layout.clock.min.x, cy),
        Align2::LEFT_CENTER,
        frame.clock,
        super::clock_font(),
        theme::INK_PRIMARY,
    );
    // The borderless alert group + the harmonized icon pair (white-on-hover).
    paint_alert_group(
        painter,
        layout.alerts,
        frame.count,
        alerts_ink(alerts_hovered, frame.count),
    );
    paint_gear(painter, layout.gear.center(), gear_hovered);
    paint_tuck(painter, layout.tuck.center(), tuck_hovered);
    hit
}

/// The band chrome: the exact-BG fill (merged into the canvas) + the D1
/// inset 1px `#4D4D4D` bottom hairline — inset by the lattice padding on
/// both edges so the divider sits flush with the dashboard panel edges
/// below instead of running edge-to-edge (clamped for narrow canvases).
fn paint_band_chrome(painter: &egui::Painter, screen: Rect) {
    let band = Rect::from_min_size(screen.min, Vec2::new(screen.width(), BAR_HEIGHT));
    painter.rect_filled(band, theme::RADIUS_SHARP, theme::BG);
    let pad = layout::LATTICE_PADDING
        .min((screen.width() - 8.0) / 2.0)
        .max(0.0);
    painter.hline(
        (screen.min.x + pad)..=(screen.max.x - pad),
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
/// column + the count. Quiet keeps the hollow grammar at the passed ink
/// (dim at rest, crisp white on hover); firing flips the outline, the
/// nested solid micro-triangle and the count to `#c40606` (E19 §12 — the
/// bar's only red, hover never dilutes it). Zero outer box/border.
fn paint_alert_group(painter: &egui::Painter, rect: Rect, count: usize, ink: Color32) {
    let state = AlertState::of(count);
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
/// bore ring — the machined settings vector (Exo lacks the glyph). The
/// quiet ink flips crisp white on hover (R6: clickability obvious).
fn paint_gear(painter: &egui::Painter, center: Pos2, hovered: bool) {
    let ink = hover_ink(hovered);
    let pts: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::FRAC_PI_3;
            center + Vec2::new(angle.cos(), angle.sin()) * HEX_R
        })
        .collect();
    painter.add(Shape::closed_line(pts, stroke(ink)));
    painter.circle_stroke(center, BORE_R, Stroke::new(ICON_STROKE, ink));
}

/// The Tuck 4 glyph: the bold top bar + the up chevron — the chevron rides
/// ONE open mitered stroke (epaint's path join, zero stray apex spike where
/// the old two-line draw overlapped its line caps). The quiet ink flips
/// crisp white on hover (R6).
fn paint_tuck(painter: &egui::Painter, center: Pos2, hovered: bool) {
    let ink = hover_ink(hovered);
    let bar_y = center.y + TUCK_BAR_DY;
    painter.line_segment(
        [
            Pos2::new(center.x - TUCK_SPAN, bar_y),
            Pos2::new(center.x + TUCK_SPAN, bar_y),
        ],
        Stroke::new(ICON_STROKE, ink),
    );
    let apex_y = center.y + TUCK_APEX_DY;
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - TUCK_CH_W, apex_y + TUCK_CH_H),
            Pos2::new(center.x, apex_y),
            Pos2::new(center.x + TUCK_CH_W, apex_y + TUCK_CH_H),
        ],
        stroke(ink),
    ));
}

/// The inverted Tuck 4 (the C1 corner's reveal glyph): the bottom bar +
/// the down chevron — the hide glyph's exact mirror, one pen.
fn paint_reveal_tuck(painter: &egui::Painter, center: Pos2, ink: Color32) {
    let bar_y = center.y - TUCK_BAR_DY;
    painter.line_segment(
        [
            Pos2::new(center.x - TUCK_SPAN, bar_y),
            Pos2::new(center.x + TUCK_SPAN, bar_y),
        ],
        stroke(ink),
    );
    let apex_y = center.y - TUCK_APEX_DY;
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - TUCK_CH_W, apex_y - TUCK_CH_H),
            Pos2::new(center.x, apex_y),
            Pos2::new(center.x + TUCK_CH_W, apex_y - TUCK_CH_H),
        ],
        stroke(ink),
    ));
}

/// The S4 info square: the 1.4px sharp frame + the crisp `i` stem + dot,
/// [`super::INFO_GAP`] right of the title. Default quiet sub ink; the
/// title's shared hover flips it crisp white.
fn paint_info(painter: &egui::Painter, rect: Rect, hovered: bool) {
    let ink = hover_ink(hovered);
    painter.rect_stroke(rect, theme::RADIUS_SHARP, stroke(ink), StrokeKind::Middle);
    let c = rect.center();
    painter.circle_filled(Pos2::new(c.x, c.y + INFO_DOT_DY), INFO_DOT_R, ink);
    painter.line_segment(
        [
            Pos2::new(c.x, c.y + INFO_STEM_TOP_DY),
            Pos2::new(c.x, c.y + INFO_STEM_BOT_DY),
        ],
        stroke(ink),
    );
}

/// The white-on-hover ink (R6): crisp white while the pointer rides the
/// control, the quiet sub ink otherwise.
fn hover_ink(hovered: bool) -> Color32 {
    if hovered {
        theme::INK_PRIMARY
    } else {
        theme::INK_SUB
    }
}

/// The alert group's ink: the quiet state rides the white-on-hover ladder;
/// firing keeps the bar's only `#c40606` (hover never dilutes it).
fn alerts_ink(hovered: bool, count: usize) -> Color32 {
    match AlertState::of(count) {
        AlertState::Firing => theme::ERROR,
        AlertState::Quiet => {
            if hovered {
                theme::INK_PRIMARY
            } else {
                theme::INK_DIM
            }
        }
    }
}

/// The one pen's [`Stroke`] for a given ink (the uniform icon width).
fn stroke(ink: Color32) -> Stroke {
    Stroke::new(ICON_STROKE, ink)
}

/// Paints the OFF-state C1 Minimal Corner Un-Tuck: the borderless alert
/// triangle + count beside the inverted Tuck glyph, tucked inside the
/// top-right lattice margin (zero reserved top-bar strip, the bar-free
/// layout untouched). Quiet rides dim ink and the whole corner group flips
/// crisp white on hover; firing keeps its `#c40606` echo. Returns
/// [`HeaderHit::Reopen`] when the corner is clicked.
pub fn paint_reopen_chip(ui: &mut egui::Ui, count: usize) -> Option<HeaderHit> {
    let screen = ui.max_rect();
    let rect = super::reopen_chip_rect(ui.ctx(), screen, count);
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let painter = ui.painter();
    let ctx = painter.ctx();
    let cy = rect.center().y;
    // The alert group's sub-rect — the rail's exact triangle + count
    // grammar — then the [`super::CORNER_GAP`] + the inverted Tuck glyph.
    let text_w = crate::widgets::processes::measure(ctx, super::count_font(), &count.to_string());
    let alert_w = ICON_W + COUNT_GAP + text_w;
    let alert_rect = Rect::from_min_size(
        Pos2::new(rect.min.x, cy - ICON_HIT / 2.0),
        Vec2::new(alert_w, ICON_HIT),
    );
    let quiet = if hovered {
        theme::INK_PRIMARY
    } else {
        theme::INK_DIM
    };
    paint_alert_group(painter, alert_rect, count, alerts_ink(hovered, count));
    let tuck_cx = rect.min.x + alert_w + CORNER_GAP + ICON_W / 2.0;
    paint_reveal_tuck(painter, Pos2::new(tuck_cx, cy), quiet);
    if resp.clicked() {
        Some(HeaderHit::Reopen)
    } else {
        None
    }
}
