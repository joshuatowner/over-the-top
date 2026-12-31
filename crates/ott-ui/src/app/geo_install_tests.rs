//! PA10 unit tests: the GeoIP hot-reload edge — the Ready transition
//! fires the provider reload + socket-table resample exactly once per run,
//! a busy provider keeps the edge armed, and a new Downloading run rearms
//! it (the UPDATE path). The mock provider's `reload_geo` is the trait
//! default (no-op); its deterministic 18-row socket table is the
//! observable "the reload landed" signal.

use super::*;
use ott_core::{DownloadStatus, GeoStatus};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Direct-mode app over the deterministic mock provider (the
/// `direct_mode_pushes_one_sample_per_frame` construction).
fn direct_app() -> OverTheTopApp {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    OverTheTopApp::assemble(provider, None, config, probes)
}

/// The Ready edge fires once per run: the first Ready poll reloads (the
/// mock provider's 18-row GEO LOADED table lands in the shared surface
/// state), a second Ready poll is a no-op, and a fresh Downloading status
/// rearms the edge so the next Ready fires again.
#[test]
fn geoip_ready_edge_reloads_once_per_run() {
    let mut app = direct_app();
    // Fresh app: the honest zero table (GEO-OFFLINE, zero rows).
    assert!(app.global_net.rows().is_empty());
    assert!(matches!(app.global_net.geo(), GeoStatus::Missing));

    // First Ready: the reload lands — rows + the loaded geo state.
    app.geoip_apply(DownloadStatus::Ready);
    assert!(app.geoip.reloaded, "the edge fires");
    assert_eq!(app.global_net.rows().len(), 18);
    assert!(matches!(app.global_net.geo(), GeoStatus::Loaded { .. }));

    // Second Ready: the one-shot guard holds — wipe the surface, poll
    // again, and nothing re-lands.
    app.global_net
        .refresh_sample(Vec::new(), GeoStatus::Missing, Vec::new());
    app.geoip_apply(DownloadStatus::Ready);
    assert!(
        app.global_net.rows().is_empty(),
        "the edge fires exactly once"
    );

    // A new run rearms: Downloading resets the guard, the next Ready fires.
    app.geoip_apply(DownloadStatus::Downloading {
        bytes: 0,
        total: None,
    });
    assert!(!app.geoip.reloaded, "a new run re-arms the edge");
    app.geoip_apply(DownloadStatus::Ready);
    assert_eq!(app.global_net.rows().len(), 18, "the re-armed edge fires");
}

/// A busy provider lock keeps the edge armed: the Ready poll while the
/// mutex is held reloads nothing, and the next poll (lock free) lands.
#[test]
fn geoip_ready_edge_retries_while_provider_is_busy() {
    let mut app = direct_app();
    // Clone the Arc so the guard never borrows `app` across the call.
    let handle = app.provider.clone();
    let guard = handle.lock().expect("provider lock");
    app.geoip_apply(DownloadStatus::Ready);
    assert!(
        !app.geoip.reloaded,
        "a busy provider keeps the edge armed (retry next frame)"
    );
    assert!(app.global_net.rows().is_empty());
    drop(guard);
    app.geoip_apply(DownloadStatus::Ready);
    assert!(app.geoip.reloaded, "the retry lands once the lock frees");
    assert_eq!(app.global_net.rows().len(), 18);
}

/// P7: in live mode the Ready edge routes through the poller thread —
/// the request flag fires without touching the provider mutex (the edge
/// lands even while the lock is held; the reload + resample ride the
/// poller's next calm tick, never the UI thread). The direct-mode
/// synchronous path above is what the tests pin for `--demo`/headless.
/// Q1: the locator is injected with a no-network probe first — the Ready
/// edge restarts an unresolved home probe, and this test pins the geo
/// edge, not the home lane (the restart contract has its own pin below).
#[test]
fn geoip_ready_edge_routes_through_the_poller_in_live_mode() {
    let (mut app, _cpu_log, _net_log) = super::tests::live_app();
    app.home_ip = ott_core::geoip::HomeLocator::with_probe(std::sync::Arc::new(|| None));
    // Clone the Arc so the guard never borrows `app` across the call.
    let handle = app.provider.clone();
    let guard = handle.lock().expect("provider lock");
    app.geoip_apply(DownloadStatus::Ready);
    assert!(
        app.geoip.reloaded,
        "the live edge fires without the provider lock"
    );
    assert!(
        app.global_net.rows().is_empty(),
        "the resample rides the poller thread, not this frame"
    );
    drop(guard);
}

/// Q1: the Ready edge restarts a home probe that settled `Unresolved` —
/// the fresh-machine story (the one-shot probe ran against the empty drop
/// dir, the user then installs the DB): the restarted probe finds the DB
/// on disk and the next frame's `poll_home_ip` lands the resolved home in
/// the shared surface state, with no app restart. The probe fails once,
/// then resolves; the live-mode app (detached poller) takes the edge.
#[test]
fn geoip_ready_edge_restarts_an_unresolved_home_probe() {
    let (mut app, _cpu_log, _net_log) = super::tests::live_app();
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    app.home_ip = ott_core::geoip::HomeLocator::with_probe(Arc::new(move || {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            None // the startup probe: no DB yet → Unresolved
        } else {
            Some((52.52f32, 13.405f32)) // the Ready-edge restart: DB landed
        }
    }));
    app.home_ip.start();
    app.home_ip.join();
    assert_eq!(
        app.home_ip.state(),
        ott_core::geoip::HomeIpState::Unresolved
    );
    app.take_frame_snapshot();
    let default = app.global_net.home_geo();
    // The Ready edge: the geo reload routes through the poller AND the
    // unresolved home probe restarts against the now-on-disk DB.
    app.geoip_apply(DownloadStatus::Ready);
    app.home_ip.join();
    app.take_frame_snapshot();
    assert_eq!(
        app.global_net.home_geo(),
        (52.52, 13.405),
        "the restarted probe's answer lands in the shared state"
    );
    assert_ne!(default, (52.52, 13.405), "the default rode until then");
}

