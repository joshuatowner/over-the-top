//! P3 drawer tests: the Var 4B floating-card geometry (8px gap under the
//! bar, right edge under the alert icon), the feed flow (fit/overflow, hit
//! rects inside the clamped card) and the headless click dispatch for every
//! interactive target (the same two-pass pattern as
//! [`crate::widgets::header`]).

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::{
    layout_for, ActiveKind, ActiveRow, DrawerFrame, DrawerHit, HistoryGlyph, HistoryRow, BAR_GAP,
    FEED_W, MARGIN,
};
use crate::{layout, theme, widgets::header, widgets::testutil};

use testutil::{click_at, cursor_icon_at};

fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

fn row(kind: ActiveKind, title: &str) -> ActiveRow {
    ActiveRow {
        kind,
        title: title.to_owned(),
        detail: "SDB2 · 93.9% ≥ 90%".to_owned(),
        duration: "04:12".to_owned(),
    }
}

/// The Var 4B seed story's frame: one firing crit + one firing warn over
/// three cleared events.
fn sample_frame<'a>(active: &'a [ActiveRow], history: &'a [HistoryRow]) -> DrawerFrame<'a> {
    DrawerFrame {
        count: active.len(),
        active,
        history,
    }
}

fn sample_active() -> Vec<ActiveRow> {
    vec![
        row(ActiveKind::FiringCrit, "DISK_USAGE_CRITICAL"),
        row(ActiveKind::FiringWarn, "RAM_USAGE_HIGH"),
    ]
}

fn sample_history() -> Vec<HistoryRow> {
    [
        (
            "14:02:11",
            HistoryGlyph::Resolved,
            "RESOLVED · NETWORK_DOWN",
        ),
        (
            "13:58:40",
            HistoryGlyph::FiredCrit,
            "FIRED · DISK_USAGE_CRITICAL",
        ),
        (
            "13:12:07",
            HistoryGlyph::FiredWarn,
            "RESOLVED · CPU_TEMP_HIGH",
        ),
    ]
    .iter()
    .map(|(time, glyph, text)| HistoryRow {
        time: (*time).to_owned(),
        glyph: *glyph,
        text: (*text).to_owned(),
    })
    .collect()
}

/// Var 4B: the card floats 8px below the 44px bar band with its right edge
/// under the alert group (the mock's `alerts_x1` anchor) at the 400px feed
/// width.
#[test]
fn feed_floats_8px_below_the_bar_under_the_alert_icon() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    assert_eq!(layout.drawer.top(), layout::TOP_BAR_HEIGHT + BAR_GAP);
    assert_eq!(layout.drawer.width(), FEED_W);
    let anchor = header::alerts_rect(&ctx, screen, frame.count);
    assert!(
        (layout.drawer.max.x - anchor.max.x).abs() < 0.5,
        "the right edge seats under the alert group: {:?} vs {:?}",
        layout.drawer.max.x,
        anchor.max.x
    );
}

/// The layout fits the seed story's two firing rows and three cleared rows
/// — the firing rows carry their ACK chips (unacked), the divider and the
/// label ride between the blocks.
#[test]
fn layout_fits_the_seed_story() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    assert_eq!(layout.active_ys.len(), 2, "both firing rows fit");
    assert_eq!(layout.history_ys.len(), 3, "all three cleared rows fit");
    assert!(layout.ack_rects[0].is_some(), "the crit row carries ACK");
    assert!(layout.ack_rects[1].is_some(), "the warn row carries ACK");
    assert!(
        layout.divider_y.is_some(),
        "the cleared divider rides below"
    );
    assert!(layout.label_y.is_some(), "the label rides above the rows");
    assert!(
        layout.empty_y.is_none(),
        "firing rows stand in for the quiet row"
    );
}

/// The acknowledged row's badge speaks for it — the inline ACK chip drops
/// away (no hit, nothing left to acknowledge).
#[test]
fn acked_rows_drop_the_ack_chip() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = vec![
        row(ActiveKind::FiringAcked, "DISK_USAGE_CRITICAL"),
        row(ActiveKind::FiringWarn, "RAM_USAGE_HIGH"),
    ];
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    assert!(
        layout.ack_rects[0].is_none(),
        "acked rows carry no ACK chip"
    );
    assert!(layout.ack_rects[1].is_some());
}

