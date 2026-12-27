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

/// T1 regression: with the provider mutex held during assembly (the live
/// constructor's poller-thread contention), `assemble`'s `try_lock` re-probe
/// reads `false` — the boot-probed flags must be restored so a battery-
/// bearing laptop keeps its band instead of collapsing to the desktop state.
#[test]
fn locked_provider_during_assembly_keeps_battery_enabled() {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
        MockTelemetryProvider::new().with_battery(MockBatteryProvider::discharging()),
    )));
    // Boot probe before anything can hold the lock — the authoritative read.
    let gpu_enabled = panels::provider_gpu_available(&provider);
    let battery_enabled = panels::provider_battery_available(&provider);
    assert!(battery_enabled, "boot probe sees the mock battery");
    // Simulate the poller holding the provider mutex through assembly.
    let _held = provider.lock().unwrap();
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider.clone(), None, config, probes);
    // The contended re-probe reads absent — the exact bug mechanism.
    assert!(
        !app.battery_enabled,
        "busy provider try_lock probe reads false"
    );
    // The live constructor restores the boot-probed values (T1 fix).
    app.restore_boot_probes(gpu_enabled, battery_enabled);
    assert!(app.battery_enabled, "restored boot probe keeps the band on");
}
