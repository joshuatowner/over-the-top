//! S1 unit tests: mode resolution, shell geometry, and the native-window
//! headless guard.

use super::*;

fn screen(w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))
}

/// `Auto` picks the inline modal only on viewports ≥ 1000×700 (the
/// boundary itself resolves to the modal).
#[test]
fn auto_resolves_modal_on_large_viewports() {
    assert_eq!(
        resolve_mode(DetailWindowMode::Auto, screen(1440.0, 900.0)),
        ResolvedMode::InlineModal
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::Auto, screen(1000.0, 700.0)),
        ResolvedMode::InlineModal
    );
}

/// Compact viewports (below the 1000×700 threshold) fall back to the
/// full-viewport HUD.
#[test]
fn auto_resolves_full_on_compact_viewports() {
    assert_eq!(
        resolve_mode(DetailWindowMode::Auto, screen(900.0, 600.0)),
        ResolvedMode::InlineFull
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::Auto, screen(699.0, 1200.0)),
        ResolvedMode::InlineFull
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::Auto, screen(1200.0, 699.0)),
        ResolvedMode::InlineFull
    );
}

/// Explicit modes pass through untouched at any viewport size.
#[test]
fn explicit_modes_override_auto() {
    let big = screen(1440.0, 900.0);
    let small = screen(900.0, 600.0);
    assert_eq!(
        resolve_mode(DetailWindowMode::InlineFull, big),
        ResolvedMode::InlineFull
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::InlineModal, small),
        ResolvedMode::InlineModal
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::NativeWindow, big),
        ResolvedMode::NativeWindow
    );
    assert_eq!(
        resolve_mode(DetailWindowMode::NativeWindow, small),
        ResolvedMode::NativeWindow
    );
}

/// Modal geometry at 1440×900: centered size-capped panel, 48px header
/// band, content inset by PAD sides with a CONTENT_GAP below the rule,
/// ✕ flush top-right.
#[test]
fn modal_geometry_centers_panel_and_insets_content() {
    let s = screen(1440.0, 900.0);
    let geo = shell_geometry(ResolvedMode::InlineModal, s, Vec2::new(860.0, 620.0));
    assert_eq!(geo.panel.width(), 860.0);
    assert_eq!(geo.panel.height(), 620.0);
    assert_eq!(geo.panel.center(), s.center());
    assert_eq!(geo.header_rule_y, geo.panel.min.y + 48.0);
    assert_eq!(geo.content.min.x, geo.panel.min.x + PAD);
    assert_eq!(geo.content.max.x, geo.panel.max.x - PAD);
    assert_eq!(geo.content.min.y, geo.header_rule_y + 1.0 + CONTENT_GAP);
    assert_eq!(geo.content.max.y, geo.panel.max.y - PAD);
    assert!(geo.content.width() > 0.0 && geo.content.height() > 0.0);
    assert_eq!(geo.close.width(), CLOSE);
    assert_eq!(geo.close.max.x, geo.panel.max.x - PAD);
    assert_eq!(geo.close.center().y, geo.panel.min.y + PAD + TEXT_H / 2.0);
}

/// Small screens clamp the panel to `screen - 2·margin`, still centered;
/// degenerate viewports must not invert the content rect.
#[test]
fn modal_geometry_clamps_to_small_screens() {
    let small = screen(800.0, 600.0);
    let geo = shell_geometry(ResolvedMode::InlineModal, small, Vec2::new(860.0, 620.0));
    assert_eq!(geo.panel.width(), 800.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.height(), 600.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.center(), small.center());

    let tiny = screen(120.0, 120.0);
    let geo = shell_geometry(ResolvedMode::InlineModal, tiny, Vec2::new(860.0, 620.0));
    assert!(
        geo.content.height() >= 0.0,
        "degenerate screen must not invert"
    );
    assert!(geo.content.width() >= 0.0);
}

/// Full-viewport geometry: the surface is the whole screen; content spans
/// the PAD insets below the header rule and runs flush to the bottom edge.
#[test]
fn full_geometry_uses_whole_screen() {
    let s = screen(900.0, 600.0);
    let geo = shell_geometry(ResolvedMode::InlineFull, s, Vec2::ZERO);
    assert_eq!(geo.panel, s);
    assert_eq!(geo.header_rule_y, 48.0);
    assert_eq!(geo.content.min.x, PAD);
    assert_eq!(geo.content.max.x, 900.0 - PAD);
    assert_eq!(geo.content.min.y, 48.0 + 1.0 + CONTENT_GAP);
    assert_eq!(geo.content.max.y, 600.0);
    assert_eq!(geo.close.max.x, 900.0 - PAD);
    // The NativeWindow fallback shares the full-viewport geometry.
    assert_eq!(
        shell_geometry(ResolvedMode::NativeWindow, s, Vec2::ZERO),
        geo
    );
}

