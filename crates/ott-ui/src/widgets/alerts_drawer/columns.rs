//! AL5: the drawer's three column painters — ACTIVE (firing cards with the
//! crit red treatment + ACK chips, cooldown/dormant rows), RECENT HISTORY
//! (UTC stamps + sharp glyph squares, newest first) and QUICK RULES (the
//! ledger + sharp toggles + the action band). [`super::paint`] owns the
//! chrome/footer + the hit dispatch.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use super::paint::{paint_note, NoteAnchor};
use super::{ActiveKind, ActiveRow, DrawerFrame, DrawerLayout, HistoryGlyph, CARD_H, ROW_H};
use crate::{theme, widgets::processes};

/// The ACKD chip's text (the acknowledged de-escalation marker).
const ACKD_TEXT: &str = "ACKD";

/// The crit card's red treatments — the r2 8% fill / 90% frame opacities
/// over `#c40606`, pre-multiplied for egui 0.38's `Color32`.
const CRIT_WASH: Color32 = Color32::from_rgba_premultiplied(15, 0, 0, 20);
const CRIT_FRAME: Color32 = Color32::from_rgba_premultiplied(177, 5, 5, 230);

/// The two type tiers a row paints with (the medium title + the body).
struct RowFonts {
    title: egui::FontId,
    body: egui::FontId,
}

/// The ACTIVE column: firing cards (crit = the only red), cooldown rows and
/// dormant rows + the sink note; honest `+N MORE` on overflow.
pub(super) fn paint_active_column(
    painter: &egui::Painter,
    layout: &DrawerLayout,
    frame: &DrawerFrame<'_>,
) {
    let fonts = RowFonts {
        title: theme::exo_medium(theme::MICRO_SIZE),
        body: theme::exo(theme::MICRO_SIZE),
    };
    let mut last_bottom = layout.body_top;
    for (row, &y) in frame.active.iter().zip(layout.active_ys.iter()) {
        match row.kind {
            ActiveKind::FiringCrit | ActiveKind::FiringWarn | ActiveKind::FiringAcked => {
                paint_firing_card(painter, layout, row, y, &fonts);
                last_bottom = y + CARD_H;
            }
            ActiveKind::Snoozed | ActiveKind::Cooldown | ActiveKind::Dormant => {
                paint_quiet_row(painter, layout, row, y, &fonts);
                last_bottom = y + ROW_H;
            }
        }
    }
    if frame.active.len() > layout.active_ys.len() {
        painter.text(
            Pos2::new(layout.col_x[0], last_bottom + 12.0),
            Align2::LEFT_CENTER,
            format!("+{} MORE", frame.active.len() - layout.active_ys.len()),
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
        last_bottom += 20.0;
        paint_note(
            painter,
            layout.col_x[0],
            frame.active_note,
            layout,
            NoteAnchor::Flow(last_bottom + 16.0),
        );
        return;
    }
    paint_note(
        painter,
        layout.col_x[0],
        frame.active_note,
        layout,
        NoteAnchor::Floor(last_bottom + 16.0),
    );
}

/// One firing card: the crit red treatment (frame + LED + left bar), the
/// quiet warn/acked treatments and the ACK chip (or the dim ACKD chip).
fn paint_firing_card(
    painter: &egui::Painter,
    layout: &DrawerLayout,
    row: &ActiveRow,
    y: f32,
    fonts: &RowFonts,
) {
    let crit = row.kind == ActiveKind::FiringCrit;
    let acked = row.kind == ActiveKind::FiringAcked;
    let col_w = layout.col_right[0] - layout.col_x[0];
    let card = Rect::from_min_size(Pos2::new(layout.col_x[0], y), Vec2::new(col_w, CARD_H));
    if crit {
        // The only red in the drawer: 8% red wash, 90% red frame, red bar.
        painter.rect_filled(card, theme::RADIUS_SHARP, CRIT_WASH);
        painter.rect_stroke(
            card,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, CRIT_FRAME),
            StrokeKind::Middle,
        );
        painter.rect_filled(
            Rect::from_min_size(card.min, Vec2::new(3.0, CARD_H)),
            theme::RADIUS_SHARP,
            theme::ERROR,
        );
    } else {
        // Quiet: the warn/acked frame (never red — E19 §12).
        painter.rect_stroke(
            card,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
            StrokeKind::Middle,
        );
    }
    // LED: the sharp 4px square (the P0.1 vector grammar).
    let led = if crit { theme::ERROR } else { theme::INK_SUB };
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(card.left() + 12.0, card.top() + 14.0),
            Vec2::splat(4.0),
        ),
        theme::RADIUS_SHARP,
        led,
    );
    let ctx = painter.ctx();
    let title_ink = if acked {
        theme::INK_SUB
    } else {
        theme::INK_PRIMARY
    };
    painter.text(
        Pos2::new(card.left() + 23.0, card.top() + 16.0),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &fonts.title, &row.title, col_w - 35.0),
        fonts.title.clone(),
        title_ink,
    );
    painter.text(
        Pos2::new(card.left() + 12.0, card.top() + 36.0),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &fonts.body, &row.detail, col_w - 24.0),
        fonts.body.clone(),
        title_ink,
    );
    // The status line + its dim meta (`· FOR 60S · CRIT`).
    let status_ink = if crit { theme::ERROR } else { title_ink };
    painter.text(
        Pos2::new(card.left() + 12.0, card.top() + 54.0),
        Align2::LEFT_CENTER,
        &row.status,
        fonts.body.clone(),
        status_ink,
    );
    if !row.status_meta.is_empty() {
        let status_w = processes::measure(ctx, fonts.body.clone(), &row.status);
        painter.text(
            Pos2::new(card.left() + 20.0 + status_w, card.top() + 54.0),
            Align2::LEFT_CENTER,
            processes::truncate(ctx, &fonts.body, &row.status_meta, col_w - 32.0 - status_w),
            fonts.body.clone(),
            theme::INK_SUB,
        );
    }
    paint_chip_pair(painter, card, acked, &fonts.body);
}

