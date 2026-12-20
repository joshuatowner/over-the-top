use std::sync::mpsc::{self, Sender};

use super::*;
use ott_core::TelemetryProvider as _;

/// Assemble a live-mode app whose poller is fed by a test-controlled
/// channel (no background thread). Returns `(app, tx)`; sending on `tx`
/// simulates one new telemetry poll landing.
fn live_app() -> (OverTheTopApp, Sender<ott_core::SystemSnapshot>) {
    let (tx, rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let poller = TelemetryPoller::from_channels(rx, Some(stop_tx));
    let probes = probes::ProbeSource::direct();
    (
        OverTheTopApp::assemble(provider, Some(poller), ott_core::Config::default(), probes),
        tx,
    )
}

/// T6 contract: 10 consecutive UI frames with no new poll must NOT push
/// duplicate history entries — only genuine arrivals advance the rings.
#[test]
fn frames_without_new_polls_do_not_duplicate_history() {
    let (mut app, tx) = live_app();
    let mut mock = ott_core::MockTelemetryProvider::new();

    // Frame 1: one snapshot arrives → each ring advances exactly once.
    tx.send(mock.sample()).expect("send");
    let first = app.take_frame_snapshot();
    assert_eq!(app.cpu_history.sample_count(), 1);

    // Frames 2..=11: plain repaints, no new poll → no duplicate pushes,
    // and the cached snapshot is redrawn unchanged.
    for _ in 0..10 {
        let redrawn = app.take_frame_snapshot();
        assert_eq!(redrawn, first, "repaints must reuse the last snapshot");
        assert_eq!(app.cpu_history.sample_count(), 1);
    }

    // A second genuine arrival pushes exactly one more sample.
    tx.send(mock.sample()).expect("send");
    let second = app.take_frame_snapshot();
    assert_ne!(second, first, "mock frames must differ");
    assert_eq!(app.cpu_history.sample_count(), 2);
}

/// Before the first poll lands, live mode renders a zeroed snapshot
/// without pushing anything into history.
#[test]
fn live_mode_before_first_poll_renders_zeroed() {
    let (mut app, _tx) = live_app();
    let snapshot = app.take_frame_snapshot();
    assert_eq!(snapshot, ott_core::SystemSnapshot::zeroed());
    assert_eq!(app.cpu_history.sample_count(), 0);
}

/// Direct mode (headless tests / `--demo`): every frame samples the
/// provider synchronously and pushes one history entry per frame.
#[test]
fn direct_mode_pushes_one_sample_per_frame() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    assert!(
        app.demo_repaint.is_none(),
        "headless mode must not auto-repaint"
    );
    for _ in 0..10 {
        app.take_frame_snapshot();
    }
    assert_eq!(app.cpu_history.sample_count(), 10);
}

/// Live mode must never lock the provider mutex on the UI thread: the
/// poller thread owns it. Holding the lock across a frame proves the
/// frame path cannot deadlock on it.
#[test]
fn live_mode_frame_does_not_lock_provider() {
    let (tx, rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider.clone(),
        Some(TelemetryPoller::from_channels(rx, Some(stop_tx))),
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );

    // Simulate the poller thread holding the provider lock.
    let held = provider.lock().expect("lock provider");
    let snapshot = app.take_frame_snapshot(); // must not block/deadlock
    assert_eq!(snapshot, ott_core::SystemSnapshot::zeroed());
    drop(held);

    // Sanity: once data arrives through the channel it is still used.
    let mut mock = ott_core::MockTelemetryProvider::new();
    tx.send(mock.sample()).expect("send");
    let snapshot = app.take_frame_snapshot();
    assert_ne!(snapshot, ott_core::SystemSnapshot::zeroed());
}

