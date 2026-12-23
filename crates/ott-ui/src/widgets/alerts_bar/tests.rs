//! AL4 widget tests: the refined bar-grammar pinning (tones, geometry,
//! overflow), the chip hit dispatch, and the pointing-hand cursor — the
//! headless two-pass helpers from [`crate::widgets::testutil`] stand in
//! for the wgpu snapshot suite.

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::*;
use crate::widgets::testutil::{click_at, cursor_icon_at};

/// A fonts-installed context for the pure measure/layout helpers.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

fn pill(kind: PillKind, label: &str) -> BarPill {
    BarPill {
        kind,
        label: label.to_owned(),
    }
}

/// A sample frame exercising every pill tone (the E19 §12 mock story).
fn sample_frame() -> Vec<BarPill> {
    vec![
        pill(PillKind::FiringCrit, "CRIT SDB2 94% · 04:12"),
        pill(PillKind::FiringWarn, "WARN RAM_USED 92% · 00:41"),
        pill(PillKind::Cooldown, "COOLDOWN PING · 4:59"),
        pill(PillKind::Dormant, "DORMANT CPU_TEMP"),
    ]
}

/// The refined grammar's firing tones, pinned: `#c40606` fires only on the
/// firing-crit frame + LED (the bar's only red); warn is never red; both
/// firing states carry a filled LED (the AD-3 firing glyph).
#[test]
fn firing_pill_tones_match_the_refined_grammar() {
    let crit = PillKind::FiringCrit;
    assert_eq!(crit.frame(), theme::ERROR);
    assert_eq!(crit.led(), theme::ERROR);
    assert_eq!(crit.ink(), theme::INK_PRIMARY);
    assert!(crit.led_filled());

    let warn = PillKind::FiringWarn;
    assert_eq!(warn.frame(), theme::GUIDE_PRIMARY);
    assert_eq!(warn.led(), theme::INK_SUB);
    assert_eq!(warn.ink(), theme::INK_PRIMARY);
    assert!(warn.led_filled());
}

/// The quiet tones, pinned: cooldown and dormant share the `#4D4D4D`
/// container (AB-2 — the quietest state keeps the pill grammar) and step
/// the LED + ink down, with a hollow LED (AD-3 — suppressed/idle).
#[test]
fn quiet_pill_tones_keep_the_container_and_hollow_led() {
    let cooldown = PillKind::Cooldown;
    assert_eq!(cooldown.frame(), theme::GUIDE_PRIMARY);
    assert_eq!(cooldown.led(), theme::INK_SUB);
    assert_eq!(cooldown.ink(), theme::INK_SUB);
    assert!(!cooldown.led_filled());

    let dormant = PillKind::Dormant;
    assert_eq!(
        dormant.frame(),
        theme::GUIDE_PRIMARY,
        "the dormant pill keeps its container at the same dim guide tone"
    );
    assert_eq!(dormant.led(), theme::INK_DIM);
    assert_eq!(dormant.ink(), theme::INK_DIM);
    assert!(!dormant.led_filled());
}

/// The pill rect: 18px tall, 8px side padding + the 4px LED + 6px LED gap
/// + the 12px label width (the P0.1 grammar at the bar-local size).
#[test]
fn pill_rect_adds_padding_led_and_label() {
    let ctx = ctx();
    let p = pill(PillKind::FiringCrit, "CRIT SDB2 94% · 04:12");
    let text_w = processes::measure(&ctx, theme::exo(theme::LABEL_SIZE), &p.label);
    let rect = pill_rect(&ctx, Pos2::new(104.0, 6.0), &p);
    assert_eq!(rect.min, Pos2::new(104.0, 6.0));
    assert_eq!(rect.height(), CHIP_H);
    assert!((rect.width() - (PAD_X * 2.0 + LED + LED_GAP + text_w)).abs() < 0.5);
}

/// The overflow contract: pills that would overrun `right_limit` are
/// skipped (the next, shorter pill still lays out from the same cursor);
/// the laid pills keep the uniform 8px gap rhythm.
#[test]
fn pill_row_layout_skips_overflow_before_the_cluster() {
    let ctx = ctx();
    let pills = sample_frame();
    // A generous limit lays every pill out with 8px gaps.
    let wide = pill_row_layout(&ctx, 100.0, 6.0, &pills, 1400.0);
    assert_eq!(wide.len(), pills.len());
    for pair in wide.windows(2) {
        let gap = pair[1].0.min.x - pair[0].0.max.x;
        assert!(
            (gap - CHIP_GAP).abs() < 0.5,
            "pill gaps must be {CHIP_GAP}px"
        );
    }
    // A limit right after the first pill skips the rest — and a shorter
    // pill after the skipped one still fits from the same cursor.
    let first_w = wide[0].0.width();
    let narrow = pill_row_layout(&ctx, 100.0, 6.0, &pills, 100.0 + first_w + 1.0);
    assert_eq!(narrow.len(), 1);
    // An empty limit lays nothing out (never panics, never inverts).
    assert!(pill_row_layout(&ctx, 100.0, 6.0, &pills, 100.0).is_empty());
}

