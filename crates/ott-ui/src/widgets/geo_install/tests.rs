//! PA10 unit tests: the GeoIP install grammar — the pure status→text
//! mapping, the measure-then-layout lens stack, and the lens button
//! click/cursor contract (the `testutil` two-pass pattern).

use eframe::egui::{self, Pos2, Rect};
use ott_core::DownloadStatus;

use crate::widgets::{
    geo_install::{self, GeoAction, GeoDbView},
    testutil,
};

fn view(installed: Option<&str>, status: DownloadStatus) -> GeoDbView {
    GeoDbView {
        installed: installed.map(str::to_owned),
        status,
    }
}

fn layout_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

// ── Pure state→text mapping ────────────────────────────────────────────────

/// The Settings row status grammar: `NOT INSTALLED` / `LOADED · <file>`
/// (idle or ready), the progress lines, and the honest `FAILED · <msg>`.
#[test]
fn status_line_maps_the_lifecycle() {
    let idle = view(None, DownloadStatus::Idle);
    assert_eq!(idle.status_line(), "NOT INSTALLED");
    assert_eq!(
        view(Some("dbip-country-lite.mmdb"), DownloadStatus::Idle).status_line(),
        "LOADED · dbip-country-lite.mmdb"
    );
    assert_eq!(
        view(Some("dbip-country-lite.mmdb"), DownloadStatus::Ready).status_line(),
        "LOADED · dbip-country-lite.mmdb"
    );
    assert_eq!(
        view(
            None,
            DownloadStatus::Downloading {
                bytes: 2_097_152,
                total: Some(4_166_653)
            }
        )
        .status_line(),
        "DOWNLOADING · 2.0 / 4.0 MB"
    );
    assert_eq!(
        view(
            None,
            DownloadStatus::Downloading {
                bytes: 524_288,
                total: None
            }
        )
        .status_line(),
        "DOWNLOADING · 0.5 MB"
    );
    assert_eq!(
        view(None, DownloadStatus::Verifying).status_line(),
        "VERIFYING DATABASE"
    );
    assert_eq!(
        view(None, DownloadStatus::Failed("offline".to_owned())).status_line(),
        "FAILED · offline"
    );
}

/// The progress / error lines: the lens status slot carries the live line
/// while in flight, the honest message on failure, nothing at rest.
#[test]
fn progress_and_error_lines_are_scoped() {
    let idle = view(None, DownloadStatus::Idle);
    assert_eq!(idle.progress_line(), None);
    assert_eq!(idle.error_line(), None);
    assert!(view(None, DownloadStatus::Verifying)
        .progress_line()
        .is_some_and(|l| l == "VERIFYING DATABASE"));
    assert_eq!(
        view(None, DownloadStatus::Failed("GET boom".to_owned())).error_line(),
        Some("GET boom")
    );
    assert_eq!(
        view(None, DownloadStatus::Failed("GET boom".to_owned())).progress_line(),
        None
    );
    assert_eq!(
        view(Some("x.mmdb"), DownloadStatus::Ready).error_line(),
        None
    );
}

/// The busy gate + the Settings button labels: `UPDATE` once installed
/// (the re-download path), `DOWNLOAD` otherwise; busy covers the whole
/// Downloading + Verifying window.
#[test]
fn busy_gate_and_settings_labels() {
    assert!(!view(None, DownloadStatus::Idle).busy());
    assert!(!view(None, DownloadStatus::Ready).busy());
    assert!(!view(None, DownloadStatus::Failed("x".to_owned())).busy());
    assert!(view(
        None,
        DownloadStatus::Downloading {
            bytes: 0,
            total: None
        }
    )
    .busy());
    assert!(view(None, DownloadStatus::Verifying).busy());
    assert_eq!(
        view(None, DownloadStatus::Idle).settings_button_label(),
        "DOWNLOAD"
    );
    assert_eq!(
        view(Some("dbip-country-lite.mmdb"), DownloadStatus::Idle).settings_button_label(),
        "UPDATE"
    );
    // A failed run keeps the trigger available (retry).
    assert_eq!(
        view(None, DownloadStatus::Failed("x".to_owned())).settings_button_label(),
        "DOWNLOAD"
    );
}