/// The demo repaint timer is armed from the configured poll interval.
#[test]
fn demo_repaint_interval_follows_config() {
    let config = ott_core::Config {
        poll_interval_ms: 250,
        ..ott_core::Config::default()
    };
    assert_eq!(poll_interval(&config), Duration::from_millis(250));

    // A 0ms interval would busy-loop; it must clamp to 1ms.
    let zero = ott_core::Config {
        poll_interval_ms: 0,
        ..ott_core::Config::default()
    };
    assert_eq!(poll_interval(&zero), Duration::from_millis(1));
}

/// T19: the memory cadence gate fires on the first call, then at most
/// once per interval (injected elapsed-ms keeps it deterministic).
#[test]
fn update_cadence_fires_first_then_on_interval() {
    let mut cadence = UpdateCadence::new(Duration::from_millis(5_000));
    assert!(cadence.due(0), "the first call must fire immediately");
    assert!(!cadence.due(1_000), "inside the interval: no refresh");
    assert!(!cadence.due(4_999));
    assert!(cadence.due(5_000), "exactly at the interval: refresh");
    assert!(!cadence.due(5_001), "re-stamped by the 5s fire");
    assert!(cadence.due(10_000));
}

/// T19: the memory widget snapshot refreshes only on the calm 5s
/// cadence — the CPU stream keeps advancing every frame while memory
/// stays pinned to the first sample.
#[test]
fn memory_refreshes_only_on_the_calm_cadence() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    assert_eq!(
        app.memory_cadence.interval(),
        Duration::from_millis(5_000),
        "default config: calm 5s memory cadence"
    );

    // Frame 1: the cadence fires → memory seeds with sample 0.
    let first = app.take_frame_snapshot();
    let seeded = app
        .memory_snapshot()
        .cloned()
        .expect("first frame seeds memory");
    assert_eq!(seeded, first.memory);

    // Frames 2..=11 (microseconds apart, far inside 5s): the mock's
    // memory moves every frame, but the widget snapshot stays pinned.
    for _ in 0..10 {
        let snapshot = app.take_frame_snapshot();
        assert_ne!(snapshot.memory, seeded, "mock memory must evolve");
        assert_eq!(
            app.memory_snapshot(),
            Some(&seeded),
            "memory must not churn between cadence fires"
        );
    }
}

/// T19: the memory cadence interval comes from the config and clamps to
/// ≥1ms like the poll interval.
#[test]
fn memory_poll_interval_follows_config_and_clamps() {
    let config = ott_core::Config {
        memory_poll_interval_ms: 7_500,
        ..ott_core::Config::default()
    };
    assert_eq!(memory_poll_interval(&config), Duration::from_millis(7_500));

    let zero = ott_core::Config {
        memory_poll_interval_ms: 0,
        ..ott_core::Config::default()
    };
    assert_eq!(memory_poll_interval(&zero), Duration::from_millis(1));
}

/// T20: non-live modes advance the frozen virtual animation clock by
/// [`HEADLESS_TICK_MS`] per pushed sample, so headless snapshots stay
/// byte-deterministic (the clock is a pure function of the push count).
#[test]
fn virtual_animation_clock_advances_per_push_outside_live_mode() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    assert_eq!(app.anim_clock_ms, 0);
    for _ in 0..5 {
        app.take_frame_snapshot();
    }
    assert_eq!(app.anim_clock_ms, 5 * HEADLESS_TICK_MS);
}

/// T28: direct mode seeds the status badges from the deterministic mock
/// probes on the first frame (both v1 cadences fire immediately).
#[test]
fn direct_mode_seeds_status_badges_on_first_frame() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    app.take_frame_snapshot();
    assert_eq!(app.net_status.ping().value(), "12");
    assert!(!app.net_status.ping().error());
    assert_eq!(app.net_status.web().value(), "48");
}

