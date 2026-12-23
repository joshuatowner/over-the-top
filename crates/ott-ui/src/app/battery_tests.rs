//! BA5: app-level battery gate tests — the E06 §4 provider boot probe drives
//! the band visibility (`battery_enabled` → `LayoutOptions`), the calm
//! cadence commits samples into the BA2 ring, and the preview seam installs
//! deterministic state for the v3 harness.

use super::*;
use ott_core::{BatteryProvider as _, MockBatteryProvider, MockTelemetryProvider};

/// Direct-mode app around an explicit provider (no poller, deterministic).
fn direct_app(provider: MockTelemetryProvider) -> OverTheTopApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(provider)));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    OverTheTopApp::assemble(provider, None, config, probes)
}

/// E06 §4: the desktop auto-hide contract — a battery-free provider keeps
/// the band off (0px reserved gap) and a battery-bearing mock turns it on.
#[test]
fn battery_band_follows_the_provider_probe() {
    let desktop = direct_app(MockTelemetryProvider::new());
    assert!(!desktop.battery_enabled, "desktops reserve zero space");
    assert!(desktop.battery_snapshot.is_none());
    let laptop =
        direct_app(MockTelemetryProvider::new().with_battery(MockBatteryProvider::discharging()));
    assert!(laptop.battery_enabled);
}

/// The calm cadence commits one sample into the BA2 ring on the first frame
/// (the `UpdateCadence` first-call-fires contract).
#[test]
fn direct_mode_samples_battery_on_first_frame() {
    let mut app = direct_app(MockTelemetryProvider::new().with_battery(MockBatteryProvider::low()));
    app.take_frame_snapshot();
    assert_eq!(app.battery_snapshot.map(|s| s.soc_pct), Some(12));
    assert_eq!(app.battery_history.samples().len(), 1);
}

/// The preview/test seam installs a snapshot + pre-filled history and forces
/// the band visible (the v3 dashboard battery-on target drives this).
#[test]
fn seed_battery_preview_installs_snapshot_and_history() {
    let mut app = direct_app(MockTelemetryProvider::new());
    assert!(!app.battery_enabled);
    let mut mock = MockBatteryProvider::charging();
    let snap = mock.sample_battery().expect("mock battery seam");
    let mut history = ott_core::BatteryHistory::new();
    history.push(ott_core::BatteryHistorySample::from_snapshot(&snap, 1_000));
    app.seed_battery_preview(snap, history);
    assert!(app.battery_enabled);
    assert_eq!(app.battery_snapshot.map(|s| s.soc_pct), Some(78));
    assert_eq!(app.battery_history.samples().len(), 1);
}
