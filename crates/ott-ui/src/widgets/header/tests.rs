//! W1b → v01311 R6 widget tests: the Round 4 Option C grammar pinning — the
//! quiet/firing alert ladder, the right-anchored rail flow (clock → alerts
//! → gear → tuck at the uniform rhythm, zero overlap), the `user@hostname`
//! title resolution + the S4 info square right of it, the C1 corner un-tuck
//! in the lattice margin, the hit dispatch + pointing-hand cursor and the
//! harmonized one-pen icon geometry. The headless two-pass helpers from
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

/// The standard test frame: the mock machine's `ott@ott-demo` title over
/// the given rail state (the identity is the app-side; the widget only lays
/// out + paints what it is handed).
fn frame<'a>(count: usize, clock: &'a str) -> HeaderFrame<'a> {
    HeaderFrame {
        count,
        clock,
        username: "ott",
        hostname: "ott-demo",
    }
}

/// W1b: the band steps up to the Round 4 44px reservation — the bar height
/// and the layout slot are the same number by construction.
#[test]
fn bar_height_is_the_round_4_band() {
    assert_eq!(BAR_HEIGHT, 44.0);
    assert_eq!(BAR_HEIGHT, layout::TOP_BAR_HEIGHT);
}

/// The alert state ladder, pinned: quiet (0) keeps the hollow dim grammar,
/// any firing count owns the bar's only `#c40606` (E19 §12).
#[test]
fn alert_state_ladder_steps_quiet_firing() {
    assert_eq!(AlertState::of(0), AlertState::Quiet);
    assert_eq!(AlertState::of(1), AlertState::Firing);
    assert_eq!(AlertState::of(12), AlertState::Firing);
    assert_eq!(AlertState::Quiet.ink(), theme::INK_DIM);
    assert_eq!(AlertState::Firing.ink(), theme::ERROR);
}

/// The right rail's icon boxes: two 16px hit boxes at the uniform 16px gap,
/// right-anchored at the dashboard's outer lattice margin, centred in the
/// band (tuck rightmost, gear left of it).
#[test]
fn rail_icons_are_right_anchored() {
    let scr = screen(1440.0);
    let [tuck, gear] = [tuck_rect(scr), gear_rect(scr)];
    for rect in [tuck, gear] {
        assert_eq!(rect.width(), ICON_HIT);
        assert_eq!(rect.height(), ICON_HIT);
        assert_eq!(rect.center().y, BAR_HEIGHT / 2.0);
    }
    let inset = outer_inset(1440.0);
    assert!((tuck.max.x - (1440.0 - inset)).abs() < 0.01);
    assert!((gear.max.x - (tuck.min.x - RAIL_GAP)).abs() < 0.01);
    assert!((tuck.min.x - gear.max.x - RAIL_GAP).abs() < 0.01);
}

/// The full right-rail flow at the 1440×900 anchor (firing state): the
/// elements read left → right in strict order with positive gaps — title
/// clears the S4 square, the square the clock, the clock the alert group,
/// the group the gear and the tuck, everything in-bounds (zero-overlap
/// contract).
#[test]
fn rail_flow_is_ordered_and_overlap_free_at_1440() {
    let ctx = ctx();
    let frame = frame(1, "5:15 PM");
    let layout = title_bar_layout(&ctx, screen(1440.0), &frame);
    // Left → right ordering with a positive gap between neighbours.
    assert!(layout.title.max.x < layout.info.min.x);
    assert!((layout.info.min.x - layout.title.max.x - INFO_GAP).abs() < 0.01);
    assert!(layout.info.max.x < layout.clock.min.x);
    assert!(layout.clock.max.x + RAIL_GAP <= layout.alerts.min.x + 0.01);
    assert!(layout.alerts.max.x + RAIL_GAP <= layout.gear.min.x + 0.01);
    assert!(layout.gear.max.x + RAIL_GAP <= layout.tuck.min.x + 0.01);
    // In-bounds: everything clears the canvas edges and the band.
    assert!(layout.title.min.x >= 0.0);
    assert!(layout.tuck.max.x <= 1440.0);
    for rect in [
        layout.title,
        layout.info,
        layout.clock,
        layout.alerts,
        layout.gear,
        layout.tuck,
    ] {
        assert!(rect.min.y >= 0.0 && rect.max.y <= BAR_HEIGHT);
    }
    // The alert group carries the glyph column + the count gap + digits.
    assert!(layout.alerts.width() > ICON_W + COUNT_GAP);
}

