//! AL5/T9 drawer tests: the layout flow (fit/overflow, hit rects inside the
//! clamped drawer) and the headless click dispatch for every interactive
//! target (the same two-pass pattern as [`crate::widgets::header`]).

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::{
    drawer_rect, layout_for, ActiveKind, ActiveRow, DrawerFrame, DrawerHit, HistoryGlyph,
    HistoryRow, RuleRow, MARGIN,
};
use crate::{layout, theme, widgets::testutil};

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
        status: "FIRING 04:12".to_owned(),
        status_meta: "· FOR 60S · CRIT".to_owned(),
    }
}

/// The E19 §12 seed story's drawer frame: one firing crit card, one
/// cooldown row, one dormant row, six history events, four rules.
fn sample_frame<'a>(
    active: &'a [ActiveRow],
    history: &'a [HistoryRow],
    rules: &'a [RuleRow],
) -> DrawerFrame<'a> {
    DrawerFrame {
        count: 1,
        engine_meta: "ENGINE OK · 4 RULES · SINK: NONE",
        active,
        active_note: "DESKTOP SINK: NONE — IN-APP ONLY\n1 NOTIFICATION PER FIRE · NO REPEATS",
        history,
        history_note: "NEWEST FIRST · CAPPED 200 · TIMES UTC\nIN-MEMORY — RESETS ON RESTART",
        rules,
        rules_note: "USER FILE MERGES BY ID ·\nTOGGLES SAVE INSTANTLY",
        history_count: 6,
        history_cap: 200,
    }
}

fn sample_active() -> Vec<ActiveRow> {
    vec![
        row(ActiveKind::FiringCrit, "DISK_USAGE_HIGH"),
        row(ActiveKind::Cooldown, "NETWORK_DOWN"),
        row(ActiveKind::Dormant, "CPU_TEMP_HIGH"),
    ]
}

