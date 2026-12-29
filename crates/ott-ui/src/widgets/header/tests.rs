//! T9 widget tests: the right chip rail grammar pinning (chip state tones,
//! right-anchored flow, zero-overlap at both anchors + a cramped canvas, the
//! session-strip degradation), the chip + hostname-title hit dispatch and the
//! pointing-hand cursor — the headless two-pass helpers from
//! [`crate::widgets::testutil`] stand in for the wgpu snapshot suite.

use eframe::egui::{self, Pos2, Rect, Vec2};

use super::*;
use crate::widgets::testutil::{click_at, cursor_icon_at};

/// A fonts-installed context for the pure measure/layout helpers.
fn ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

fn screen(width: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 900.0))
}

/// The standard test frame: the mock machine's hostname title over the
/// given rail state (the hostname is the app-side identity; the widget
/// only lays out + paints what it is handed).
fn frame<'a>(count: usize, crit: bool, session: &'a str) -> HeaderFrame<'a> {
    HeaderFrame {
        count,
        crit,
        session,
        hostname: "ott-demo",
    }
}

/// The chip state ladder, pinned: calm dims, warn stays white/grey (never
/// red), critical owns the only red on the bar (E19 §12).
#[test]
fn chip_state_ladder_steps_calm_warn_critical() {
    assert_eq!(ChipState::of(0, false), ChipState::Calm);
    assert_eq!(ChipState::of(2, false), ChipState::Warn);
    assert_eq!(ChipState::of(1, true), ChipState::Critical);
    assert_eq!(ChipState::of(0, true), ChipState::Critical);

    assert_eq!(ChipState::Calm.frame(), theme::GUIDE_PRIMARY);
    assert_eq!(ChipState::Calm.digit(), theme::INK_DIM);
    assert_eq!(ChipState::Warn.frame(), theme::INK_SUB);
    assert_eq!(ChipState::Warn.digit(), theme::INK_PRIMARY);
    assert_eq!(ChipState::Critical.frame(), theme::ERROR);
    assert_eq!(ChipState::Critical.digit(), theme::INK_PRIMARY);
}

/// The right cluster: three 18×18 chips with 8px gaps, right-anchored at
/// the dashboard's outer lattice margin, centred in the band.
#[test]
fn cluster_rects_are_right_anchored() {
    let [info, gear, close] = cluster_rects(screen(1440.0));
    for rect in [info, gear, close] {
        assert_eq!(rect.width(), CLUSTER_CHIP);
        assert_eq!(rect.height(), CLUSTER_CHIP);
        assert_eq!(rect.min.y, CHIP_Y);
    }
    assert!((close.max.x - (1440.0 - outer_inset(1440.0))).abs() < 0.01);
    assert!((gear.min.x - (close.min.x - CHIP_GAP - CLUSTER_CHIP)).abs() < 0.01);
    assert!((info.min.x - (gear.min.x - CHIP_GAP - CLUSTER_CHIP)).abs() < 0.01);
}

/// The count chip: 24×18, right-anchored left of the `i` cluster at the
/// same 8px rhythm (the drawer trigger column).
#[test]
fn count_chip_sits_left_of_the_cluster() {
    let ctx = ctx();
    let [info, _, _] = cluster_rects(screen(1440.0));
    let chip = count_chip_rect(&ctx, screen(1440.0));
    assert_eq!(chip.width(), COUNT_W);
    assert_eq!(chip.height(), CHIP_H);
    assert!((info.min.x - chip.max.x - CHIP_GAP).abs() < 0.01);
}

/// The full right-rail flow at the 1440×900 anchor (critical state): the
/// elements read left → right in strict order with positive gaps — wordmark
/// clears the session strip, session clears the tag, the crit group and the
/// chip clear the cluster, everything in-bounds (zero-overlap contract).
#[test]
fn rail_flow_is_ordered_and_overlap_free_at_1440() {
    let ctx = ctx();
    let frame = frame(2, true, "23:41 UTC · LINK 98% · SESSION 04:12");
    let layout = title_bar_layout(&ctx, screen(1440.0), &frame);
    let session = layout.session.expect("the anchor carries the session");
    let crit = layout.crit_token.expect("critical carries the token");
    let dot = layout.dot.expect("critical carries the dot");
    let [info, gear, close] = layout.cluster;
    // Left → right ordering with a positive gap between neighbours.
    assert!(layout.title.max.x < session.min.x);
    assert!(session.max.x < layout.label.min.x);
    assert!(layout.label.max.x < crit.min.x);
    assert!(crit.max.x < dot.min.x);
    assert!(dot.max.x < layout.chip.min.x);
    assert!(layout.chip.max.x < info.min.x);
    assert!(info.max.x < gear.min.x);
    assert!(gear.max.x < close.min.x);
    // In-bounds: everything clears the canvas edges and the band.
    assert!(layout.title.min.x >= 0.0);
    assert!(close.max.x <= 1440.0);
    for rect in [
        layout.title,
        session,
        layout.label,
        crit,
        dot,
        layout.chip,
        info,
        gear,
        close,
    ] {
        assert!(rect.min.y >= 0.0 && rect.max.y <= BAR_HEIGHT);
    }
}