/// R6/S4: the info square seats 8px right of the resolved title box — a
/// 12px sharp frame vertically centred on the band, clear of the clock rail
/// (the shared SysInfo trigger's anchor).
#[test]
fn info_square_sits_right_of_the_title() {
    let ctx = ctx();
    let scr = screen(1440.0);
    let layout = title_bar_layout(&ctx, scr, &frame(0, "5:15 PM"));
    assert_eq!(layout.info.width(), INFO_BOX);
    assert_eq!(layout.info.height(), INFO_BOX);
    assert!((layout.info.min.x - layout.title.max.x - INFO_GAP).abs() < 0.01);
    assert!((layout.info.center().y - BAR_HEIGHT / 2.0).abs() < 0.01);
    assert!(layout.info.max.x < layout.clock.min.x);
}

/// The alignment contract: the bar's left title and right rail sit exactly
/// on the outer edges of the panels below — the rail tracks the dashboard's
/// lattice margin ([`outer_inset`]) instead of hugging the window edges, at
/// every viewport width.
#[test]
fn title_and_rail_track_the_dashboard_outer_margin() {
    let ctx = ctx();
    let frame = frame(0, "5:15 PM");
    // 1440×900: the anchor — the inset matches the var_c panels' outer
    // columns exactly (the panels below set the bar's padding).
    let layout = title_bar_layout(&ctx, screen(1440.0), &frame);
    let inset = outer_inset(1440.0);
    assert!((layout.title.min.x - inset).abs() < 0.01);
    assert!((layout.tuck.max.x - (1440.0 - inset)).abs() < 0.01);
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
        (layout.tuck.max.x - right).abs() < 0.01,
        "the rail must align with the panels' right edge"
    );
    // The seam is dynamic: a wider canvas shifts the inset with the lattice
    // centering margin (the bar never hugs the edges at any width).
    assert!(outer_inset(1920.0) != inset);
    assert!(outer_inset(1920.0) >= layout::LATTICE_PADDING);
    assert!(outer_inset(1920.0) < layout::LATTICE_PADDING + layout::LATTICE / 2.0);
}

/// The title resolution contract: the Fastfetch-matched `user@host` when
/// both halves carry, the hostname alone when no username does, the brand
/// wordmark when the hostname is blank — never a blank title.
#[test]
fn title_falls_back_honestly() {
    assert_eq!(title_text("joshua", "atlas-9"), "joshua@atlas-9");
    assert_eq!(title_text("", "atlas-9"), "atlas-9");
    assert_eq!(title_text("  ", "  atlas-9  "), "atlas-9");
    assert_eq!(title_text("joshua", ""), BRAND_FALLBACK);
    assert_eq!(title_text("", ""), BRAND_FALLBACK);
    assert_eq!(BRAND_FALLBACK, "OVER·THE·TOP");

    let ctx = ctx();
    let blank = HeaderFrame::default();
    assert_eq!(blank.title(), BRAND_FALLBACK);
    let named = HeaderFrame {
        username: "ott",
        hostname: "ott-demo",
        ..Default::default()
    };
    assert_eq!(named.title(), "ott@ott-demo");
    // The layout measures the resolved label: `user@host` is wider than the
    // hostname alone, both left-anchored at the wordmark margin.
    let full = title_rect(&ctx, screen(1440.0), "joshua", "atlas-9");
    let host_only = title_rect(&ctx, screen(1440.0), "", "atlas-9");
    assert!(full.width() > host_only.width());
    assert_eq!(full.min.x, host_only.min.x);
    assert_eq!(full.min.y, host_only.min.y);
}