/// Q5: the shell's ✕ close reports the pointing-hand cursor on hover (both
/// surfaces), while the click-absorbing backdrop over an empty content area
/// keeps the default cursor.
#[test]
fn close_button_reports_pointing_hand() {
    use crate::widgets::testutil::cursor_icon_at;

    let s = screen(1440.0, 900.0);
    let panel_size = Vec2::new(860.0, 620.0);
    let modal_geo = shell_geometry(ResolvedMode::InlineModal, s, panel_size);
    let full_geo = shell_geometry(ResolvedMode::InlineFull, s, Vec2::ZERO);

    let probe = |mode: DetailWindowMode, at: Pos2| -> egui::CursorIcon {
        let spec = ShellSpec {
            mode,
            title: "SYSTEM INFO",
            meta: "",
            panel_size,
        };
        cursor_icon_at(s, at, |ui| {
            let mut render = |_ui: &mut egui::Ui, _rect: Rect| {};
            show_detail_shell(ui, s, &spec, &mut render);
        })
    };

    // The ✕ on both the modal and the full-viewport surface.
    assert_eq!(
        probe(DetailWindowMode::InlineModal, modal_geo.close.center()),
        egui::CursorIcon::PointingHand,
        "modal ✕ lost the pointing-hand cursor"
    );
    assert_eq!(
        probe(DetailWindowMode::InlineFull, full_geo.close.center()),
        egui::CursorIcon::PointingHand,
        "full-view ✕ lost the pointing-hand cursor"
    );
    // The backdrop over the (empty) content area absorbs clicks but is not
    // a control: default cursor.
    assert_eq!(
        probe(DetailWindowMode::InlineModal, modal_geo.content.center()),
        egui::CursorIcon::Default,
        "the backdrop must not claim the hand cursor"
    );
}

/// B6/SI2: the System Info shell feeds the modal a content-fitted panel
/// height (`sysinfo::needed_panel_height`): on a tall screen the panel
/// shrinks tightly to the Alt 3 surface (identity strip + Tier B ledger +
/// pinned footer/note — exact fit, no clamp), and on a short screen it caps
/// at `screen − 2·margin`, starving the ledger into its scroll branch.
#[test]
fn sysinfo_panel_fits_content_and_caps_on_short_screens() {
    use crate::widgets::sysinfo;
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let panel_h = sysinfo::needed_panel_height(&snap);
    // The balanced SI-2 column split shrank the fitted sheet (591 → 539),
    // so the floor guards against a degenerate fit, not the old height.
    assert!(
        panel_h > 520.0,
        "the Alt 3 fitted panel must carry the identity strip + Tier B ledger: {panel_h}"
    );

    let tall = screen(1440.0, 900.0);
    let geo = shell_geometry(ResolvedMode::InlineModal, tall, Vec2::new(960.0, panel_h));
    assert_eq!(geo.panel.height(), panel_h, "tall screens must not clamp");
    assert_eq!(
        geo.content.height(),
        panel_h - MODAL_CHROME_HEIGHT,
        "the content rect fits the ledger exactly"
    );

    let short = screen(1200.0, 480.0);
    let geo = shell_geometry(ResolvedMode::InlineModal, short, Vec2::new(960.0, panel_h));
    assert_eq!(
        geo.panel.height(),
        short.height() - 2.0 * SCREEN_MARGIN,
        "short screens cap at screen − 2·margin"
    );
    assert!(
        geo.content.height() < panel_h - MODAL_CHROME_HEIGHT,
        "the short screen must starve the ledger into its scroll branch"
    );
}

/// FU4: the header band above a content rect is the shell's title row —
/// [`HEADER_H`] (48 = PAD + title line + pad) tall, flush above the 1px
/// rule + [`CONTENT_GAP`] content inset, PAD-inset on the sides (the
/// file-usage mode toggle aligns its chrome through this band).
#[test]
fn header_band_sits_flush_above_content() {
    let content = Rect::from_min_max(Pos2::new(20.0, 69.0), Pos2::new(1100.0, 720.0));
    let band = header_band_above(content);
    assert!((band.height() - HEADER_H).abs() < 0.01, "band = title row");
    assert!(
        (content.min.y - band.max.y - (1.0 + CONTENT_GAP)).abs() < 0.01,
        "rule + gap between band and content"
    );
    assert!((band.min.x - (content.min.x - PAD)).abs() < 0.01);
    assert!((band.max.x - (content.max.x + PAD)).abs() < 0.01);
}

/// The native-window wrapper is a guarded no-op when the runtime cannot
/// host viewports: a fresh egui context embeds by default (and CI sets
/// `OTT_HEADLESS`), so it must refuse rather than panic.
#[test]
fn native_window_guard_degrades_when_unsupported() {
    let ctx = egui::Context::default();
    assert!(
        !native_viewports_available(&ctx),
        "fresh contexts embed viewports by default"
    );
    assert!(!show_native_detail_window(
        &ctx,
        "ott-detail-test",
        "Detail",
        [640.0, 480.0],
        |_ui, _class| {}
    ));
}