/// The right cluster: three 18×18 chips with 8px gaps, right-anchored at
/// the 14px margin, centred in the 30px band.
#[test]
fn cluster_rects_are_right_anchored() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let [info, gear, close] = cluster_rects(screen);
    for rect in [info, gear, close] {
        assert_eq!(rect.width(), CLUSTER_CHIP);
        assert_eq!(rect.height(), CLUSTER_CHIP);
        assert_eq!(rect.min.y, CHIP_Y);
    }
    assert!((close.max.x - (1440.0 - RIGHT_MARGIN)).abs() < 0.01);
    assert!((gear.min.x - (close.min.x - CHIP_GAP - CLUSTER_CHIP)).abs() < 0.01);
    assert!((info.min.x - (gear.min.x - CHIP_GAP - CLUSTER_CHIP)).abs() < 0.01);
}

/// The reopen chip: right-anchored in the lattice margin at the ON-state
/// chip column's inset (AB-3), 18px tall, carrying the count + hint.
#[test]
fn reopen_chip_lives_in_the_lattice_margin() {
    let ctx = ctx();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0));
    let rect = reopen_chip_rect(&ctx, screen, 2);
    assert_eq!(rect.min.y, CHIP_Y, "same inset as the ON-state chip column");
    assert!(
        rect.max.y < layout::LATTICE_PADDING,
        "must clear the panels"
    );
    assert!((rect.max.x - (1440.0 - RIGHT_MARGIN)).abs() < 0.01);
    assert_eq!(rect.height(), CHIP_H);
    assert_eq!(reopen_label(2), "ALERTS 2 · ALT+A");
}

/// The bar's click contract: the `i` / gear / `×` chips dispatch their
/// hits; an off-chip click dispatches nothing.
#[test]
fn bar_chips_dispatch_their_hits() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = BarFrame {
        count: 1,
        pills: &sample_frame(),
    };
    let [info, gear, close] = cluster_rects(screen);
    for (rect, want) in [
        (info, BarHit::Info),
        (gear, BarHit::Gear),
        (close, BarHit::Close),
    ] {
        let mut hit = None;
        click_at(screen, rect.center(), |ui| {
            hit = paint_bar(ui, &frame);
        });
        assert_eq!(hit, Some(want));
    }
    // A click in the pill band (no chip there) dispatches nothing.
    let mut hit = Some(BarHit::Close);
    click_at(screen, Pos2::new(400.0, screen.center().y), |ui| {
        hit = paint_bar(ui, &frame);
    });
    assert_eq!(hit, None);
}

/// The OFF-state chip dispatches [`BarHit::Reopen`] on click.
#[test]
fn reopen_chip_dispatches_reopen() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 60.0));
    let ctx = ctx();
    let rect = reopen_chip_rect(&ctx, screen, 0);
    let mut hit = None;
    click_at(screen, rect.center(), |ui| {
        hit = paint_reopen_chip(ui, 0);
    });
    assert_eq!(hit, Some(BarHit::Reopen));
}

/// Every bar chip asks for the pointing-hand cursor on hover.
#[test]
fn bar_chips_show_the_pointing_hand() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = BarFrame {
        count: 0,
        pills: &[],
    };
    let [info, gear, close] = cluster_rects(screen);
    for rect in [info, gear, close] {
        let icon = cursor_icon_at(screen, rect.center(), |ui| {
            paint_bar(ui, &frame);
        });
        assert_eq!(icon, egui::CursorIcon::PointingHand);
    }
    let ctx = ctx();
    let reopen = reopen_chip_rect(&ctx, screen, 1);
    let icon = cursor_icon_at(screen, reopen.center(), |ui| {
        paint_reopen_chip(ui, 1);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}

/// AL5: the count chip is the drawer trigger — its click dispatches
/// [`BarHit::Drawer`] (and it asks for the pointing-hand cursor like the
/// rest of the bar chrome).
#[test]
fn count_chip_dispatches_the_drawer_hit() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = BarFrame {
        count: 3,
        pills: &sample_frame(),
    };
    let ctx = ctx();
    let count = count_chip_rect(&ctx, screen);
    // The chip sits right of the `ALERTS` tag, clear of the pill band.
    assert!(count.min.x > TAG_X && count.max.x < 200.0);
    let mut hit = None;
    click_at(screen, count.center(), |ui| {
        hit = paint_bar(ui, &frame);
    });
    assert_eq!(hit, Some(BarHit::Drawer));
    let icon = cursor_icon_at(screen, count.center(), |ui| {
        paint_bar(ui, &frame);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}
