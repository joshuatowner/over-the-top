//! T3 dotflow vertical-space target group: the production dashboard at the
//! four review aspect ratios — standard (1440×900), ultra-wide (2560×733),
//! compact (1280×720) and portrait (900×1440) — over the deterministic
//! pre-seeded mock provider. The before/after shots for the network dotflow
//! lane-height fix (v0.13.2 polish loop T3); every target shares the one
//! warm-up frame plan, the harness owns the canvas size.

use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;

use super::PreviewApp;

/// T3: warm-up → one settle frame. The pre-seed run fills the CPU history
/// ring while every direct-mode frame keeps pushing network samples, so the
/// dotflow columns land dense across the full lane width before the export.
pub(super) fn run_t3_dashboard(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}
