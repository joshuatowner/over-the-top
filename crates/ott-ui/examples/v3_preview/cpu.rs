//! PA8: zoomed CPU dial target — the widget painted standalone on a 640×640
//! BG canvas (dial center = canvas center), so the speed label's anchoring
//! can be measured 1:1 against the ring radii at a scale where a few pixels
//! of optical offset are plainly visible.

use eframe::egui;
use egui_kittest::Harness;
use ott_core::{mock_provider::PRESEED_SAMPLES, MockTelemetryProvider};
use ott_ui::widgets::cpu::{CpuAnims, CpuHistory, CpuPaint};

use super::PreviewApp;

/// Frozen 1 Hz virtual clock for the zoom shot (the headless tick grammar).
const POLL_MS: u64 = 1000;

/// The dial's frozen inputs: newest snapshot + warmed history/anims + the
/// animation clock they are evaluated at.
pub(super) struct DialState {
    pub snapshot: ott_core::CpuSnapshot,
    pub history: CpuHistory,
    pub anims: CpuAnims,
    pub now_ms: u64,
}

/// PA8 target: the deterministic mock cadence warmed to a full ring — the
/// production warm-up contract (slot-before-push, one `on_push` per sample).
pub(super) fn build_cpu_dial(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut provider = MockTelemetryProvider::new();
    let mut history = CpuHistory::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES);
    let mut anims = CpuAnims::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES);
    let mut snapshot = provider.next_snapshot().cpu;
    for i in 0..PRESEED_SAMPLES {
        let write_slot = history.next_slot();
        history.push(snapshot.overall, snapshot.temp);
        anims.on_push(write_slot, &snapshot, i as u64 * POLL_MS);
        snapshot = provider.next_snapshot().cpu;
    }
    PreviewApp::CpuDial(Box::new(DialState {
        snapshot,
        history,
        anims,
        now_ms: PRESEED_SAMPLES as u64 * POLL_MS,
    }))
}

/// PA8: the standalone dial — BG canvas, widget over the whole screen (the
/// §4.2 content inset centers the dial on the canvas center).
pub(super) fn paint_cpu_dial(ui: &mut egui::Ui, state: &DialState) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    ott_ui::widgets::cpu::paint(CpuPaint {
        ctx: ui.ctx(),
        painter: ui.painter(),
        rect: screen,
        snapshot: &state.snapshot,
        history: &state.history,
        anims: &state.anims,
        now_ms: state.now_ms,
    });
}

/// PA8 target: painter-only and deterministic — one frame, ready.
pub(super) fn run_cpu_dial(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}
