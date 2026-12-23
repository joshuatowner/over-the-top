//! GS2 strip-v1 verification targets: the production dashboard on the
//! **real** host provider at the standard and ultra-wide anchors (the live
//! RTX 5090 telemetry rides NVML through the real boot probe — the DF1
//! live-shot precedent: host-dependent numbers, stable frame plan), plus
//! the standalone 520×110 strip crop in its live and honest-degraded
//! (AMD-minimal: VRAM + core usage land, every GS1 sensor reads `None`)
//! flavors under the real Memory-matched tag rule.
use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;
use ott_core::SysinfoProvider;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use super::PreviewApp;

/// GS2 dashboard target: the production dashboard on the real host provider
/// — no mocks anywhere; the GPU strip renders the live NVML cells in situ.
pub(super) fn build_live_dashboard(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(SysinfoProvider::new())));
    PreviewApp::Production(Box::new(OverTheTopApp::with_direct_provider(cc, provider)))
}

/// GS2: warm-up → one settle frame. The GPU's first `due()` fires on the
/// first frame, so the live NVML snapshot lands during warm-up (the 4s
/// calm cadence never re-fires inside headless millisecond stepping).
pub(super) fn run_live_dashboard(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}

/// GS2 crop builder: the standalone strip on the **live** host sample
/// (`None` on a GPU-less host renders the honest pre-first-update state).
pub(super) fn build_gpu_strip_live(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut provider = SysinfoProvider::new();
    PreviewApp::GpuStrip(Box::new(provider.sample_gpu()))
}

/// GS2 crop builder: the honest degraded AMD-minimal fixture — the three
/// mandatory amdgpu sysfs readings land (VRAM + core usage) while every
/// GS1 sensor cell reads `None` (no hwmon sensors): the strip's worst
/// honest state, five `—` dashes over the bar strip.
pub(super) fn build_gpu_strip_degraded(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let snap = ott_core::GpuSnapshot {
        vram_used_bytes: 5_546_181_664, // ~5.16 GiB of 8 GiB (64.5%)
        vram_total_bytes: 8 * 1024 * 1024 * 1024,
        gpu_usage: 42.0,
        temperature_c: None,
        power_watts: None,
        core_clock_mhz: None,
        fan_percent: None,
    };
    PreviewApp::GpuStrip(Box::new(Some(snap)))
}

/// GS2: the crop paints in one frame, ready for `render()` (the live
/// target's numbers vary per host, but the frame plan stays a single
/// step).
pub(super) fn run_gpu_strip(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// The standalone strip crop: the BG canvas with the widget rect seated
/// 10px below the canvas top — the strip v1's exact 520×110 geometry — so
/// the shared tag rule's glyphs ride the gutter ring above the rect exactly
/// like the production dashboard (and the reference's header stays
/// unclipped). The `GPU` title + binary readout ride the real
/// `paint_top_tag_rule` (the exact panels.rs grammar).
pub(super) fn paint_gpu_strip(ui: &mut egui::Ui, snap: Option<&ott_core::GpuSnapshot>) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    let rect = egui::Rect::from_min_max(
        egui::pos2(screen.min.x, screen.min.y + 10.0),
        egui::pos2(screen.max.x, screen.max.y),
    );
    if let Some(gpu) = snap {
        let stat = ott_ui::format::format_binary_bytes(gpu.vram_used_bytes)
            + " / "
            + &ott_ui::format::format_binary_bytes(gpu.vram_total_bytes);
        ott_ui::widgets::framing::paint_top_tag_rule(ui.ctx(), ui.painter(), rect, "GPU", &stat);
    }
    ott_ui::widgets::gpu::paint(ui.ctx(), ui.painter(), rect, snap);
}