/// The clock readout rides left of the alert group at the uniform gap, and
/// the alert group's width tracks the count's digits (right edge fixed).
#[test]
fn clock_and_alert_group_share_the_rail_rhythm() {
    let ctx = ctx();
    let one = title_bar_layout(&ctx, screen(1440.0), &frame(1, "5:15 PM"));
    let many = title_bar_layout(&ctx, screen(1440.0), &frame(12345, "5:15 PM"));
    assert!((one.clock.max.x + RAIL_GAP - one.alerts.min.x).abs() < 0.01);
    assert!((many.clock.max.x + RAIL_GAP - many.alerts.min.x).abs() < 0.01);
    assert_eq!(
        one.alerts.max.x, many.alerts.max.x,
        "the group right edge is fixed"
    );
    assert!(
        many.alerts.width() > one.alerts.width(),
        "the digits widen it"
    );
    assert!(one.clock.min.y >= 0.0 && one.clock.max.y <= BAR_HEIGHT);
}

/// The title bar's click contract: the title, the S4 square (the shared
/// SysInfo trigger), the alert group, the gear and the tuck dispatch their
/// hits; an off-rail click dispatches nothing.
#[test]
fn title_bar_hits_dispatch_their_kinds() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = frame(1, "5:15 PM");
    let layout = title_bar_layout(&ctx(), screen_band, &frame);
    for (rect, want) in [
        (layout.title, HeaderHit::Hostname),
        (layout.info, HeaderHit::Hostname),
        (layout.alerts, HeaderHit::Drawer),
        (layout.gear, HeaderHit::Gear),
        (layout.tuck, HeaderHit::Tuck),
    ] {
        let mut hit = None;
        click_at(screen_band, rect.center(), |ui| {
            hit = paint_title_bar(ui, &frame);
        });
        assert_eq!(hit, Some(want));
    }
    // A click between the title and the rail (no hit rect there) dispatches
    // nothing.
    let mut hit = Some(HeaderHit::Tuck);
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
/// SysInfo open/toggle action ([`HeaderHit::Hostname`]), and the pure
/// [`title_rect`] layout the painter + the snapshot harness share agrees
/// with the resolved frame layout.
#[test]
fn hostname_title_click_emits_the_sysinfo_hit() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let ctx = ctx();
    let frame = frame(0, "5:15 PM");
    let layout = title_bar_layout(&ctx, screen_band, &frame);
    // The shared pure layout resolves to the same rect the painter hits.
    assert_eq!(
        title_rect(&ctx, screen_band, frame.username, frame.hostname),
        layout.title
    );
    let mut hit = None;
    click_at(screen_band, layout.title.center(), |ui| {
        hit = paint_title_bar(ui, &frame);
    });
    assert_eq!(hit, Some(HeaderHit::Hostname));
}

/// The OFF-state corner dispatches [`HeaderHit::Reopen`] on click.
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

/// R6/C1: the corner un-tuck tucks into the top-right lattice margin —
/// right-aligned at `screen.max.x - LATTICE_PADDING` (zero reserved strip,
/// the old edge-hugging chip is retired), vertically centred inside the
/// 25px top margin, and the width tracks the count's digits.
#[test]
fn reopen_corner_tucks_into_the_lattice_margin() {
    let ctx = ctx();
    let scr = screen(1440.0);
    let quiet = reopen_chip_rect(&ctx, scr, 0);
    let many = reopen_chip_rect(&ctx, scr, 123);
    assert!((quiet.max.x - (1440.0 - layout::LATTICE_PADDING)).abs() < 0.01);
    assert_eq!(quiet.height(), ICON_HIT);
    assert!((quiet.center().y - CORNER_CY).abs() < 0.01);
    assert!(quiet.min.y >= 0.0 && quiet.max.y <= layout::LATTICE_PADDING);
    assert!(
        many.width() > quiet.width(),
        "the digits widen the corner group"
    );
    // The quiet corner carries the glyph column + the count gap + the C1
    // gap + the inverted Tuck column.
    assert!(quiet.width() > ICON_W + COUNT_GAP + CORNER_GAP + ICON_W);
}

