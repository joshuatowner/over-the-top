//! FU6 trigger-wiring contract tests: the Disk Deep-Dive `ANALYZE USAGE`
//! trigger opens the File Usage shell scoped to the mount — root label =
//! the mount point, volume label = the mounted partition's capacity from
//! the last good deep-dive frame — and the deterministic
//! [`ott_core::MockFileUsage`] walker replays the E12 §9 contract through
//! the real [`ott_core::ScanJob`] handle to a terminal `Completed`
//! (E12 §6.3 loop convention: the trigger path never waits on a real
//! walk in tests).

use super::overlays::DiskFrame;
use super::OverTheTopApp;
use crate::widgets::file_usage::ScanState;
use ott_core::{
    mock_partition_usage, DiskInventoryProvider as _, MockDiskInventory, MockFileUsage,
    MockSmartBackend, SmartBackend as _,
};

/// Assemble a direct-mode app (no poller — every frame deterministic).
fn direct_app() -> OverTheTopApp {
    let provider: super::ProviderHandle = std::sync::Arc::new(std::sync::Mutex::new(Box::new(
        ott_core::MockTelemetryProvider::new(),
    )));
    let config = ott_core::Config::default();
    let probes = super::probes::ProbeSource::direct(&config);
    OverTheTopApp::assemble(provider, None, config, probes)
}

/// Seed the last good deep-dive frame with the sda story (sda2 `/home` —
/// the DD4 join contract row); returns sda2's capacity for the volume pin.
fn seed_sda_frame(app: &mut OverTheTopApp) -> u64 {
    let disk = MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == "sda")
        .expect("mock sda");
    let usage = mock_partition_usage("sda");
    let smart = MockSmartBackend::standard()
        .smart_for("sda")
        .expect("mock sda smart");
    let sda2_bytes = disk
        .partitions
        .iter()
        .find(|p| p.name == "sda2")
        .expect("sda2 partition")
        .size_bytes;
    app.overlays.disk_frame = Some(DiskFrame { disk, smart, usage });
    sda2_bytes
}

/// Drain until the scan reaches its terminal event (the mock replay is
/// tiny; the bounded spin keeps the test scheduler-friendly, never a
/// timing assertion — the walker always terminates).
fn drain_to_terminal(app: &mut OverTheTopApp) {
    for i in 0..100_000 {
        app.drain_file_usage();
        if app
            .overlays
            .file_usage
            .as_ref()
            .expect("shell open")
            .job
            .is_none()
        {
            return;
        }
        if i % 1_000 == 0 {
            std::thread::yield_now();
        }
    }
    panic!("mock scan never reached its terminal event");
}

/// FU6: the trigger opens the shell scoped to the mount — root label =
/// the mount point, volume label = the mounted partition's capacity off
/// the deep-dive frame — and the mock replay settles into `Completed`
/// with the job handle dropped (terminal event ends the scan).
#[test]
fn file_usage_trigger_opens_scoped_to_mount() {
    let mut app = direct_app();
    let sda2_bytes = seed_sda_frame(&mut app);
    app.open_file_usage_scan(MockFileUsage, "/home");
    let overlay = app.overlays.file_usage.as_ref().expect("shell open");
    assert_eq!(overlay.state.root_label(), "/home");
    assert_eq!(
        overlay.state.volume(),
        Some(crate::format::format_binary_bytes(sda2_bytes).as_str()),
        "volume label rides the mounted partition's capacity"
    );
    // FU2: the top partition band rides the same real stats — sda2 `/home`
    // is the mock's 91 % join row (the ≥90 % critical tier).
    let info = overlay
        .state
        .partition()
        .expect("sda2 stats ride the deep-dive frame");
    assert_eq!(info.total_bytes, sda2_bytes);
    assert_eq!(
        crate::widgets::file_usage::partition::partition_pct(&info),
        Some(91)
    );
    drain_to_terminal(&mut app);
    let overlay = app.overlays.file_usage.as_ref().expect("shell open");
    assert!(overlay.job.is_none(), "terminal event ends the scan");
    assert_eq!(overlay.state.state(), &ScanState::Completed);
    assert!(overlay.state.summary().is_some());
}

/// FU6: the production entry (`open_file_usage`, the pool walker) opens
/// the same scoped shell — the scan is in flight (`job` stays `Some`
/// until a drain applies its terminal event); dropping the app cancels
/// the worker via the job handle's RAII cancel (E12 §5.4).
#[test]
fn open_file_usage_launches_the_production_walker() {
    let mut app = direct_app();
    seed_sda_frame(&mut app);
    app.open_file_usage("/home");
    let overlay = app.overlays.file_usage.as_ref().expect("shell open");
    assert_eq!(overlay.state.root_label(), "/home");
    assert!(overlay.job.is_some(), "scan in flight until drained");
    // App drop → overlay drop → ScanJob RAII cancel: no worker leaks.
}

/// FU6/E14 per-field honesty: with no deep-dive frame the volume stays
/// unknown — the stats denominator degrades to `—`, never blocks.
#[test]
fn file_usage_volume_degrades_without_a_disk_frame() {
    let mut app = direct_app();
    app.open_file_usage_scan(MockFileUsage, "/");
    let overlay = app.overlays.file_usage.as_ref().expect("shell open");
    assert_eq!(overlay.state.root_label(), "/");
    assert_eq!(overlay.state.volume(), None);
    assert!(
        overlay.state.partition().is_none(),
        "band hides, never guesses"
    );
}

/// FU6/E14 single-instance rule: re-triggering swaps the shell content in
/// place — one overlay, the new mount, the old instance's job dropped
/// (RAII cancel) with its handle.
#[test]
fn retrigger_swaps_the_instance_in_place() {
    let mut app = direct_app();
    seed_sda_frame(&mut app);
    app.open_file_usage("/home");
    app.open_file_usage("/boot/efi");
    let overlay = app.overlays.file_usage.as_ref().expect("shell open");
    assert_eq!(overlay.state.root_label(), "/boot/efi");
    assert!(
        overlay.job.is_some(),
        "the swapped-in instance carries its own scan job"
    );
}
