use super::panels::provider_gpu_available;
use super::*;
use crate::anim::HEADLESS_TICK_MS;
use crate::widgets::net_status::BadgeOutcome;
use ott_core::TelemetryProvider as _;

/// Assemble a live-mode app around a detached (threadless) poller backed by
/// pre-built shared logs. Returns `(app, cpu_log, net_log)`; pushing a
/// [`Timed`] sample into a log simulates one background poll landing, which
/// the next `take_frame_snapshot()` drains.
pub(super) fn live_app() -> (
    OverTheTopApp,
    SharedLog<ott_core::SystemSnapshot>,
    SharedLog<ott_core::NetworkSnapshot>,
) {
    let cpu_log: SharedLog<ott_core::SystemSnapshot> = Arc::new(Mutex::new(SampleLog::new(
        ott_core::DEFAULT_HISTORY_SAMPLES,
    )));
    let net_log: SharedLog<ott_core::NetworkSnapshot> =
        Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let poller = TelemetryPoller::detached(cpu_log.clone(), net_log.clone());
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    (
        OverTheTopApp::assemble(provider, Some(poller), config, probes),
        cpu_log,
        net_log,
    )
}

/// Push one timestamped sample into a shared log the way the background
/// poller thread would (test injection helper).
pub(super) fn record<T>(log: &SharedLog<T>, at_ms: u64, value: T) {
    log.lock()
        .expect("lock sample log")
        .push(Timed { at_ms, value });
}

/// T6 contract: 10 consecutive UI frames with no new poll must NOT push
/// duplicate history entries — only genuine arrivals advance the rings.
#[test]
fn frames_without_new_polls_do_not_duplicate_history() {
    let (mut app, cpu_log, _net_log) = live_app();
    let mut mock = ott_core::MockTelemetryProvider::new();

    // Frame 1: one snapshot arrives → each ring advances exactly once.
    record(&cpu_log, 0, mock.sample());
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
    record(&cpu_log, 1_000, mock.sample());
    let second = app.take_frame_snapshot();
    assert_ne!(second, first, "mock frames must differ");
    assert_eq!(app.cpu_history.sample_count(), 2);
}

/// Before the first poll lands, live mode renders a zeroed snapshot
/// without pushing anything into history.
#[test]
fn live_mode_before_first_poll_renders_zeroed() {
    let (mut app, _cpu_log, _net_log) = live_app();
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
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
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
    let cpu_log: SharedLog<ott_core::SystemSnapshot> = Arc::new(Mutex::new(SampleLog::new(
        ott_core::DEFAULT_HISTORY_SAMPLES,
    )));
    let net_log: SharedLog<ott_core::NetworkSnapshot> =
        Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(
        provider.clone(),
        Some(TelemetryPoller::detached(cpu_log.clone(), net_log)),
        config,
        probes,
    );

    // Simulate the poller thread holding the provider lock. The F2 drain
    // reads the shared logs (not the provider), so the frame must not block.
    let held = provider.lock().expect("lock provider");
    let snapshot = app.take_frame_snapshot(); // must not block/deadlock
    assert_eq!(snapshot, ott_core::SystemSnapshot::zeroed());
    drop(held);

    // Sanity: once a sample lands in the log it is still used.
    let mut mock = ott_core::MockTelemetryProvider::new();
    record(&cpu_log, 0, mock.sample());
    let snapshot = app.take_frame_snapshot();
    assert_ne!(snapshot, ott_core::SystemSnapshot::zeroed());
}

/// The demo repaint timer is armed from the configured poll interval,
/// clamped to the T1 200ms safety floor (a hand-set sub-floor value can
/// never turn the repaint cadence into a busy loop).
#[test]
fn demo_repaint_interval_follows_config() {
    let config = ott_core::Config {
        poll_interval_ms: 800,
        ..ott_core::Config::default()
    };
    assert_eq!(poll_interval(&config), Duration::from_millis(800));

    // Sub-floor values clamp UP to the 200ms floor (T1).
    let fast = ott_core::Config {
        poll_interval_ms: 100,
        ..ott_core::Config::default()
    };
    assert_eq!(
        poll_interval(&fast),
        Duration::from_millis(ott_core::MIN_POLL_INTERVAL_MS)
    );
    // A 0ms interval would busy-loop; it clamps to the same floor.
    let zero = ott_core::Config {
        poll_interval_ms: 0,
        ..ott_core::Config::default()
    };
    assert_eq!(
        poll_interval(&zero),
        Duration::from_millis(ott_core::MIN_POLL_INTERVAL_MS)
    );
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
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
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
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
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
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
    app.take_frame_snapshot();
    assert_eq!(app.net_status.ping().value(), "12");
    assert_eq!(app.net_status.ping().outcome(), BadgeOutcome::Ok);
    assert_eq!(app.net_status.web().value(), "48");
}

/// T20: a pushed sample starts the 5s fade + 250ms ease, so live mode
/// reports "animating" right after an arrival (and gates repaints on it);
/// a fresh app with no pushes animates nothing.
#[test]
fn live_mode_gates_repaints_on_active_animations() {
    let (mut app, cpu_log, _net_log) = live_app();
    let now = app.anim_now_ms();
    assert!(!app.cpu_anims.animating(now), "fresh app: nothing moves");
    let mut mock = ott_core::MockTelemetryProvider::new();
    record(&cpu_log, now, mock.sample());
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
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
    app.take_frame_snapshot();
    let labels: Vec<&str> = app
        .disk_partitions
        .iter()
        .map(|p| p.label.as_str())
        .collect();
    assert_eq!(labels, ["sdb2", "nvme0n1p6"]);
}