/// The warn state carries no red group: no dot, no `CRIT` token (the warn
/// chip stays white/grey — E19 §12).
#[test]
fn warn_state_carries_no_crit_group() {
    let ctx = ctx();
    let frame = frame(1, false, "00:00 UTC · LINK —— · SESSION 00:00");
    let layout = title_bar_layout(&ctx, screen(2560.0), &frame);
    assert!(layout.crit_token.is_none());
    assert!(layout.dot.is_none());
    let session = layout.session.expect("2560 carries the session");
    assert!(session.max.x < layout.label.min.x);
    assert!(layout.label.max.x < layout.chip.min.x);
}

/// The cramped-canvas degradation: below the wordmark + rail's combined
/// width the session strip drops (the chip + tag + cluster always stay —
/// the honest counter is never sacrificed).
#[test]
fn session_strip_drops_on_a_cramped_canvas() {
    let ctx = ctx();
    let frame = frame(0, false, "23:41 UTC · LINK 98% · SESSION 04:12");
    let wide = title_bar_layout(&ctx, screen(1440.0), &frame);
    assert!(wide.session.is_some());
    let tight = title_bar_layout(&ctx, screen(400.0), &frame);
    assert!(
        tight.session.is_none(),
        "400px cannot carry wordmark + rail + strip"
    );
    // The chip + cluster survive the drop.
    assert!(tight.chip.max.x < tight.cluster[0].min.x);
}

/// The reopen chip: right-anchored at the ON-state chip column's horizontal
/// inset (AB-3), vertically centred in the lattice's top margin so it clears
/// the panels at any band height, 18px tall, carrying the count + hint.
#[test]
fn reopen_chip_lives_in_the_lattice_margin() {
    let ctx = ctx();
    let rect = reopen_chip_rect(&ctx, screen(1440.0), 2);
    assert_eq!(rect.min.y, REOPEN_Y, "centred in the lattice's top margin");
    assert!(
        rect.max.y < layout::LATTICE_PADDING,
        "must clear the panels"
    );
    assert!((rect.max.x - (1440.0 - outer_inset(1440.0))).abs() < 0.01);
    assert_eq!(rect.height(), CHIP_H);
    assert_eq!(reopen_label(2), "ALERTS 2 · ALT+A");
}

/// The alignment contract: the bar's left title and right cluster sit
/// exactly on the outer edges of the panels below — the rail tracks the
/// dashboard's lattice margin ([`outer_inset`]) instead of hugging the
/// window edges, at every viewport width.
#[test]
fn title_and_cluster_track_the_dashboard_outer_margin() {
    let ctx = ctx();
    let frame = frame(0, false, "");
    // 1440×900: the anchor — the inset matches the var_c panels' outer
    // columns exactly (the panels below set the bar's padding).
    let layout = title_bar_layout(&ctx, screen(1440.0), &frame);
    let inset = outer_inset(1440.0);
    assert!((layout.title.min.x - inset).abs() < 0.01);
    assert!((layout.cluster[2].max.x - (1440.0 - inset)).abs() < 0.01);
    let panels = layout::active_panels(
        egui::vec2(1440.0, 900.0),
        layout::LayoutOptions {
            top_bar_enabled: true,
            ..Default::default()
        },
    );
    let left = panels.iter().map(|(_, r)| r.min.x).fold(f32::MAX, f32::min);
    let right = panels.iter().map(|(_, r)| r.max.x).fold(f32::MIN, f32::max);
    assert!(
        (layout.title.min.x - left).abs() < 0.01,
        "the title must align with the panels' left edge"
    );
    assert!(
        (layout.cluster[2].max.x - right).abs() < 0.01,
        "the cluster must align with the panels' right edge"
    );
    // The seam is dynamic: a wider canvas shifts the inset with the lattice
    // centering margin (the bar never hugs the edges at any width).
    assert!(outer_inset(1920.0) != inset);
    assert!(outer_inset(1920.0) >= layout::LATTICE_PADDING);
    assert!(outer_inset(1920.0) < layout::LATTICE_PADDING + layout::LATTICE / 2.0);
}