// ── Lens stack layout ──────────────────────────────────────────────────────

/// The stack stays inside the body and centers the button; the progress
/// bar exists only while streaming with an announced total.
#[test]
fn lens_stack_fits_and_centers() {
    let ctx = layout_ctx();
    let body = Rect::from_min_size(Pos2::ZERO, egui::vec2(700.0, 420.0));
    let idle = view(None, DownloadStatus::Idle);
    let stack = geo_install::lens_stack(&ctx, body, &idle);
    assert!(body.contains_rect(stack.button), "the button stays inside");
    assert!(
        (stack.button.center().x - body.center().x).abs() < 0.5,
        "the button centers on the body"
    );
    assert!(stack.bar.is_none() && stack.progress.is_none() && stack.error.is_none());
    // Idle stack is the shortest: headline + button + caption.
    let idle_h = stack.caption.y - stack.headline.y;

    let streaming = view(
        None,
        DownloadStatus::Downloading {
            bytes: 1,
            total: Some(4),
        },
    );
    let sstack = geo_install::lens_stack(&ctx, body, &streaming);
    assert!(sstack.bar.is_some(), "a known total draws the bar");
    assert!(sstack.progress.is_some());
    assert!(
        sstack.caption.y - sstack.headline.y >= idle_h,
        "the status rows only add height"
    );

    let failed = view(None, DownloadStatus::Failed("boom".to_owned()));
    let fstack = geo_install::lens_stack(&ctx, body, &failed);
    assert!(fstack.error.is_some() && fstack.progress.is_none() && fstack.bar.is_none());
    assert!(body.contains_rect(fstack.button));
}

// ── Lens button interaction ────────────────────────────────────────────────

/// The click contract: a primary click on the button routes
/// [`GeoAction::Download`]; a click elsewhere in the body routes nothing;
/// a busy button routes nothing (no click area is allocated).
#[test]
fn lens_button_click_routes_the_download_action() {
    let ctx = layout_ctx();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(700.0, 420.0));
    let idle = view(None, DownloadStatus::Idle);
    let button = geo_install::lens_stack(&ctx, rect, &idle).button;

    let action = lens_click(rect, button.center(), &idle);
    assert_eq!(action, Some(GeoAction::Download), "the button click fires");
    let elsewhere = lens_click(rect, Pos2::new(rect.min.x + 20.0, rect.max.y - 20.0), &idle);
    assert_eq!(elsewhere, None, "a stray click fires nothing");

    let busy = view(
        None,
        DownloadStatus::Downloading {
            bytes: 1,
            total: Some(4),
        },
    );
    let busy_click = lens_click(rect, button.center(), &busy);
    assert_eq!(busy_click, None, "a busy button never routes");
}

/// The enabled button reports the pointing-hand cursor on hover.
#[test]
fn lens_button_reports_pointing_hand() {
    let ctx = layout_ctx();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(700.0, 420.0));
    let idle = view(None, DownloadStatus::Idle);
    let button = geo_install::lens_stack(&ctx, rect, &idle).button;
    let icon = testutil::cursor_icon_at(rect, button.center(), |ui| {
        geo_install::paint_lens_offline(ui, rect, &idle);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}

/// PA10 test seam: the two-pass click frame over [`paint_lens_offline`]
/// (the `testutil::click_at` contract; the action travels back captured).
fn lens_click(rect: Rect, pos: Pos2, view: &GeoDbView) -> Option<GeoAction> {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let input = || egui::RawInput {
        screen_rect: Some(rect),
        events: vec![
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
        ],
        ..Default::default()
    };
    let mut action: Option<GeoAction> = None;
    let mut run = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("geo_lens_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            action = geo_install::paint_lens_offline(&mut child, rect, view);
        });
        // Headless: no backend applies the font-atlas delta — drop it
        // intentionally (the debug-asserted contract) before `output` drops.
        output.textures_delta.clear();
    };
    run(&ctx);
    run(&ctx);
    action
}