/// T20: a pushed sample starts the 5s fade + 250ms ease, so live mode
/// reports "animating" right after an arrival (and gates repaints on it);
/// a fresh app with no pushes animates nothing.
#[test]
fn live_mode_gates_repaints_on_active_animations() {
    let (mut app, tx) = live_app();
    let now = app.anim_now_ms();
    assert!(!app.cpu_anims.animating(now), "fresh app: nothing moves");
    let mut mock = ott_core::MockTelemetryProvider::new();
    tx.send(mock.sample()).expect("send");
    app.take_frame_snapshot();
    assert!(
        app.cpu_anims.animating(now),
        "a fresh sample must keep the dial animating (fade + ease windows)"
    );
}

/// T29: direct mode samples the partition list synchronously every frame,
/// so the disk widget renders the deterministic mock table immediately.
#[test]
fn direct_mode_populates_disk_partitions() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    app.take_frame_snapshot();
    let labels: Vec<&str> = app
        .disk_partitions
        .iter()
        .map(|p| p.label.as_str())
        .collect();
    assert_eq!(labels, ["sdb2", "nvme0n1p6"]);
}

/// T34: the GPU strip is off by default (config `gpu_enabled = false`), so
/// no GPU sampling ever happens and the widget snapshot stays `None`.
#[test]
fn gpu_sampling_stays_off_by_default() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider,
        None,
        ott_core::Config::default(),
        probes::ProbeSource::direct(),
    );
    assert!(
        !app.gpu_enabled,
        "config default must keep the strip hidden"
    );
    for _ in 0..5 {
        app.take_frame_snapshot();
    }
    assert!(app.gpu_snapshot.is_none());
}

/// T34: with the config toggle on, the first frame seeds the GPU snapshot
/// (the cadence fires immediately) and the calm 4s cadence pins it between
/// fires — the mock wave keeps advancing, the widget sample does not.
#[test]
fn gpu_snapshot_seeds_on_first_frame_then_pins_to_cadence() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let mut app = OverTheTopApp::assemble(
        provider.clone(),
        None,
        ott_core::Config {
            gpu_enabled: true,
            ..ott_core::Config::default()
        },
        probes::ProbeSource::direct(),
    );
    app.gpu_enabled = provider_gpu_available(&provider);

    app.take_frame_snapshot();
    let first = app
        .gpu_snapshot
        .clone()
        .expect("first frame seeds the GPU snapshot");
    assert_eq!(first.vram_total_bytes, 8 * 1024 * 1024 * 1024);
    assert!(first.vram_used_bytes <= first.vram_total_bytes);

    // Frames 2..=11 (microseconds apart, far inside the 4s cadence): the
    // mock GPU wave advances, but the widget snapshot stays pinned.
    for _ in 0..10 {
        app.take_frame_snapshot();
        assert_eq!(app.gpu_snapshot, Some(first.clone()));
    }
}

/// T34 boot probe: availability reads non-blockingly — a free provider
/// reports the mock's availability, a busy one reads as unavailable (the UI
/// thread never waits on the poller's lock; T6 never-block contract).
#[test]
fn gpu_availability_probe_never_blocks() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    assert!(provider_gpu_available(&provider), "mock GPU is available");

    let held = provider.lock().expect("lock provider");
    assert!(
        !provider_gpu_available(&provider),
        "busy lock reads unavailable"
    );
    drop(held);
    assert!(provider_gpu_available(&provider));
}

/// T34: the GPU cadence comes from config (v1 4s default) and clamps to ≥1ms.
#[test]
fn gpu_poll_interval_follows_config_and_clamps() {
    let config = ott_core::Config {
        gpu_poll_interval_ms: 2_500,
        ..ott_core::Config::default()
    };
    assert_eq!(gpu_poll_interval(&config), Duration::from_millis(2_500));
    assert_eq!(
        gpu_poll_interval(&ott_core::Config::default()),
        Duration::from_millis(4_000)
    );

    let zero = ott_core::Config {
        gpu_poll_interval_ms: 0,
        ..ott_core::Config::default()
    };
    assert_eq!(gpu_poll_interval(&zero), Duration::from_millis(1));
}