/// The title bar's click contract: the hostname title, the `i` / gear / `×`
/// chips and the count chip dispatch their hits; an off-rail click
/// dispatches nothing.
#[test]
fn title_bar_chips_dispatch_their_hits() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = frame(2, true, "23:41 UTC · LINK 98% · SESSION 04:12");
    let layout = title_bar_layout(&ctx(), screen_band, &frame);
    for (rect, want) in [
        (layout.title, HeaderHit::Hostname),
        (layout.cluster[0], HeaderHit::Info),
        (layout.cluster[1], HeaderHit::Gear),
        (layout.cluster[2], HeaderHit::Close),
        (layout.chip, HeaderHit::Drawer),
    ] {
        let mut hit = None;
        click_at(screen_band, rect.center(), |ui| {
            hit = paint_title_bar(ui, &frame);
        });
        assert_eq!(hit, Some(want));
    }
    // A click between the title and the rail (no hit rect there) dispatches
    // nothing.
    let mut hit = Some(HeaderHit::Close);
    click_at(
        screen_band,
        Pos2::new(700.0, screen_band.center().y),
        |ui| {
            hit = paint_title_bar(ui, &frame);
        },
    );
    assert_eq!(hit, None);
}

/// The hostname title's click contract: clicking its hit rect emits the
/// SysInfo open/toggle action ([`HeaderHit::Hostname`] — the app routes it
/// to the same shell seam as the `i` chip / binding), and the pure
/// [`title_rect`] layout the painter + the snapshot harness share agrees
/// with the resolved frame layout.
#[test]
fn hostname_title_click_emits_the_sysinfo_hit() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let ctx = ctx();
    let frame = frame(0, false, "");
    let layout = title_bar_layout(&ctx, screen_band, &frame);
    // The shared pure layout resolves to the same rect the painter hits.
    assert_eq!(title_rect(&ctx, screen_band, frame.hostname), layout.title);
    let mut hit = None;
    click_at(screen_band, layout.title.center(), |ui| {
        hit = paint_title_bar(ui, &frame);
    });
    assert_eq!(hit, Some(HeaderHit::Hostname));
}

/// The title resolution contract: the hostname (trimmed) is the title; an
/// empty or blank hostname degrades cleanly to the brand wordmark — never a
/// blank title.
#[test]
fn title_falls_back_to_the_brand_wordmark() {
    assert_eq!(title_text("ott-demo"), "ott-demo");
    assert_eq!(title_text("  joshua-pc  "), "joshua-pc");
    assert_eq!(title_text(""), BRAND_FALLBACK);
    assert_eq!(title_text("   "), BRAND_FALLBACK);
    assert_eq!(BRAND_FALLBACK, "OVER·THE·TOP");

    let ctx = ctx();
    let blank = HeaderFrame::default();
    assert_eq!(blank.title(), BRAND_FALLBACK);
    let named = HeaderFrame {
        hostname: "ott-demo",
        ..Default::default()
    };
    assert_eq!(named.title(), "ott-demo");
    // The layout measures the resolved title: the fallback's box is wider
    // than the short hostname's, both left-anchored at the wordmark margin.
    let wide = title_rect(&ctx, screen(1440.0), "");
    let narrow = title_rect(&ctx, screen(1440.0), "ott-demo");
    assert!(wide.width() > narrow.width());
    assert_eq!(wide.min.x, narrow.min.x);
    assert_eq!(wide.min.y, narrow.min.y);
}

/// The OFF-state chip dispatches [`HeaderHit::Reopen`] on click.
#[test]
fn reopen_chip_dispatches_reopen() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 60.0));
    let ctx = ctx();
    let rect = reopen_chip_rect(&ctx, screen_band, 0);
    let mut hit = None;
    click_at(screen_band, rect.center(), |ui| {
        hit = paint_reopen_chip(ui, 0);
    });
    assert_eq!(hit, Some(HeaderHit::Reopen));
}

/// Every clickable rail element — the hostname title included — asks for
/// the pointing-hand cursor on hover.
#[test]
fn rail_chips_show_the_pointing_hand() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = frame(0, false, "");
    let layout = title_bar_layout(&ctx(), screen_band, &frame);
    for rect in [
        layout.title,
        layout.chip,
        layout.cluster[0],
        layout.cluster[1],
        layout.cluster[2],
    ] {
        let icon = cursor_icon_at(screen_band, rect.center(), |ui| {
            paint_title_bar(ui, &frame);
        });
        assert_eq!(icon, egui::CursorIcon::PointingHand);
    }
}