/// Q1: the Ready edge never restarts a home probe that already resolved —
/// the one-shot contract holds (the ipify GET runs at most once per run
/// outside the install edge; a second install edge is a no-op anyway).
#[test]
fn geoip_ready_edge_does_not_restart_a_resolved_home_probe() {
    let (mut app, _cpu_log, _net_log) = super::tests::live_app();
    let runs = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&runs);
    app.home_ip = ott_core::geoip::HomeLocator::with_probe(Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Some((40.7f32, -74.0f32))
    }));
    app.home_ip.start();
    app.home_ip.join();
    app.geoip_apply(DownloadStatus::Ready);
    app.take_frame_snapshot();
    assert_eq!(
        runs.load(Ordering::SeqCst),
        1,
        "the resolved probe is not restarted by the edge"
    );
    assert_eq!(app.global_net.home_geo(), (40.7, -74.0));
}

/// The view mapping: the surfaces read the drop-dir truth + the polled
/// status; a failed run reports through the view's error line (UI-ready
/// text, PA9 contract).
#[test]
fn geoip_view_maps_the_polled_status() {
    let app = direct_app();
    let view = app.geoip_view();
    assert_eq!(view.status, DownloadStatus::Idle);
    // The installed name mirrors the drop dir (None on a fresh box, or the
    // real file when a DB is installed — both honest; just pin the shape).
    assert_eq!(
        view.installed.is_some(),
        ott_core::geoip_data_dir().is_some_and(|dir| ott_core::discover_mmdb(&dir).is_some())
    );
    let mut app = direct_app();
    app.geoip_apply(DownloadStatus::Failed("offline".to_owned()));
    let view = app.geoip_view();
    assert_eq!(view.error_line(), Some("offline"));
    assert!(!view.busy());
    // The status published into the view is the polled one (the surfaces'
    // button/row input).
    app.geoip_apply(DownloadStatus::Verifying);
    assert_eq!(app.geoip_view().status, DownloadStatus::Verifying);
    assert!(app.geoip_view().busy());
}
