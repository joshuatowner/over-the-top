//! AL5: the alerts drawer painter — the r2 expanded-drawer grammar refined
//! to the sharp HUD (0px corners, the monochrome tones, `#c40606` only on
//! firing crit). [`super::layout_for`] resolves the flow once; this module
//! paints the chrome/footer and allocates the click senses, reporting the
//! [`DrawerHit`]s. The three columns' painters live in [`super::columns`].

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use super::columns::{paint_active_column, paint_history_column, paint_rules_column};
use super::{
    layout_for, DrawerFrame, DrawerHit, DrawerLayout, COL_HDR_BASELINE, EDITOR_LINK_TEXT,
    HDR_HLINE_Y, NOTE_LINE_H, PAD, SEP_TOP, TITLE_BASELINE,
};
use crate::{theme, widgets::processes};

/// Paints the drawer into `ui` (the full screen rect — the drawer anchors
/// itself right-anchored under the bar band, its left edge seating on the
/// nearest boundary of `panels`, the live layout's panel rects). Returns
/// the clicked target.
pub fn paint_drawer(
    ui: &mut egui::Ui,
    frame: &DrawerFrame<'_>,
    panels: &[(crate::layout::Panel, Rect)],
) -> Option<DrawerHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    let layout = layout_for(&ctx, screen, frame, panels);
    // Hit senses first (the two-pass pattern: the painter's immutable
    // borrow of `ui` must never outlive a mutable `allocate_rect`).
    let mut hit = None;
    let close = ui
        .allocate_rect(layout.close, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let ack_clicked = clicked_index(&layout.ack_rects, ui);
    let snooze_clicked = clicked_index(&layout.snooze_rects, ui);
    let toggle_clicked = clicked_index(&layout.rule_toggles, ui);
    let test = ui
        .allocate_rect(layout.test_rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let reload = ui
        .allocate_rect(layout.reload_rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let editor = ui
        .allocate_rect(layout.editor_link, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    paint_chrome(painter, &layout, frame);
    paint_active_column(painter, &layout, frame);
    paint_history_column(painter, &ctx, &layout, frame);
    paint_rules_column(painter, &ctx, &layout, frame);
    paint_footer(painter, &layout, frame);
    // Dispatch in a fixed priority order (the targets never overlap, but
    // the order keeps the contract explicit).
    if close.clicked() {
        hit = Some(DrawerHit::Close);
    } else if let Some(i) = ack_clicked {
        hit = Some(DrawerHit::Ack(i));
    } else if let Some(i) = snooze_clicked {
        hit = Some(DrawerHit::Snooze(i));
    } else if let Some(i) = toggle_clicked {
        hit = Some(DrawerHit::RuleToggle(i));
    } else if test.clicked() {
        hit = Some(DrawerHit::TestAlert);
    } else if reload.clicked() {
        hit = Some(DrawerHit::ReloadRules);
    } else if editor.clicked() {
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

/// The drawer chrome: the sharp drop shadow, the BG fill + 1px frame, the
/// header band (the opt1 `ALERTS` title + count box + engine meta + `×`),
/// the hairline, the column headers and the separators (trimmed before the
/// footer hairline — the r2 defect).
fn paint_chrome(painter: &egui::Painter, layout: &DrawerLayout, frame: &DrawerFrame<'_>) {
    let d = layout.drawer;
    // The shadow: the r2 +4/+4 offset rect, black 28% — sharp (P0.1).
    painter.rect_filled(
        Rect::from_min_size(d.min + Vec2::new(4.0, 4.0), d.size()),
        theme::RADIUS_SHARP,
        Color32::from_black_alpha(71),
    );
    // The drawer body: the exact-BG fill + the 1px `#4D4D4D` frame.
    painter.rect_filled(d, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        d,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    // Header (the opt1 dropdown grammar): the `ALERTS` title + the live
    // count box + the engine meta + the close cross.
    let title_y = d.top() + TITLE_BASELINE - 4.0;
    let title_font = theme::exo_medium(theme::TAG_SIZE);
    painter.text(
        Pos2::new(d.left() + PAD, title_y),
        Align2::LEFT_CENTER,
        "ALERTS",
        title_font.clone(),
        theme::INK_PRIMARY,
    );
    let title_w = processes::measure(painter.ctx(), title_font, "ALERTS");
    paint_count_box(
        painter,
        Pos2::new(d.left() + PAD + title_w + 10.0, title_y - 9.0),
        frame.count,
    );
    painter.text(
        Pos2::new(d.right() - 40.0, title_y),
        Align2::RIGHT_CENTER,
        frame.engine_meta,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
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
    // The header hairline + the column separators (trimmed 8px above the
    // footer hairline — the r2 separator defect).
    let hline_y = d.top() + HDR_HLINE_Y - 0.5;
    painter.hline(
        d.left()..=d.right(),
        hline_y,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    for x in layout.sep_x {
        painter.vline(
            x,
            d.top() + SEP_TOP..=layout.footer_hline_y - 8.0,
            Stroke::new(1.0, theme::GUIDE_SECONDARY),
        );
    }
    // The column headers (fixed chrome; the ring cap lives in the note).
    for (i, header) in ["ACTIVE", "RECENT HISTORY", "QUICK RULES"]
        .iter()
        .enumerate()
    {
        painter.text(
            Pos2::new(layout.col_x[i], d.top() + COL_HDR_BASELINE - 3.0),
            Align2::LEFT_CENTER,
            *header,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
}

/// The footer: the hairline, the editor link (the `OpenEditor` hit) and the
/// history readout.
fn paint_footer(painter: &egui::Painter, layout: &DrawerLayout, frame: &DrawerFrame<'_>) {
    let d = layout.drawer;
    painter.hline(
        d.left()..=d.right(),
        layout.footer_hline_y - 0.5,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    let y = layout.footer_text_y - 4.0;
    painter.text(
        Pos2::new(layout.col_x[0], y),
        Align2::LEFT_CENTER,
        EDITOR_LINK_TEXT,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
    painter.text(
        Pos2::new(d.right() - PAD, y),
        Align2::RIGHT_CENTER,
        format!(
            "HISTORY {} / {} EVENTS",
            frame.history_count, frame.history_cap
        ),
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}

/// The header's live count box (T9 opt1): the 1px-framed 22×18 box with the
/// centred visible-firing count.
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

/// A column note's vertical anchor (AD-2): [`NoteAnchor::Floor`] seats the
/// note block on the column floor (its last line ending 8px above the
/// footer hairline) so every column ends on the same baseline instead of
/// leaving a dead band under short columns; the seat never climbs above the
/// carried flow y, so it can never collide with the rows.
/// [`NoteAnchor::Flow`] (the column overflowed into `+N MORE`) keeps the
/// note under the rows and skips it entirely when the rows own the note's
/// slot.
pub(super) enum NoteAnchor {
    /// Flow just below the last row, at the carried y.
    Flow(f32),
    /// Seat on the column floor, clamped to never rise above the carried
    /// flow y.
    Floor(f32),
}

/// A column's bottom note (the app's `\n`-separated lines) at `x`, anchored
/// per [`NoteAnchor`].
pub(super) fn paint_note(
    painter: &egui::Painter,
    x: f32,
    note: &str,
    layout: &DrawerLayout,
    anchor: NoteAnchor,
) {
    if note.is_empty() {
        return;
    }
    let limit = layout.footer_hline_y - 8.0;
    let lines: Vec<&str> = note.split('\n').collect();
    let mut y = match anchor {
        NoteAnchor::Floor(flow) => flow.max(limit - lines.len() as f32 * NOTE_LINE_H),
        NoteAnchor::Flow(y) => y,
    };
    for line in lines {
        if y + NOTE_LINE_H > limit {
            return;
        }
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            line,
            theme::exo(theme::CAP_SIZE),
            // AD-1: the footnotes are trust-surface copy — one ink tier up
            // from the faintest chrome so the capped/in-memory and
            // merge-by-id stories stay legible.
            theme::INK_SUB,
        );
        y += NOTE_LINE_H;
    }
}
