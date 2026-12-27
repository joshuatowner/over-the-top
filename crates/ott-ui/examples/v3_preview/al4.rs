//! AL4 alerts-bar target group split out of `main` for the workspace line
//! budget: the production dashboard with the refined top bar ON, seeded
//! with the E19 §12 mock story (one crit-firing disk, one cooldown ping,
//! one dormant global rule) over the pre-seeded mock provider.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::alerts::{AlertEngine, Metric, MetricSnapshot, MetricValue};
use ott_core::mock_provider::PRESEED_SAMPLES;
use ott_core::MockTelemetryProvider;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use super::PreviewApp;

/// The §12 overlay: the disk rule flips to crit with an instant hold (the
/// red path), the ping rule gets an instant hold (fire→resolve in two
/// synthetic ticks), and the bundled battery rule (SA5) takes the overlay's
/// 20 % threshold by id — with no battery sample on a desktop it reads
/// `Unavailable` and paints the dormant pill.
const USER_OVERLAY: &str = r#"
[[rule]]
id = "disk_usage_high"
severity = "crit"
for_seconds = 0.0

[[rule]]
id = "network_down"
for_seconds = 0.0

[[rule]]
id = "battery_low"
metric = "battery_soc_pct"
op = "<="
threshold = 20.0
severity = "warn"
"#;

/// AL4 target: the production dashboard with the bar gate seeded on (the
/// config default is off — the snapshot suite stays untouched) over the
/// pre-seeded mock provider.
pub(super) fn build_alerts_bar_on(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(MockTelemetryProvider::preseeded())));
    let config = ott_core::Config {
        alerts_bar_enabled: true,
        ..ott_core::Config::default()
    };
    PreviewApp::Production(Box::new(OverTheTopApp::with_direct_provider_config(
        cc, provider, config,
    )))
}

/// AL4 target: warm-up, then seed the §12 story through synthetic clock
/// offsets (headless frames step in milliseconds — real time would never
/// reach the 5s boot warmup), then one settle frame: the live mock
/// (`sdb2` 93.9% ≥ 90%) keeps the crit instance firing while the bar
/// paints the firing / cooldown / dormant pills over clean borderless
/// panels.
pub(super) fn run_alerts_bar_on(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    if let PreviewApp::Production(app) = harness.state_mut() {
        app.seed_alerts_preview(seed_engine());
    }
    harness.step();
}

/// AL6 target: the bar-OFF baseline — the plain production dashboard on the
/// default config (`alerts_bar_enabled: false`): the untouched bar-free
/// skeleton with the exact 0px reservation (the P0.2 contract) and only the
/// dim `ALERTS 0 · ALT+A` corner reopen chip. The 5s engine warmup keeps
/// every default rule dormant through the headless fill, so the count reads
/// an honest 0.
pub(super) fn run_alerts_bar_off(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}

/// AL5 target: the bar ON + the §12 story seeded, then the count-chip
/// click expands the alerts drawer (the same pointer events the e2e
/// snapshot test delivers — the drawer renders over the dashboard with
/// the firing crit card, the cooldown/dormant rows, the history ring and
/// the quick-rules ledger).
pub(super) fn run_alerts_bar_expanded(harness: &mut Harness<'_, PreviewApp>) {
    run_alerts_bar_on(harness);
    // The drawer opens through the real trigger: the bar's count chip.
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let chip = ott_ui::widgets::alerts_bar::count_chip_rect(
        &ctx,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0)),
    );
    let pos = chip.center();
    harness.hover_at(pos);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
    harness.step();
    // Park the pointer off-canvas: the harness draws the pointer in the
    // screenshot, and the deliverable stays cursor-free like the r2 ref.
    harness.hover_at(egui::pos2(2000.0, 2000.0));
    harness.step();
}

/// The §12 engine pre-ticked past the boot warmup: the crit disk fires on
/// the first synthetic tick, the ping rule fires on a down probe and
/// resolves on the next up probe (its 300s suppression window stays open
/// for the render). `pub(super)`: the FI1 final-render targets reuse it.
pub(super) fn seed_engine() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(USER_OVERLAY));
    let t0 = Instant::now() + Duration::from_secs(120);
    let mut hot = MetricSnapshot::new();
    hot.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(93.9));
    hot.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(false));
    engine.tick(&hot, t0);
    let mut cool = MetricSnapshot::new();
    cool.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(93.9));
    cool.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    engine.tick(&cool, t0 + Duration::from_secs(1));
    engine
}