/// T9: the ACK (or dim ACKD) + SNOOZE chip pair, seated at the layout's
/// chip rects (same width formula — paint and click never diverge).
fn paint_chip_pair(painter: &egui::Painter, card: Rect, acked: bool, body_font: &egui::FontId) {
    let ack_label = if acked { ACKD_TEXT } else { "ACK" };
    let ack_ink = if acked {
        theme::INK_DIM
    } else {
        theme::INK_PRIMARY
    };
    let ack_w = paint_action_chip(
        painter,
        card.min + Vec2::new(12.0, 68.0),
        ack_label,
        ack_ink,
        body_font,
    );
    paint_action_chip(
        painter,
        card.min + Vec2::new(18.0 + ack_w, 68.0),
        "SNOOZE",
        theme::INK_PRIMARY,
        body_font,
    );
}

/// One sharp action chip (ACK / ACKD / SNOOZE); returns its painted width.
fn paint_action_chip(
    painter: &egui::Painter,
    min: Pos2,
    label: &str,
    ink: Color32,
    body_font: &egui::FontId,
) -> f32 {
    let w = processes::measure(painter.ctx(), body_font.clone(), label) + 24.0;
    let chip = Rect::from_min_size(min, Vec2::new(w, 18.0));
    painter.rect_stroke(
        chip,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        label,
        body_font.clone(),
        ink,
    );
    w
}