/// T34: GPU visibility follows the runtime provider probe only — the default
/// mock reports a GPU (auto-on), while the `without_gpu` seam collapses the
/// strip cleanly (no sampling, widget snapshot stays `None`).
#[test]
fn gpu_visibility_follows_the_provider_probe() {
    let on: ProviderHandle = Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let off: ProviderHandle = Arc::new(Mutex::new(Box::new(
        ott_core::MockTelemetryProvider::without_gpu(),
    )));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut on_app = OverTheTopApp::assemble(on, None, config.clone(), probes);
    let probes = probes::ProbeSource::direct(&config);
    let mut off_app = OverTheTopApp::assemble(off, None, config, probes);

    assert!(on_app.gpu_enabled, "present GPU must auto-show the strip");
    assert!(!off_app.gpu_enabled, "absent GPU must collapse the strip");

    for _ in 0..5 {
        on_app.take_frame_snapshot();
        off_app.take_frame_snapshot();
    }
    assert!(on_app.gpu_snapshot.is_some(), "GPU-on samples the strip");
    assert!(off_app.gpu_snapshot.is_none(), "GPU-off never samples");
}

/// T34: with a GPU-present provider the strip is auto-on, so the first frame
/// seeds the GPU snapshot (the cadence fires immediately) and the calm 4s
/// cadence pins it between fires — the mock wave keeps advancing, the widget
/// sample does not.
#[test]
fn gpu_snapshot_seeds_on_first_frame_then_pins_to_cadence() {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(provider, None, config, probes);
    assert!(app.gpu_enabled, "the mock GPU auto-shows the strip");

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

/// F2: several poll intervals elapse with **zero** `update()` calls (window
/// unfocused / minimized / occluded). The background poller keeps recording
/// timestamped samples; the first frame after the wake drains them all in
/// order — no lost history, and the bounded logs guarantee a catch-up that is
/// never a huge burst stall.
#[test]
fn frozen_ui_catches_up_in_order_without_losing_history() {
    const POLLS: usize = 5;
    let (mut app, cpu_log, _net_log) = live_app();
    let mut mock = ott_core::MockTelemetryProvider::new();

    // Simulate POLLS poll intervals landing with zero update() calls: the
    // background thread stamps each sample with its real arrival time.
    let mut expected = Vec::new();
    for i in 0..POLLS {
        let snapshot = mock.sample();
        expected.push(snapshot.cpu.overall);
        record(&cpu_log, i as u64 * 1_000, snapshot);
    }
    assert_eq!(
        app.cpu_history.sample_count(),
        0,
        "no history until the UI drains the log"
    );

    // One drain after the wake must preserve every elapsed sample, in order.
    let drain_start = Instant::now();
    app.take_frame_snapshot();
    let drain_elapsed = drain_start.elapsed();

    assert_eq!(
        app.cpu_history.sample_count(),
        POLLS,
        "no lost history across the frozen stretch"
    );
    let samples = app.cpu_history.samples();
    for (i, &want) in expected.iter().enumerate() {
        assert!(
            (samples[i] - want).abs() < 1e-6,
            "sample {i} out of order: got {}, want {want}",
            samples[i]
        );
    }
    // The catch-up is bounded work: draining 5 samples is microseconds, never
    // a burst stall (the log capacity caps the backlog).
    assert!(
        drain_elapsed < Duration::from_millis(500),
        "catch-up drain stalled: {drain_elapsed:?}"
    );
}

/// F2: a catch-up drain is bounded — even a backlog larger than the log
/// capacity drains at most `capacity` samples (the ring the history would
/// have kept anyway), so a long frozen stretch can never burst-stall the UI.
#[test]
fn catch_up_drain_is_bounded_by_log_capacity() {
    let (mut app, cpu_log, _net_log) = live_app();
    let mut mock = ott_core::MockTelemetryProvider::new();
    // O3: the CPU log capacity follows `history_samples` (default 100), so a
    // frozen-UI backlog drains at most one full ring.
    let capacity = ott_core::DEFAULT_HISTORY_SAMPLES;
    for i in 0..(capacity * 3) {
        record(&cpu_log, i as u64, mock.sample());
    }
    app.take_frame_snapshot();
    assert_eq!(
        app.cpu_history.sample_count(),
        capacity,
        "drain is capped at the ring capacity, never unbounded"
    );
}

/// F2: network samples recorded by the background poller drain into the
/// dotflow state too — `NetworkState` pushes do not stall on a frozen UI.
#[test]
fn network_samples_drain_into_dotflow_on_wake() {
    let (mut app, _cpu_log, net_log) = live_app();
    let mut mock = ott_core::MockTelemetryProvider::new();
    for i in 0..3 {
        if let Some(net) = mock.sample_network() {
            record(&net_log, i as u64 * 2_000, net);
        }
    }
    assert!(
        app.network.lane_values(true).is_empty(),
        "no dotflow columns before the drain"
    );
    app.take_frame_snapshot();
    assert_eq!(
        app.network.lane_values(true).len(),
        3,
        "every elapsed network sample reaches the dotflow"
    );
}

/// NC5/Q1: the App plumbing pin — `take_frame_snapshot`'s `poll_home_ip`
/// pushes the locator's settled answer into the shared surface state, so
/// every lens's `home_geo()` rides the resolved city (the injected probe
/// seam keeps it hermetic; live runs ride the real ipify fetch).
#[test]
fn app_plumbs_resolved_home_locator_into_home_geo() {
    let (mut app, _cpu, _net) = live_app();
    app.home_ip =
        ott_core::geoip::HomeLocator::with_probe(Arc::new(|| Some((52.52f32, 13.405f32))));
    app.home_ip.start();
    app.home_ip.join();
    app.take_frame_snapshot();
    assert_eq!(app.global_net.home_geo(), (52.52, 13.405));
}
