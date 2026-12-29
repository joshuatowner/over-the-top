//! T9: the title bar painter — the band chrome (exact-BG fill + 1px bottom
//! hairline), the clickable hostname title, the right rail (session strip →
//! `ALERTS` tag → crit dot/token → state-colored count chip → `i`/gear/`×`
//! cluster) and the OFF-state dim reopen chip. The app owns every string;
//! this module lays out (via [`title_bar_layout`]) and paints, reporting the
//! [`HeaderHit`]s.

use eframe::egui::{self, Align2, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use super::{title_bar_layout, ChipState, HeaderFrame, HeaderHit, BAR_HEIGHT};
use crate::theme;

/// The hover underline's offset below the title's box (2px — inside the
/// 30px band, clear of the bottom hairline).
const TITLE_UNDERLINE_GAP: f32 = 2.0;

/// Paints the ON-state title bar into `ui`'s full rect: the band chrome +
/// the hostname title + the right rail. Returns the clicked chip (if any).
pub fn paint_title_bar(ui: &mut egui::Ui, frame: &HeaderFrame<'_>) -> Option<HeaderHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    let layout = title_bar_layout(&ctx, screen, frame);
    // Hit senses first (the two-pass pattern: the painter's immutable borrow
    // of `ui` must never outlive a mutable `allocate_rect`).
    let chip_resp = ui
        .allocate_rect(layout.chip, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let title_resp = ui
        .allocate_rect(layout.title, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let mut hit = None;
    for (rect, kind) in
        layout
            .cluster
            .iter()
            .zip([HeaderHit::Info, HeaderHit::Gear, HeaderHit::Close])
    {
        let resp = ui
            .allocate_rect(*rect, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            hit = Some(kind);
        }
    }
    let painter = ui.painter();
    paint_band_chrome(painter, screen);
    // Band-local vertical anchor (the band is the top `BAR_HEIGHT` of the
    // screen — same anchor as [`title_bar_layout`]).
    let cy = screen.min.y + BAR_HEIGHT / 2.0;
    // The hostname title: the clickable left title (the hover brightens +
    // underlines; the click opens the SysInfo detail view).
    paint_title(painter, layout.title, frame.title(), title_resp.hovered());
    // The session strip (drops on tight canvases — the layout owns the
    // degradation).
    if let Some(session) = layout.session {
        painter.text(
            Pos2::new(session.max.x, cy),
            Align2::RIGHT_CENTER,
            frame.session,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    // The `ALERTS` tag + the crit group + the count chip (drawer trigger).
    painter.text(
        Pos2::new(layout.label.min.x, cy),
        Align2::LEFT_CENTER,
        "ALERTS",
        theme::exo(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    let state = ChipState::of(frame.count, frame.crit);
    if let (Some(token), Some(dot)) = (layout.crit_token, layout.dot) {
        painter.text(
            Pos2::new(token.min.x, cy),
            Align2::LEFT_CENTER,
            "CRIT",
            theme::exo(theme::MICRO_SIZE),
            theme::ERROR,
        );
        painter.rect_filled(dot, theme::RADIUS_SHARP, theme::ERROR);
    }
    painter.rect_stroke(
        layout.chip,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, state.frame()),
        StrokeKind::Middle,
    );
    painter.text(
        layout.chip.center(),
        Align2::CENTER_CENTER,
        frame.count.to_string(),
        theme::exo(theme::LABEL_SIZE),
        state.digit(),
    );
    // The cluster frames + glyphs (the senses above already own the hits).
    paint_cluster(painter, layout.cluster);
    // The cluster wins a same-frame double-hit; otherwise the hostname title
    // (the SysInfo trigger) dispatches, then the chip (the drawer trigger).
    if hit.is_none() && title_resp.clicked() {
        Some(HeaderHit::Hostname)
    } else if hit.is_none() && chip_resp.clicked() {
        Some(HeaderHit::Drawer)
    } else {
        hit
    }
}

/// The hostname title: the 12px mid-tone rail type, left-anchored in
/// `rect`. The hover affordance brightens the ink one step
/// (`INK_SUB` → `INK_PRIMARY`) and draws a subtle underline below the box —
/// the click opens the SysInfo detail view.
fn paint_title(painter: &egui::Painter, rect: Rect, text: &str, hovered: bool) {
    painter.text(
        Pos2::new(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::exo(theme::LABEL_SIZE),
        if hovered {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    if hovered {
        let y = rect.max.y + TITLE_UNDERLINE_GAP;
        painter.line_segment(
            [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
            Stroke::new(1.0, theme::INK_SUB),
        );
    }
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

/// The `i` / gear / `×` cluster: the chip frames + the vector glyphs.
fn paint_cluster(painter: &egui::Painter, cluster: [Rect; 3]) {
    for rect in cluster {
        paint_chip_frame(painter, rect);
    }
    painter.text(
        cluster[0].center(),
        Align2::CENTER_CENTER,
        "i",
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    paint_gear(painter, cluster[1].center());
    paint_close_x(painter, cluster[2].center());
}

/// The shared 18×18 cluster chip frame (1px `#4D4D4D`, dead sharp).
fn paint_chip_frame(painter: &egui::Painter, rect: Rect) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
}

/// The gear vector (AB-1): a thick rim ring with four blunt diagonal teeth —
/// at the 18px chip size a thin 6-spoke cog resolves as a spiky sun, so the
/// silhouette carries a heavy rim and short square teeth instead (vectors
/// only: Exo lacks the glyph).
fn paint_gear(painter: &egui::Painter, center: Pos2) {
    let stroke = Stroke::new(1.5, theme::INK_SUB);
    painter.circle_stroke(center, 3.25, stroke);
    for i in 0..4 {
        let angle = std::f32::consts::FRAC_PI_4 + i as f32 * std::f32::consts::FRAC_PI_2;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment([center + dir * 3.25, center + dir * 5.75], stroke);
    }
}

/// The `×` close vector: two crossing 1px lines (the Exo `✕` glyph coverage
/// is uncertain — the close chrome is drawn, never typed).
fn paint_close_x(painter: &egui::Painter, center: Pos2) {
    let r = 4.0;
    let stroke = Stroke::new(1.0, theme::INK_SUB);
    painter.line_segment(
        [center + Vec2::new(-r, -r), center + Vec2::new(r, r)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-r, r), center + Vec2::new(r, -r)],
        stroke,
    );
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