/// One cooldown/dormant row: the hollow LED + the dim row story.
fn paint_quiet_row(
    painter: &egui::Painter,
    layout: &DrawerLayout,
    row: &ActiveRow,
    y: f32,
    fonts: &RowFonts,
) {
    let dormant = row.kind == ActiveKind::Dormant;
    let snoozed = row.kind == ActiveKind::Snoozed;
    let ink = if dormant {
        theme::INK_DIM
    } else if snoozed {
        theme::INK_SUB
    } else {
        theme::INK_PRIMARY
    };
    let sub_ink = if dormant {
        theme::INK_DIM
    } else {
        theme::INK_SUB
    };
    // The hollow 4px LED (white = cooldown, sub = snoozed, dim = dormant).
    let led_ink = if dormant {
        theme::INK_DIM
    } else if snoozed {
        theme::INK_SUB
    } else {
        theme::INK_PRIMARY
    };
    painter.rect_stroke(
        Rect::from_min_size(Pos2::new(layout.col_x[0] + 12.0, y + 8.0), Vec2::splat(4.0)),
        theme::RADIUS_SHARP,
        Stroke::new(1.0, led_ink),
        StrokeKind::Middle,
    );
    let ctx = painter.ctx();
    let col_w = layout.col_right[0] - layout.col_x[0];
    painter.text(
        Pos2::new(layout.col_x[0] + 24.0, y + 8.0),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &fonts.title, &row.title, col_w - 36.0),
        fonts.title.clone(),
        ink,
    );
    painter.text(
        Pos2::new(layout.col_x[0] + 12.0, y + 26.0),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &fonts.body, &row.detail, col_w - 24.0),
        fonts.body.clone(),
        sub_ink,
    );
    // The status line rides the CAP tier: the cooldown's `RE-FIRE SUPPRESSED`
    // story is the longest quiet string — never ellipsized at the ref width.
    let status_font = theme::exo(theme::CAP_SIZE);
    painter.text(
        Pos2::new(layout.col_x[0] + 12.0, y + 42.0),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &status_font, &row.status, col_w - 20.0),
        status_font,
        theme::INK_DIM,
    );
}

