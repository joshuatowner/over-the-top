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
    let geo = shell_geometry(ResolvedMode::InlineModal, s, Vec2::new(860.0, 620.0), false);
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
    let geo = shell_geometry(
        ResolvedMode::InlineModal,
        small,
        Vec2::new(860.0, 620.0),
        false,
    );
    assert_eq!(geo.panel.width(), 800.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.height(), 600.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.center(), small.center());

    let tiny = screen(120.0, 120.0);
    let geo = shell_geometry(
        ResolvedMode::InlineModal,
        tiny,
        Vec2::new(860.0, 620.0),
        false,
    );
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
    let geo = shell_geometry(ResolvedMode::InlineFull, s, Vec2::ZERO, false);
    assert_eq!(geo.panel, s);
    assert_eq!(geo.header_rule_y, 48.0);
    assert_eq!(geo.content.min.x, PAD);
    assert_eq!(geo.content.max.x, 900.0 - PAD);
    assert_eq!(geo.content.min.y, 48.0 + 1.0 + CONTENT_GAP);
    assert_eq!(geo.content.max.y, 600.0);
    assert_eq!(geo.close.max.x, 900.0 - PAD);
    // The NativeWindow fallback shares the full-viewport geometry.
    assert_eq!(
        shell_geometry(ResolvedMode::NativeWindow, s, Vec2::ZERO, false),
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
    let modal_geo = shell_geometry(ResolvedMode::InlineModal, s, panel_size, false);
    let full_geo = shell_geometry(ResolvedMode::InlineFull, s, Vec2::ZERO, false);

    let probe = |mode: DetailWindowMode, at: Pos2| -> egui::CursorIcon {
        let spec = ShellSpec {
            mode,
            title: "SYSTEM INFO",
            meta: "",
            panel_size,
            id: "cursor-probe",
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

/// B6/SI2/W3: the System Info shell feeds the modal a content-fitted panel
/// height (`sysinfo::needed_panel_height`): on a tall screen the panel
/// shrinks tightly to the Var C surface (hero card + grouped grid + pinned
/// footer/note — exact fit, no clamp), and on a short screen it caps at
/// `screen − 2·margin`, starving the body into its unified scroll.
#[test]
fn sysinfo_panel_fits_content_and_caps_on_short_screens() {
    use crate::widgets::sysinfo;
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let panel_h = sysinfo::needed_panel_height(&snap);
    // The W3 surface carries the hero card + the 14-row hardware/identity
    // column, so the fitted sheet clears the old floor by a wide margin.
    assert!(
        panel_h > 520.0,
        "the Var C fitted panel must carry the hero card + grouped grid: {panel_h}"
    );

    let tall = screen(1440.0, 1000.0);
    let geo = shell_geometry(
        ResolvedMode::InlineModal,
        tall,
        Vec2::new(960.0, panel_h),
        false,
    );
    assert_eq!(geo.panel.height(), panel_h, "tall screens must not clamp");
    assert_eq!(
        geo.content.height(),
        panel_h - MODAL_CHROME_HEIGHT,
        "the content rect fits the ledger exactly"
    );

    let short = screen(1200.0, 480.0);
    let geo = shell_geometry(
        ResolvedMode::InlineModal,
        short,
        Vec2::new(960.0, panel_h),
        false,
    );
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

/// F1: the expanded modal ignores `panel_size` and fills the display area
/// with the tiny [`EXPANDED_MARGIN`] outer margin (centered), while the
/// standard modal keeps the size cap; chrome + content follow the panel.
/// The full-viewport HUD ignores the flag (already display-filling).
#[test]
fn expanded_geometry_fills_the_display_with_a_tiny_margin() {
    let s = screen(1440.0, 900.0);
    let size = Vec2::new(860.0, 620.0);
    let std = shell_geometry(ResolvedMode::InlineModal, s, size, false);
    let exp = shell_geometry(ResolvedMode::InlineModal, s, size, true);
    assert_eq!(std.panel.width(), 860.0, "the standard modal keeps the cap");
    assert_eq!(
        exp.panel.width(),
        s.width() - 2.0 * EXPANDED_MARGIN,
        "expanded fills width minus the tiny margin"
    );
    assert_eq!(
        exp.panel.height(),
        s.height() - 2.0 * EXPANDED_MARGIN,
        "expanded fills height minus the tiny margin"
    );
    assert_eq!(exp.panel.center(), s.center());
    assert!(exp.panel.width() > std.panel.width());
    assert_eq!(exp.content.min.x, exp.panel.min.x + PAD);
    assert_eq!(exp.content.max.x, exp.panel.max.x - PAD);
    assert_eq!(exp.close.max.x, exp.panel.max.x - PAD);
    assert_eq!(
        shell_geometry(ResolvedMode::InlineFull, s, size, true).panel,
        s,
        "the full view never expands"
    );
}

/// F1/FUP4/NC10: the expand/restore hit area is the unframed square in the
/// header band — the shared 24×24 button grammar, directly left of the ✕
/// (NC10 retired the header's `ESC` zone) on the header line.
#[test]
fn expand_button_sits_directly_left_of_close() {
    let geo = shell_geometry(
        ResolvedMode::InlineModal,
        screen(1440.0, 900.0),
        Vec2::new(860.0, 620.0),
        false,
    );
    assert_eq!(geo.expand.width(), EXPAND);
    assert_eq!(geo.expand.height(), EXPAND);
    assert_eq!(
        geo.expand.height(),
        geo.close.height(),
        "FUP4: the hit rect matches the ✕ close's height"
    );
    // NC10: both buttons derive their hit rect from the one shared constant.
    assert_eq!(CLOSE, EXPAND, "the ✕ and ⛶ share the NC10 hit rect");
    assert_eq!(CLOSE, 24.0, "NC10: the shared hit rect is 24×24");
    assert_eq!(geo.expand.max.x, geo.close.min.x - CLOSE_GAP);
    assert_eq!(geo.expand.center().y, geo.close.center().y);
    // The P0.1 actions reservation clears the button (v3 chrome never collides).
    let slots = crate::widgets::detail_shell::header_slots(geo.panel, 236.0);
    assert!(slots.actions.max.x <= geo.expand.min.x - CLOSE_GAP);
}

/// F1: the persisted expand state is per-shell id and flips on toggle.
#[test]
fn expand_state_persists_per_shell_id() {
    let ctx = egui::Context::default();
    assert!(!expanded_state(&ctx, "a"), "fresh shells start standard");
    assert!(toggle_expanded(&ctx, "a"));
    assert!(expanded_state(&ctx, "a"));
    assert!(!toggle_expanded(&ctx, "a"), "a second click restores");
    assert!(!expanded_state(&ctx, "b"), "ids are independent");
}

/// F1: clicking the expand button toggles the persisted state (the click
/// frame still paints the standard geometry; the next frame fills the
/// display) and the button reports the pointing-hand cursor on hover.
#[test]
fn expand_button_click_toggles_and_expands_from_the_next_frame() {
    use crate::widgets::testutil::cursor_icon_at;

    let s = screen(1440.0, 900.0);
    let size = Vec2::new(860.0, 620.0);
    let std = shell_geometry(ResolvedMode::InlineModal, s, size, false);
    let exp = shell_geometry(ResolvedMode::InlineModal, s, size, true);

    // Hover frame: the button claims the pointing-hand cursor (Q5).
    let hover = |ui: &mut egui::Ui| {
        let spec = ShellSpec {
            mode: DetailWindowMode::InlineModal,
            title: "SYSTEM INFO",
            meta: "",
            panel_size: size,
            id: "expand-probe",
        };
        show_detail_shell(ui, s, &spec, &mut |_ui, _rect| {});
    };
    assert_eq!(
        cursor_icon_at(s, std.expand.center(), hover),
        egui::CursorIcon::PointingHand,
        "the expand button lost the pointing-hand cursor"
    );

    // Three frames: 0 registers the chrome rects, 1 delivers the click,
    // 2 observes the toggled geometry (no click events after the toggle —
    // a late click would flip the state back).
    let mut rects = Vec::new();
    let mut seen = Vec::new();
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    for pass in 0..3 {
        let events = if pass == 1 {
            let pos = std.expand.center();
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ]
        } else {
            vec![]
        };
        let input = egui::RawInput {
            screen_rect: Some(s),
            events: events.clone(),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("expand_probe"),
                egui::UiBuilder::new().max_rect(s),
            );
            let spec = ShellSpec {
                mode: DetailWindowMode::InlineModal,
                title: "SYSTEM INFO",
                meta: "",
                panel_size: size,
                id: "expand-probe",
            };
            show_detail_shell(&mut child, s, &spec, &mut |_ui, rect| rects.push(rect));
            seen.push(expanded_state(ui.ctx(), "expand-probe"));
        });
        output.textures_delta.clear();
    }
    assert_eq!(seen, [false, true, true], "the click toggles once");
    assert_eq!(rects[0], std.content, "frame 0 paints the standard modal");
    assert_eq!(
        rects[1], std.content,
        "the click frame still paints the standard modal"
    );
    assert_eq!(
        rects[2], exp.content,
        "the next frame fills the display area"
    );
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
