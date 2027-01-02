//! P3: the event feed's row painters — firing rows (LED + title + severity
//! badge + duration + detail + inline ACK chip), the ALL-QUIET empty row,
//! the `RECENTLY CLEARED` divider/label/compact log and the honest
//! `+N MORE` overflow note. [`super::paint`] owns the chrome/footer and the
//! hit dispatch; [`super::layout_for`] owns the flow.
//!
//! Red discipline (E19 §12 + the loop palette rule): `#c40606` rides only
//! the active crit firing state (LED + filled badge) — the cleared log's
//! glyphs are monochrome filled/hollow squares, never red.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use super::{
    ActiveKind, DrawerFrame, DrawerLayout, HistoryGlyph, CLEARED_PITCH, EMPTY_H, LINE1_DY,
    LINE2_DY, PAD,
};
use crate::{theme, widgets::processes};

/// The severity badge's height (sharp, 1px-framed or filled).
const BADGE_H: f32 = 14.0;
/// The glyph column's x offset inside a cleared row (stamp → glyph → text).
const GLYPH_DX: f32 = 52.0;
const TEXT_DX: f32 = 64.0;

/// One firing row: the LED + title + severity badge + duration on line 1,
/// the detail + inline ACK chip on line 2 — the generous symmetric row the
/// Var 4B polish asks for.
fn paint_firing_row(
    painter: &egui::Painter,
    layout: &DrawerLayout,
    row: &super::ActiveRow,
    ack: Option<Rect>,
    y: f32,
) {
    let d = layout.drawer;
    let left = d.left() + PAD;
    let right = d.right() - PAD;
    let title_font = theme::exo_medium(theme::MICRO_SIZE);
    let body_font = theme::exo(theme::MICRO_SIZE);
    let cap_font = theme::exo(theme::CAP_SIZE);
    let cy1 = y + LINE1_DY;
    let cy2 = y + LINE2_DY;
    let ctx = painter.ctx();

    // The sharp 4px LED (the P0.1 vector grammar): red only on firing crit.
    let led = match row.kind {
        ActiveKind::FiringCrit => theme::ERROR,
        ActiveKind::FiringWarn => theme::INK_SUB,
        ActiveKind::FiringAcked => theme::INK_DIM,
    };
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(left, cy1 - 2.0), Vec2::splat(4.0)),
        theme::RADIUS_SHARP,
        led,
    );

    // The duration, right-anchored on line 1.
    let dur_w = processes::measure(ctx, cap_font.clone(), &row.duration);
    painter.text(
        Pos2::new(right, cy1),
        Align2::RIGHT_CENTER,
        &row.duration,
        cap_font,
        theme::INK_DIM,
    );

    // The severity badge (line 1, after the title): crit = the filled red
    // (the only red), warn = the crisp bordered badge, acked = dim muted.
    let badge_label = match row.kind {
        ActiveKind::FiringCrit => "CRIT",
        ActiveKind::FiringWarn => "WARN",
        ActiveKind::FiringAcked => "ACKED",
    };
    let badge_w = badge_width(painter, badge_label);
    let title_x = left + 12.0;
    let title_max = (right - dur_w - 16.0 - badge_w - title_x).max(24.0);
    let title = processes::truncate(ctx, &title_font, &row.title, title_max);
    let title_ink = if row.kind == ActiveKind::FiringAcked {
        theme::INK_SUB
    } else {
        theme::INK_PRIMARY
    };
    let title_w = processes::measure(ctx, title_font.clone(), &title);
    painter.text(
        Pos2::new(title_x, cy1),
        Align2::LEFT_CENTER,
        &title,
        title_font,
        title_ink,
    );
    paint_badge(
        painter,
        Pos2::new(title_x + title_w + 8.0 + badge_w / 2.0, cy1),
        badge_label,
        row.kind,
    );

    // The detail line + the inline ACK chip (unacked rows only).
    let ack_reserve = ack.map_or(0.0, |r| d.right() - r.min.x + 8.0);
    painter.text(
        Pos2::new(left, cy2),
        Align2::LEFT_CENTER,
        processes::truncate(
            painter.ctx(),
            &body_font,
            &row.detail,
            (right - ack_reserve - left).max(24.0),
        ),
        body_font,
        if row.kind == ActiveKind::FiringAcked {
            theme::INK_DIM
        } else {
            theme::INK_SUB
        },
    );
    if let Some(rect) = ack {
        paint_action_chip(painter, rect, "ACK", theme::INK_PRIMARY);
    }
}

/// The severity badge's painted width (the chip's text + 10px of pad).
fn badge_width(painter: &egui::Painter, label: &str) -> f32 {
    processes::measure(painter.ctx(), theme::exo(theme::CAP_SIZE), label) + 10.0
}