/// The RECENT HISTORY column: the UTC stamp + the sharp 4px glyph square +
/// the event text (newest first — the app reverses the ring).
pub(super) fn paint_history_column(
    painter: &egui::Painter,
    ctx: &egui::Context,
    layout: &DrawerLayout,
    frame: &DrawerFrame<'_>,
) {
    let stamp_font = theme::exo(theme::CAP_SIZE);
    let body_font = theme::exo(theme::MICRO_SIZE);
    let col_w = layout.col_right[1] - layout.col_x[1];
    let mut last_bottom = layout.body_top;
    for (row, &y) in frame.history.iter().zip(layout.history_ys.iter()) {
        painter.text(
            Pos2::new(layout.col_x[1], y + 8.0),
            Align2::LEFT_CENTER,
            &row.time,
            stamp_font.clone(),
            theme::INK_DIM,
        );
        // The glyph: sharp 4px square (red = fired crit, sub = warn, hollow = resolved).
        let glyph =
            Rect::from_min_size(Pos2::new(layout.col_x[1] + 46.0, y + 7.0), Vec2::splat(4.0));
        match row.glyph {
            HistoryGlyph::FiredCrit => {
                painter.rect_filled(glyph, theme::RADIUS_SHARP, theme::ERROR);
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
        let ink = if row.glyph == HistoryGlyph::FiredCrit {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        };
        painter.text(
            Pos2::new(layout.col_x[1] + 58.0, y + 8.0),
            Align2::LEFT_CENTER,
            processes::truncate(ctx, &body_font, &row.text, col_w - 58.0),
            body_font.clone(),
            ink,
        );
        last_bottom = y + 20.0;
    }
    if frame.history.len() > layout.history_ys.len() {
        painter.text(
            Pos2::new(layout.col_x[1], last_bottom + 12.0),
            Align2::LEFT_CENTER,
            format!("+{} MORE", frame.history.len() - layout.history_ys.len()),
            stamp_font.clone(),
            theme::INK_DIM,
        );
        last_bottom += 20.0;
        paint_note(
            painter,
            layout.col_x[1],
            frame.history_note,
            layout,
            NoteAnchor::Flow(last_bottom + 12.0),
        );
        return;
    }
    paint_note(
        painter,
        layout.col_x[1],
        frame.history_note,
        layout,
        NoteAnchor::Floor(last_bottom + 12.0),
    );
}

/// The QUICK RULES column: the rule ledger rows + the sharp on/off toggles
/// + the action button band + the note.
pub(super) fn paint_rules_column(
    painter: &egui::Painter,
    ctx: &egui::Context,
    layout: &DrawerLayout,
    frame: &DrawerFrame<'_>,
) {
    let id_font = theme::exo_medium(theme::MICRO_SIZE);
    let body_font = theme::exo(theme::MICRO_SIZE);
    let col_w = layout.col_right[2] - layout.col_x[2];
    let mut last_bottom = layout.body_top;
    for (row, &y) in frame.rules.iter().zip(layout.rule_ys.iter()) {
        let ink = if row.enabled {
            theme::INK_PRIMARY
        } else {
            theme::INK_DIM
        };
        painter.text(
            Pos2::new(layout.col_x[2], y + 10.0),
            Align2::LEFT_CENTER,
            processes::truncate(ctx, &id_font, &row.id, col_w - 36.0),
            id_font.clone(),
            ink,
        );
        painter.text(
            Pos2::new(layout.col_x[2], y + 26.0),
            Align2::LEFT_CENTER,
            processes::truncate(ctx, &body_font, &row.condition, col_w - 36.0),
            body_font.clone(),
            if row.enabled {
                theme::INK_SUB
            } else {
                theme::INK_DIM
            },
        );
        last_bottom = y + 44.0;
    }
    if frame.rules.len() > layout.rule_ys.len() {
        painter.text(
            Pos2::new(layout.col_x[2], last_bottom + 12.0),
            Align2::LEFT_CENTER,
            format!("+{} MORE", frame.rules.len() - layout.rule_ys.len()),
            body_font.clone(),
            theme::INK_DIM,
        );
    }
    // The sharp on/off toggles (painted from the layout's hit rects — the
    // app dispatches `RuleToggle` instantly to `set_enabled`).
    for (row, rect) in frame
        .rules
        .iter()
        .zip(layout.rule_toggles.iter())
        .filter_map(|(row, rect)| rect.as_ref().map(|rect| (row, rect)))
    {
        paint_toggle(painter, *rect, row.enabled);
    }
    // The action band: SEND TEST ALERT / RELOAD RULES (sharp 132×22).
    paint_action_band(painter, layout, &body_font);
    let overflow = frame.rules.len() > layout.rule_ys.len();
    let flow_y = layout.reload_rect.bottom() + 12.0;
    if overflow {
        paint_note(
            painter,
            layout.col_x[2],
            frame.rules_note,
            layout,
            NoteAnchor::Flow(flow_y),
        );
        return;
    }
    paint_note(
        painter,
        layout.col_x[2],
        frame.rules_note,
        layout,
        NoteAnchor::Floor(flow_y),
    );
}

/// The rules column's action band: the two sharp 22px buttons.
fn paint_action_band(painter: &egui::Painter, layout: &DrawerLayout, body_font: &egui::FontId) {
    for (rect, label) in [
        (layout.test_rect, "SEND TEST ALERT"),
        (layout.reload_rect, "RELOAD RULES"),
    ] {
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
            body_font.clone(),
            theme::INK_PRIMARY,
        );
    }
}

/// The sharp 24×12 on/off toggle: `#333333` track + 8px knob square
/// (right + white = on, left + dim = off — the r2 pill, squared per P0.1).
fn paint_toggle(painter: &egui::Painter, rect: Rect, enabled: bool) {
    painter.rect_filled(rect, theme::RADIUS_SHARP, theme::FEATURE_BG);
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(
            1.0,
            if enabled {
                theme::INK_SUB
            } else {
                theme::GUIDE_PRIMARY
            },
        ),
        StrokeKind::Middle,
    );
    let knob = if enabled {
        Rect::from_min_size(
            Pos2::new(rect.right() - 10.0, rect.top() + 2.0),
            Vec2::splat(8.0),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
            Vec2::splat(8.0),
        )
    };
    painter.rect_filled(
        knob,
        theme::RADIUS_SHARP,
        if enabled {
            theme::INK_PRIMARY
        } else {
            theme::INK_DIM
        },
    );
}