fn sample_history() -> Vec<HistoryRow> {
    [
        (
            "12:41:07",
            HistoryGlyph::FiredCrit,
            "FIRED · DISK_USAGE_HIGH",
        ),
        (
            "12:39:52",
            HistoryGlyph::Resolved,
            "RESOLVED · NETWORK_DOWN",
        ),
        (
            "12:39:52",
            HistoryGlyph::FiredWarn,
            "FIRED · RAM_USAGE_HIGH",
        ),
        ("11:58:03", HistoryGlyph::FiredCrit, "FIRED · NETWORK_DOWN"),
        (
            "11:12:40",
            HistoryGlyph::Resolved,
            "RESOLVED · RAM_USAGE_HIGH",
        ),
        (
            "09:30:02",
            HistoryGlyph::FiredCrit,
            "FIRED · DISK_USAGE_HIGH",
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

fn sample_rules() -> Vec<RuleRow> {
    [
        ("CPU_TEMP_HIGH", "≥ 90°C · 10S · CRIT · GLOBAL", true),
        ("DISK_USAGE_HIGH", "≥ 90% · 60S · WARN · DISK", true),
        ("RAM_USAGE_HIGH", "≥ 90% · 30S · WARN · GLOBAL", true),
        ("NETWORK_DOWN", "== FALSE · 30S · CRIT · HOST", false),
    ]
    .iter()
    .map(|(id, condition, enabled)| RuleRow {
        id: (*id).to_owned(),
        condition: (*condition).to_owned(),
        enabled: *enabled,
    })
    .collect()
}

/// The drawer anchors under the bar band at the r2 504px height, right
/// margin at [`MARGIN`], and its left edge seats collinear with a boundary
/// of the live panel layout (AD-4: placed against the panel grid, not
/// parked mid-panel) — the width flexes to the anchor.
#[test]
fn drawer_left_edge_seats_on_a_panel_boundary() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let panels = layout::active_panels(
        screen.size(),
        layout::LayoutOptions {
            top_bar_enabled: true,
            ..Default::default()
        },
    );
    let drawer = drawer_rect(screen, &panels);
    assert_eq!(drawer.height(), super::DRAWER_H);
    assert_eq!(drawer.top(), layout::TOP_BAR_HEIGHT);
    assert_eq!(screen.max.x - drawer.max.x, MARGIN);
    let edges: Vec<f32> = panels
        .iter()
        .flat_map(|(_, r)| [r.left(), r.right()])
        .collect();
    assert!(
        edges.iter().any(|e| (e - drawer.left()).abs() < 1e-3),
        "the left edge lands on a panel boundary, got {} among {edges:?}",
        drawer.left()
    );
    assert!(
        drawer.width() >= layout::LATTICE,
        "no sliver drawers: the snap keeps a lattice cell of width"
    );
}

/// Without panels (the empty-layout fallback) the natural right-anchored
/// [`DRAWER_W`] inset stands — the snap never strands the drawer.
#[test]
fn drawer_falls_back_to_the_natural_inset_without_panels() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let drawer = drawer_rect(screen, &[]);
    assert_eq!(drawer.width(), super::DRAWER_W);
    assert_eq!(screen.max.x - drawer.max.x, MARGIN);
    assert_eq!(drawer.top(), layout::TOP_BAR_HEIGHT);
}

/// The layout fits the seed story's three ACTIVE rows, six history rows and
/// four rule rows on a full screen — row 0 (firing crit) carries the ACK
/// chip; the quiet rows don't.
#[test]
fn layout_fits_the_seed_story() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    assert_eq!(layout.active_ys.len(), 3, "all three ACTIVE rows fit");
    assert_eq!(layout.history_ys.len(), 6, "all six history rows fit");
    assert_eq!(layout.rule_ys.len(), 4, "all four rules fit");
    // Row 0 (firing crit) carries the ACK + SNOOZE chips; the quiet rows
    // don't.
    assert_eq!(layout.ack_rects.len(), 3);
    assert!(layout.ack_rects[0].is_some());
    assert!(layout.ack_rects[1].is_none());
    assert!(layout.ack_rects[2].is_none());
    assert_eq!(layout.snooze_rects.len(), 3);
    assert!(layout.snooze_rects[0].is_some());
    assert!(layout.snooze_rects[1].is_none());
    assert!(layout.snooze_rects[2].is_none());
    // T9: the SNOOZE chip seats right of the ACK chip inside the card.
    let ack = layout.ack_rects[0].unwrap();
    let snooze = layout.snooze_rects[0].unwrap();
    assert!((snooze.min.x - ack.max.x - 6.0).abs() < 0.01);
    assert!(snooze.max.x <= layout.col_right[0]);
}

/// The hit rects track their rows: the ACK chip sits inside the firing
/// card, the toggle inside the rules column, and the button band below the
/// last rule row, above the footer.
#[test]
fn hit_rects_track_their_rows() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    let ack = layout.ack_rects[0].unwrap();
    assert!(ack.min.x >= layout.col_x[0]);
    assert!(ack.max.x <= layout.col_right[0]);
    assert!(ack.min.y >= layout.active_ys[0]);
    assert!(ack.max.y <= layout.active_ys[0] + super::CARD_H);
    let toggle = layout.rule_toggles[3].unwrap();
    assert!(toggle.max.x <= layout.col_right[2]);
    assert!(toggle.min.y >= layout.rule_ys[3]);
    // The button band sits below the last rule row, above the footer.
    assert!(layout.test_rect.min.y >= layout.rule_ys[3] + 44.0);
    assert!(layout.reload_rect.max.y < layout.footer_hline_y);
}

