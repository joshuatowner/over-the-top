//! SI3 target group split out of `main` for the workspace line budget:
//! the real production app with the System Info shell opened through the
//! real `i` binding (the P0.3 smoke shot under its verification name), and
//! the standalone Alt 3 compact spec sheet at the Round 2 reference's exact
//! 640×580 geometry.
use eframe::egui;
use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;

use super::PreviewApp;

/// SI3 target: the **real** app — pre-seeded warm-up, then the real `i`
/// binding opens the System Info detail shell over the standard 1440×900
/// var_c dashboard (the P0.3 smoke shot under its verification name).
pub(super) fn run_sysinfo_modal(harness: &mut Harness<'_, PreviewApp>) {
    // Same fill contract as the artifact snapshot tests: step until the CPU
    // history ring holds the full pre-seed run.
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    // `key_press` queues key-down + key-up and `step()` runs one frame per
    // queued event: the shell opens on the first frame and settles with the
    // key released on the second.
    harness.key_press(egui::Key::I);
    harness.step();
    // One final event-free frame: the shell's per-frame snapshot re-sample
    // (deterministic mock) lands here, ready for `render()`.
    harness.step();
}

/// The standalone Alt 3 sheet on the deterministic mock snapshot (theme
/// installed so the Exo faces resolve offscreen, like every other surface).
pub(super) fn build_sysinfo_alt3(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::SysinfoAlt3(Box::new(
        ott_core::MockTelemetryProvider::new().system_info(),
    ))
}

/// SI3: the Alt 3 sheet standalone — a BG canvas with the widget inset by
/// the modal's 20px side pad (the Round 2 reference's column geometry),
/// full height so the identity band and the footer/note bands pin to the
/// canvas edges exactly like the 640×580 reference.
pub(super) fn paint_sysinfo_alt3(ui: &mut egui::Ui, snap: &ott_core::SystemInfoSnapshot) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    let rect = egui::Rect::from_min_max(
        egui::pos2(screen.min.x + 20.0, screen.min.y),
        egui::pos2(screen.max.x - 20.0, screen.max.y),
    );
    ott_ui::widgets::sysinfo::render_sysinfo(ui, rect, snap);
}

/// SI3 target: the standalone sheet is painter-only and deterministic — one
/// frame paints the mock snapshot, ready for `render()`.
pub(super) fn run_sysinfo_alt3(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// W3 target: the real app at 1280×760 with the System Info shell open —
/// the Var C refined surface (centered neofetch hero card over the grouped
/// spec grid) in its initial, unscrolled state.
pub(super) fn run_w3_sysinfo_varc_initial(harness: &mut Harness<'_, PreviewApp>) {
    run_sysinfo_modal(harness);
}

/// W3 target: the same shell wheel-scrolled to the bottom — the hero card
/// scrolls away with the content while the footer/note bands stay pinned.
pub(super) fn run_w3_sysinfo_varc_scrolled(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.key_press(egui::Key::I);
    harness.step();
    harness.step();
    // Pointer rides the scroll body; egui routes the delta to the viewport
    // under the pointer. Negative delta scrolls content down (reveals tail).
    harness.hover_at(egui::Pos2::new(640.0, 400.0));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -6000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..120 {
        harness.step();
    }
}
