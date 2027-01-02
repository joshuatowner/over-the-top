//! T9 alerts target group (split out of `main` for the workspace line
//! budget): the production dashboard with the unified title bar ON, seeded
//! with the E19 §12 mock story (one crit-firing disk, one cooldown ping,
//! one dormant global rule) over the pre-seeded mock provider — the bar's
//! alert states (quiet / firing / drawer-open) at both anchor sizes.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::alerts::{AlertEngine, Metric, MetricSnapshot, MetricValue};
use ott_core::mock_provider::PRESEED_SAMPLES;
use ott_core::MockTelemetryProvider;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use super::PreviewApp;

/// The §12 overlay: the disk rule gets an instant hold (the red path), the
/// ping rule gets an instant hold (fire→resolve in two synthetic ticks),
/// and the bundled battery rule (SA5) takes the overlay's 20 % threshold by
/// id — with no battery sample on a desktop it reads `Unavailable` and
/// paints the dormant row.
///
/// W5: uses `disk_usage_critical` (the only disk-usage rule after removing
/// the noisy 90% warn) as the firing fixture.
const USER_OVERLAY: &str = r#"
[[rule]]
id = "disk_usage_critical"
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

[[rule]]
id = "disk_visual"
metric = "disk_used_pct"
op = ">="
threshold = 90.0
severity = "crit"
for_seconds = 0.0
"#;

/// T9 target builder: the production dashboard with the title-bar chrome
/// gate seeded on (the config default is off — the snapshot suite stays
/// untouched) over the pre-seeded mock provider.
pub(super) fn build_title_bar_on(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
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

/// T9: the calm runner — warm-up + one settle frame with **no** seeded
/// engine: the 5s boot warmup keeps every default rule dormant, so the rail
/// reads an honest dim `0` (the quiet state).
pub(super) fn run_t9_calm(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}

/// T9: the warn seed — one warn firing and no crit. W1b: the bar's alert
/// state is count-driven (any visible instance fires the red group), so
/// this seed exercises the firing grammar with a warn-severity instance —
/// the severity ladder lives in the drawer now. The firing rides the disk
/// metric (the live mock keeps `sdb2` hot across the settle frame — a
/// ping-based seed would resolve away on the headless probe's
/// Unavailable/Up reading).
///
/// W5: overlays `disk_usage_critical` to warn severity for testing the
/// warn-state grammar (the only disk-usage rule after removing disk_usage_high).
pub(super) fn seed_engine_warn() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"disk_usage_critical\"\nseverity = \"warn\"\nfor_seconds = 0.0\n",
    ));
    let t0 = Instant::now() + Duration::from_secs(120);
    let mut hot = MetricSnapshot::new();
    hot.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(99.0));
    engine.tick(&hot, t0);
    engine
}

/// T9: the warn runner — the warm-up, then the warn-only seed and one
/// settle frame (the firing red triangle group over clean borderless
/// panels).
pub(super) fn run_t9_warn(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    if let PreviewApp::Production(app) = harness.state_mut() {
        app.seed_alerts_preview(seed_engine_warn());
    }
    harness.step();
}

/// T9: the critical runner — warm-up, then seed the §12 story through
/// synthetic clock offsets (headless frames step in milliseconds — real
/// time would never reach the 5s boot warmup), then one settle frame: the
/// live mock (`sdb2` 99% ≥ 98%) keeps the crit instance firing while the
/// rail paints the firing red triangle group over clean borderless panels.
pub(super) fn run_t9_crit(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    if let PreviewApp::Production(app) = harness.state_mut() {
        app.seed_alerts_preview(seed_engine());
    }
    harness.step();
}

/// T9: the drawer-open runner at an explicit canvas width — the alert
/// group click rides the real trigger (the rail's borderless triangle +
/// count), so the dropdown renders exactly as a user click would at both
/// anchor sizes.
fn run_t9_drawer_at(harness: &mut Harness<'_, PreviewApp>, width: f32) {
    run_t9_crit(harness);
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let chip = ott_ui::widgets::header::alerts_rect(
        &ctx,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0)),
        1,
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

/// T9: the drawer-open runner at the 1440×900 anchor.
pub(super) fn run_t9_drawer_1440(harness: &mut Harness<'_, PreviewApp>) {
    run_t9_drawer_at(harness, 1440.0);
}

/// T9: the drawer-open runner at the 2560×733 HDMI-1 anchor.
pub(super) fn run_t9_drawer_2560(harness: &mut Harness<'_, PreviewApp>) {
    run_t9_drawer_at(harness, 2560.0);
}

/// The hostname-title target: the production dashboard with the bar ON and
/// the SysInfo shell opened through the real title click (the left title's
/// interaction — the same seam as the `i` binding). The title rect is the
/// shared pure layout; the mock identity's halves are `ott` / `ott-demo`.
pub(super) fn run_titlebar_hostname_sysinfo(harness: &mut Harness<'_, PreviewApp>) {
    run_t9_calm(harness);
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let title = ott_ui::widgets::header::title_rect(
        &ctx,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0)),
        "ott",
        "ott-demo",
    );
    let pos = title.center();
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
    // screenshot, and the deliverable stays cursor-free like the t9 shots.
    harness.hover_at(egui::pos2(2000.0, 2000.0));
    harness.step();
}

/// The §12 engine pre-ticked past the boot warmup: the crit disk fires on
/// the first synthetic tick, the ping rule fires on a down probe and
/// resolves on the next up probe (its 300s suppression window stays open
/// for the render). `pub(super)`: the FI1 final-render targets reuse it.
///
/// W5: disk usage raised to 99% to fire the 98% disk_usage_critical rule.
pub(super) fn seed_engine() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(USER_OVERLAY));
    let t0 = Instant::now() + Duration::from_secs(120);
    let mut hot = MetricSnapshot::new();
    hot.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(99.0));
    hot.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(false));
    engine.tick(&hot, t0);
    let mut cool = MetricSnapshot::new();
    cool.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(99.0));
    cool.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    engine.tick(&cool, t0 + Duration::from_secs(1));
    engine
}