/// Every clickable rail element — the title, the S4 square included — asks
/// for the pointing-hand cursor on hover.
#[test]
fn rail_hits_show_the_pointing_hand() {
    let screen_band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, BAR_HEIGHT));
    let frame = frame(0, "5:15 PM");
    let layout = title_bar_layout(&ctx(), screen_band, &frame);
    for rect in [
        layout.title,
        layout.info,
        layout.alerts,
        layout.gear,
        layout.tuck,
    ] {
        let icon = cursor_icon_at(screen_band, rect.center(), |ui| {
            paint_title_bar(ui, &frame);
        });
        assert_eq!(icon, egui::CursorIcon::PointingHand);
    }
}

/// The Round 4 geometry read through a runtime seam — the pins below stay
/// test failures (a bare const comparison would be compile-time evaluated
/// and trip clippy's `assertions_on_constants`).
struct PinnedGeometry {
    stroke: f32,
    gap: f32,
    glyph_box_w: f32,
    tri_box_w: f32,
    tri_box_h: f32,
    hex_edge: f32,
    bore_inside_hex: bool,
    tuck_bar_span: f32,
    apex_clears_bar: bool,
    chevron_base_below_bar: bool,
    info_box: f32,
    info_gap: f32,
    corner_gap: f32,
}

fn pinned_geometry() -> PinnedGeometry {
    PinnedGeometry {
        stroke: ICON_STROKE,
        gap: RAIL_GAP,
        glyph_box_w: ICON_W,
        tri_box_w: TRI_HW * 2.0 + ICON_STROKE,
        tri_box_h: TRI_DY * 2.0 + ICON_STROKE,
        hex_edge: HEX_R * 2.0,
        bore_inside_hex: BORE_R < HEX_R,
        tuck_bar_span: TUCK_SPAN * 2.0,
        apex_clears_bar: TUCK_APEX_DY > TUCK_BAR_DY,
        chevron_base_below_bar: TUCK_APEX_DY + TUCK_CH_H > TUCK_BAR_DY,
        info_box: INFO_BOX,
        info_gap: INFO_GAP,
        corner_gap: CORNER_GAP,
    }
}

/// The harmonized one-pen geometry is pinned: the uniform stroke, the
/// triangle/hex/tuck constants from the Round 4 mock, the chevron's
/// mitered apex sitting BELOW the top bar (the up-chevron reads up), and
/// the R6 additions — the S4 12px square 8px right of the title, the C1
/// 12px corner gap.
#[test]
fn icon_family_geometry_is_pinned() {
    let g = pinned_geometry();
    assert_eq!(g.stroke, 1.4, "the one pen weight");
    assert_eq!(g.gap, 16.0, "the uniform rail rhythm");
    assert_eq!(g.glyph_box_w, 13.4, "the stroke-inclusive glyph box");
    // Triangle: 12px base + one pen = the glyph column; fits the band.
    assert_eq!(g.tri_box_w, g.glyph_box_w);
    assert!(g.tri_box_h <= BAR_HEIGHT);
    // Gear 4: flat-top hex (12px edge) with the bore ring inside it.
    assert_eq!(g.hex_edge, 12.0);
    assert!(g.bore_inside_hex);
    // Tuck 4: the bar rides above the chevron; the apex clears the bar.
    assert_eq!(g.tuck_bar_span, 12.0, "the bar's span");
    assert!(g.apex_clears_bar);
    assert!(g.chevron_base_below_bar);
    // R6: the S4 square + its title gap; the C1 corner gap.
    assert_eq!(g.info_box, 12.0, "the S4 sharp frame");
    assert_eq!(g.info_gap, 8.0, "the S4 title gap");
    assert_eq!(g.corner_gap, 12.0, "the C1 corner gap");
}