/// Overflow is honest: a flooded ACTIVE column keeps fitting what it can
/// and reports the rest (the `+N MORE` contract — the layout simply stops
/// handing out hits past the fit).
#[test]
fn overflow_stops_at_the_fit_and_stays_honest() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active: Vec<ActiveRow> = (0..12)
        .map(|i| row(ActiveKind::FiringWarn, &format!("RULE_{i}")))
        .collect();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    assert!(
        layout.active_ys.len() < active.len(),
        "12 firing cards cannot fit: {}",
        layout.active_ys.len()
    );
    // Every fitted row's card stays above the note reserve.
    for &y in &layout.active_ys {
        assert!(y + super::CARD_H <= layout.footer_hline_y - 8.0 - 40.0 + 0.5);
    }
    // Fitted firing rows keep their ACK hits; the rest get none.
    assert_eq!(
        layout.ack_rects.iter().filter(|r| r.is_some()).count(),
        layout.active_ys.len()
    );
}

/// The full r2 frame paints the three column headers and the card
/// statuses; a click on the close chip dispatches [`DrawerHit::Close`].
#[test]
fn full_frame_paints_and_close_chip_dispatches() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    let mut hit = None;
    click_at(screen, layout.close.center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::Close));
    // A click on empty drawer body dispatches nothing.
    let mut hit = Some(DrawerHit::Close);
    click_at(screen, layout.drawer.center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, None);
}

/// AL5 hits: the row-0 ACK button, the rule-3 toggle (the disabled rule
/// still toggles), the test/reload buttons and the footer editor link all
/// dispatch — and every interactive target asks for the pointing hand.
#[test]
fn every_interactive_target_dispatches_its_hit() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    let mut hit = None;
    click_at(screen, layout.ack_rects[0].unwrap().center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::Ack(0)));
    let mut hit = None;
    click_at(screen, layout.snooze_rects[0].unwrap().center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::Snooze(0)));
    let mut hit = None;
    click_at(screen, layout.rule_toggles[3].unwrap().center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::RuleToggle(3)));
    let mut hit = None;
    click_at(screen, layout.test_rect.center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::TestAlert));
    let mut hit = None;
    click_at(screen, layout.reload_rect.center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::ReloadRules));
    let mut hit = None;
    click_at(screen, layout.editor_link.center(), |ui| {
        hit = super::paint_drawer(ui, &frame, &[]);
    });
    assert_eq!(hit, Some(DrawerHit::OpenEditor));
    // Every interactive target asks for the pointing hand.
    for pos in [
        layout.close.center(),
        layout.ack_rects[0].unwrap().center(),
        layout.snooze_rects[0].unwrap().center(),
        layout.rule_toggles[3].unwrap().center(),
        layout.test_rect.center(),
        layout.reload_rect.center(),
        layout.editor_link.center(),
    ] {
        let icon = cursor_icon_at(screen, pos, |ui| {
            super::paint_drawer(ui, &frame, &[]);
        });
        assert_eq!(icon, egui::CursorIcon::PointingHand);
    }
}

/// The drawer clamps onto small screens (margins respected) and every hit
/// rect stays inside the clamped drawer.
#[test]
fn drawer_clamps_to_small_screens_and_hits_stay_inside() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 420.0));
    let ctx = ctx();
    let active = sample_active();
    let history = sample_history();
    let rules = sample_rules();
    let frame = sample_frame(&active, &history, &rules);
    let drawer = drawer_rect(screen, &[]);
    assert!(drawer.min.y >= layout::TOP_BAR_HEIGHT - 0.5);
    assert!(drawer.max.y <= screen.max.y - MARGIN + 0.5);
    assert!(drawer.max.x <= screen.max.x - MARGIN + 0.5);
    assert!(drawer.min.x >= screen.min.x + MARGIN - 0.5);
    let layout = layout_for(&ctx, screen, &frame, &[]);
    let mut rects: Vec<Rect> = vec![layout.close, layout.test_rect, layout.reload_rect];
    rects.extend(layout.ack_rects.iter().flatten());
    rects.extend(layout.snooze_rects.iter().flatten());
    rects.extend(layout.rule_toggles.iter().flatten());
    for rect in rects {
        assert!(
            drawer.contains_rect(rect),
            "hit rect {rect:?} escapes the clamped drawer {drawer:?}"
        );
    }
}