/// The sharp severity badge centered on the line: crit = filled `#c40606`
/// with white text; warn = crisp sub-bordered with white text; acked = dim
/// guide border with dim text.
fn paint_badge(painter: &egui::Painter, center: Pos2, label: &str, kind: ActiveKind) {
    let font = theme::exo(theme::CAP_SIZE);
    let w = badge_width(painter, label);
    let chip = Rect::from_center_size(center, Vec2::new(w, BADGE_H));
    let (frame_ink, text_ink) = match kind {
        ActiveKind::FiringCrit => (theme::ERROR, theme::INK_PRIMARY),
        ActiveKind::FiringWarn => (theme::INK_SUB, theme::INK_PRIMARY),
        ActiveKind::FiringAcked => (theme::GUIDE_PRIMARY, theme::INK_DIM),
    };
    if kind == ActiveKind::FiringCrit {
        painter.rect_filled(chip, theme::RADIUS_SHARP, theme::ERROR);
    } else {
        painter.rect_stroke(
            chip,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, frame_ink),
            StrokeKind::Middle,
        );
    }
    painter.text(chip.center(), Align2::CENTER_CENTER, label, font, text_ink);
}

/// One sharp action chip (the inline ACK); the layout owns its rect so the
/// paint and the click never diverge.
fn paint_action_chip(painter: &egui::Painter, rect: Rect, label: &str, ink: Color32) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::exo(theme::CAP_SIZE),
        ink,
    );
}

/// The feed's rows + cleared section (the chrome/footer live in
/// [`super::paint`]).
pub(super) fn paint_feed(painter: &egui::Painter, layout: &DrawerLayout, frame: &DrawerFrame<'_>) {
    for (i, &y) in layout.active_ys.iter().enumerate() {
        let ack = layout.ack_rects.get(i).copied().flatten();
        if let Some(row) = frame.active.get(i) {
            paint_firing_row(painter, layout, row, ack, y);
        }
    }
    if let Some(note) = layout.more_note_y {
        painter.text(
            Pos2::new(layout.drawer.left() + PAD, note + 8.0),
            Align2::LEFT_CENTER,
            format!("+{} MORE", frame.active.len() - layout.active_ys.len()),
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    if let Some(empty) = layout.empty_y {
        painter.text(
            Pos2::new(layout.drawer.left() + PAD, empty + EMPTY_H / 2.0),
            Align2::LEFT_CENTER,
            "ALL QUIET — NOTHING FIRING",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    paint_cleared_section(painter, layout, frame);
}

/// The divider hairline, the `RECENTLY CLEARED` label and the compact
/// cleared log (monochrome glyphs — history never goes red).
fn paint_cleared_section(painter: &egui::Painter, layout: &DrawerLayout, frame: &DrawerFrame<'_>) {
    if let Some(divider) = layout.divider_y {
        let d = layout.drawer;
        painter.hline(
            d.left() + 1.0..=d.right() - 1.0,
            divider,
            Stroke::new(1.0, theme::GUIDE_SECONDARY),
        );
    }
    if let Some(label) = layout.label_y {
        painter.text(
            Pos2::new(layout.drawer.left() + PAD, label),
            Align2::LEFT_CENTER,
            "RECENTLY CLEARED",
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    let cap_font = theme::exo(theme::CAP_SIZE);
    let body_font = theme::exo(theme::MICRO_SIZE);
    let left = layout.drawer.left() + PAD;
    for (row, &y) in frame.history.iter().zip(layout.history_ys.iter()) {
        let cy = y + CLEARED_PITCH / 2.0;
        painter.text(
            Pos2::new(left, cy),
            Align2::LEFT_CENTER,
            &row.time,
            cap_font.clone(),
            theme::INK_DIM,
        );
        // The monochrome glyph: filled white = fired crit, filled sub =
        // fired warn, hollow sub = resolved — history never goes red.
        let glyph = Rect::from_min_size(Pos2::new(left + GLYPH_DX, cy - 2.0), Vec2::splat(4.0));
        match row.glyph {
            HistoryGlyph::FiredCrit => {
                painter.rect_filled(glyph, theme::RADIUS_SHARP, theme::INK_PRIMARY);
            }
            HistoryGlyph::FiredWarn => {
                painter.rect_filled(glyph, theme::RADIUS_SHARP, theme::INK_SUB);
            }
            HistoryGlyph::Resolved => {
                painter.rect_stroke(
                    glyph,
                    theme::RADIUS_SHARP,
                    Stroke::new(1.0, theme::INK_SUB),
                    StrokeKind::Middle,
                );
            }
        }
        painter.text(
            Pos2::new(left + TEXT_DX, cy),
            Align2::LEFT_CENTER,
            processes::truncate(
                painter.ctx(),
                &body_font,
                &row.text,
                (layout.drawer.right() - PAD - left - TEXT_DX).max(24.0),
            ),
            body_font.clone(),
            theme::INK_SUB,
        );
    }
}