/// Overflow is honest: a flooded firing block on a short screen keeps
/// fitting what it can, reports `+N MORE` and never escapes the card.
#[test]
fn overflow_stops_at_the_fit_and_stays_honest() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 500.0));
    let ctx = ctx();
    let active: Vec<ActiveRow> = (0..12)
        .map(|i| row(ActiveKind::FiringWarn, &format!("RULE_{i}")))
        .collect();
    let frame = sample_frame(&active, &[]);
    let layout = layout_for(&ctx, screen, &frame);
    assert!(
        layout.active_ys.len() < active.len(),
        "12 firing rows cannot fit a 500px screen: {}",
        layout.active_ys.len()
    );
    assert!(layout.more_note_y.is_some(), "the +N MORE note rides below");
    assert_eq!(
        layout.ack_rects.iter().filter(|r| r.is_some()).count(),
        layout.active_ys.len(),
        "fitted firing rows keep their ACK hits"
    );
    for &y in &layout.active_ys {
        assert!(y + super::ROW_H <= layout.footer_hline_y + 0.5);
    }
}

/// The full frame paints and the close cross dispatches
/// [`DrawerHit::Close`]; a click on the empty card body dispatches nothing.
#[test]
fn full_frame_paints_and_close_chip_dispatches() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    let mut hit = None;
    click_at(screen, layout.close.center(), |ui| {
        hit = super::paint_drawer(ui, &frame);
    });
    assert_eq!(hit, Some(DrawerHit::Close));
    let mut hit = Some(DrawerHit::Close);
    click_at(screen, layout.drawer.center(), |ui| {
        hit = super::paint_drawer(ui, &frame);
    });
    assert_eq!(hit, None);
}

/// P3 hits: the row-0 ACK chip and the `CONFIGURE RULES →` link dispatch —
/// and every interactive target asks for the pointing hand.
#[test]
fn every_interactive_target_dispatches_its_hit() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    let mut hit = None;
    click_at(screen, layout.ack_rects[0].unwrap().center(), |ui| {
        hit = super::paint_drawer(ui, &frame);
    });
    assert_eq!(hit, Some(DrawerHit::Ack(0)));
    let mut hit = None;
    click_at(screen, layout.link_rect.center(), |ui| {
        hit = super::paint_drawer(ui, &frame);
    });
    assert_eq!(hit, Some(DrawerHit::OpenEditor));
    for pos in [
        layout.close.center(),
        layout.ack_rects[0].unwrap().center(),
        layout.link_rect.center(),
    ] {
        let icon = cursor_icon_at(screen, pos, |ui| {
            super::paint_drawer(ui, &frame);
        });
        assert_eq!(icon, egui::CursorIcon::PointingHand);
    }
}

/// The quiet feed: no firing rows → the clean `ALL QUIET — NOTHING FIRING`
/// row stands in under the header hairline, the cleared log follows.
#[test]
fn empty_feed_shows_the_all_quiet_row() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let history = sample_history();
    let frame = sample_frame(&[], &history);
    let layout = layout_for(&ctx, screen, &frame);
    assert!(layout.active_ys.is_empty());
    assert!(layout.empty_y.is_some(), "the quiet row stands in");
    assert!(layout.divider_y.is_none(), "the header hairline carries it");
    assert!(layout.label_y.is_some(), "the cleared label still rides");
    assert_eq!(layout.history_ys.len(), 3);
    assert!(layout.ack_rects.is_empty());
}

/// The drawer clamps onto small screens (margins respected) and every hit
/// rect stays inside the clamped card.
#[test]
fn drawer_clamps_to_small_screens_and_hits_stay_inside() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 420.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let frame = sample_frame(&active, &history);
    let layout = layout_for(&ctx, screen, &frame);
    let d = layout.drawer;
    assert!(d.min.y >= layout::TOP_BAR_HEIGHT - 0.5);
    assert!(d.max.y <= screen.max.y - MARGIN + 0.5);
    assert!(d.max.x <= screen.max.x - MARGIN + 0.5);
    assert!(d.min.x >= screen.min.x + MARGIN - 0.5);
    let mut rects: Vec<Rect> = vec![layout.close, layout.link_rect];
    rects.extend(layout.ack_rects.iter().flatten());
    for rect in rects {
        assert!(
            d.contains_rect(rect),
            "hit rect {rect:?} escapes the clamped card {d:?}"
        );
    }
}
