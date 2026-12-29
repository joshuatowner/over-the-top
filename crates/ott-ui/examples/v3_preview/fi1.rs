//! FI1 release-verification target group: the fully integrated V3 dashboard
//! at the two VLM spot-check resolutions — the battery band ON over the E06
//! mock discharge story (the BA5 rich fixture history) **and** the title bar
//! chrome ON over the E19 §12 firing story (the T9 seeded engine), sharing
//! the one pre-seeded mock provider. The embedded lens seats only where the
//! bottom band clears both lane floors (the documented BA5/GN6 cramp rule);
//! every other surface — rail chip, battery horizon, var_c regimes — renders
//! in its final integrated state.
use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use ott_core::mock_provider::PRESEED_SAMPLES;
use ott_core::{BatteryProvider, MockBatteryProvider, MockTelemetryProvider};
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use super::PreviewApp;

/// FI1 target: the production dashboard at the fully integrated gate state —
/// the battery-bearing mock provider (the boot probe seats the band) plus
/// the alerts bar gate seeded on (the config default is off — the snapshot
/// suite stays untouched). Both spot-check sizes share this one builder; the
/// harness owns the canvas size.
pub(super) fn build_final(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
        MockTelemetryProvider::preseeded().with_battery(MockBatteryProvider::discharging()),
    )));
    let config = ott_core::Config {
        alerts_bar_enabled: true,
        ..ott_core::Config::default()
    };
    PreviewApp::Production(Box::new(OverTheTopApp::with_direct_provider_config(
        cc, provider, config,
    )))
}

/// FI1: warm-up → seed the BA5 rich battery history + the AL4 §12 firing
/// story → one settle frame (the per-frame re-sample lands, ready for
/// `render()`). The seeded history survives the export: the 30s battery
/// re-scan and the 1s socket cadence never re-fire inside headless
/// millisecond stepping (the first-`due()` samples land during warm-up and
/// are overwritten by the seeds).
pub(super) fn run_final(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    if let PreviewApp::Production(app) = harness.state_mut() {
        let mut battery = MockBatteryProvider::discharging();
        let snapshot = battery.sample_battery().expect("mock battery seam");
        app.seed_battery_preview(
            snapshot,
            super::bat::fixture_history(super::bat::DIS_SEGMENTS),
        );
        app.seed_alerts_preview(super::al4::seed_engine());
    }
    harness.step();
}
