//! P7: the poller scheduling tests — the three independent deadline grids
//! (CPU / net / calm) driven at the loop's exact wake times, the shared
//! deadline-advance discipline, the spawned-thread end-to-end wake test,
//! and the PA10 geo-request consumption on the calm tick.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::app::SampleLog;

/// Drive the three grids at the loop's exact wake times for `horizon`,
/// returning the (ms-since-start) instants CPU, network and calm were due
/// — the pure stand-in for the live thread, deterministic without sleeping.
fn drive_grids(
    cpu: Duration,
    net: Duration,
    horizon: Duration,
    calm: Duration,
) -> (Vec<u64>, Vec<u64>, Vec<u64>) {
    let t0 = Instant::now();
    let mut next_cpu = t0;
    let mut next_net = t0;
    let mut next_calm = t0;
    let mut now = t0;
    let mut cpu_hits = Vec::new();
    let mut net_hits = Vec::new();
    let mut calm_hits = Vec::new();
    while now.duration_since(t0) <= horizon {
        let (sample_cpu, sample_net, next_cpu_due, next_net_due) =
            schedule_step(now, next_cpu, next_net, cpu, net);
        next_cpu = next_cpu_due;
        next_net = next_net_due;
        let (sample_calm, next_calm_due) = calm_step(now, next_calm, calm);
        next_calm = next_calm_due;
        if sample_cpu {
            cpu_hits.push(now.duration_since(t0).as_millis() as u64);
        }
        if sample_net {
            net_hits.push(now.duration_since(t0).as_millis() as u64);
        }
        if sample_calm {
            calm_hits.push(now.duration_since(t0).as_millis() as u64);
        }
        now += poll_sleep(
            next_cpu.saturating_duration_since(now),
            next_net.saturating_duration_since(now),
            next_calm.saturating_duration_since(now),
        );
    }
    (cpu_hits, net_hits, calm_hits)
}

/// N2 (R2)/T1: the poll thread wakes at the **earlier** of the deadline
/// remainders — a net deadline sooner than the CPU tick wakes early (no
/// tick quantization); a missed deadline saturates to wake-now / sample /
/// re-arm. P7 adds the third (calm) remainder to the same `min`.
#[test]
fn poll_sleep_wakes_at_the_earlier_deadline() {
    // CPU grid sooner: sleep the CPU remainder.
    assert_eq!(
        poll_sleep(
            Duration::from_millis(256),
            Duration::from_millis(1_400),
            Duration::from_secs(60)
        ),
        Duration::from_millis(256)
    );
    // Net deadline sooner: wake early — no tick quantization.
    assert_eq!(
        poll_sleep(
            Duration::from_millis(600),
            Duration::from_millis(200),
            Duration::from_secs(60)
        ),
        Duration::from_millis(200)
    );
    // P7: calm deadline sooner: wake early for the calm grid.
    assert_eq!(
        poll_sleep(
            Duration::from_millis(600),
            Duration::from_millis(800),
            Duration::from_millis(100)
        ),
        Duration::from_millis(100)
    );
    // Deadline missed (saturating): wake now, sample, re-arm.
    assert_eq!(
        poll_sleep(Duration::ZERO, Duration::from_millis(200), Duration::ZERO),
        Duration::ZERO
    );
}

/// T1: on the 256ms/2000ms pair both grids stay exact and a net wake
/// that is not a CPU grid point never samples CPU (zero cross-jitter:
/// 2000 % 256 = 208, so every net deadline but t=0 is CPU-free).
#[test]
fn cpu_256_net_2000_grids_stay_independent() {
    let (cpu_hits, net_hits, _) = drive_grids(
        Duration::from_millis(256),
        Duration::from_millis(2_000),
        Duration::from_secs(10),
        Duration::from_secs(1_000_000),
    );
    assert!(
        cpu_hits.iter().all(|ms| ms % 256 == 0),
        "CPU off the 256ms grid: {cpu_hits:?}"
    );
    assert!(
        net_hits.iter().all(|ms| ms % 2_000 == 0),
        "net off the 2000ms grid: {net_hits:?}"
    );
    for ms in &net_hits {
        if ms % 256 != 0 {
            assert!(
                !cpu_hits.contains(ms),
                "CPU sampled on the net-only wake at {ms}ms"
            );
        }
    }
    // Exact counts over the 10s horizon: CPU k·256 ≤ 10000 → 40 ticks;
    // net k·2000 ≤ 10000 → 6 ticks.
    assert_eq!(cpu_hits.len(), 40, "cpu hits: {cpu_hits:?}");
    assert_eq!(net_hits.len(), 6, "net hits: {net_hits:?}");
}

/// T1: the same independence on the 600ms/2000ms pair — the O3
/// quantization case. The CPU grid stays 600ms-exact; net wakes at
/// 2000ms multiples (2000 % 600 = 200 — the old cross-jitter) never
/// ride a CPU sample.
#[test]
fn cpu_600_net_2000_grids_stay_independent() {
    let (cpu_hits, net_hits, _) = drive_grids(
        Duration::from_millis(600),
        Duration::from_millis(2_000),
        Duration::from_secs(10),
        Duration::from_secs(1_000_000),
    );
    assert!(
        cpu_hits.iter().all(|ms| ms % 600 == 0),
        "CPU off the 600ms grid: {cpu_hits:?}"
    );
    assert!(
        net_hits.iter().all(|ms| ms % 2_000 == 0),
        "net off the 2000ms grid: {net_hits:?}"
    );
    for ms in &net_hits {
        if ms % 600 != 0 {
            assert!(
                !cpu_hits.contains(ms),
                "CPU sampled on the net-only wake at {ms}ms"
            );
        }
    }
    // Exact counts: CPU k·600 ≤ 10000 → 17 ticks; net → 6 ticks.
    assert_eq!(cpu_hits.len(), 17, "cpu hits: {cpu_hits:?}");
    assert_eq!(net_hits.len(), 6, "net hits: {net_hits:?}");
}

/// P7: the calm grid rides its own deadline — a 1 Hz calm tick never
/// quantizes to the 600ms CPU grid, a calm wake that is not a CPU grid
/// point never samples CPU (the 1s / 600ms pair has 100ms cross-points),
/// and the sub-cadences gate through [`UpdateCadence`] independently.
#[test]
fn calm_grid_stays_independent_of_cpu_and_net() {
    let (cpu_hits, net_hits, calm_hits) = drive_grids(
        Duration::from_millis(600),
        Duration::from_millis(2_000),
        Duration::from_secs(10),
        Duration::from_secs(1),
    );
    // Calm stays 1s-exact over the 10s horizon: 11 ticks (t=0..10).
    assert!(
        calm_hits.iter().all(|ms| ms % 1_000 == 0),
        "calm off the 1s grid: {calm_hits:?}"
    );
    assert_eq!(calm_hits.len(), 11, "calm hits: {calm_hits:?}");
    // A calm wake at 1s / 3s / … is not a 600ms CPU grid point — no
    // cross-sample (the CPU grid must still hold its 17 hits).
    for ms in &calm_hits {
        if ms % 600 != 0 {
            assert!(
                !cpu_hits.contains(ms),
                "CPU sampled on the calm-only wake at {ms}ms"
            );
        }
    }
    assert_eq!(cpu_hits.len(), 17, "cpu hits: {cpu_hits:?}");
    assert_eq!(net_hits.len(), 6, "net hits: {net_hits:?}");
}

/// T1: a consumed deadline advances from its **scheduled** time, so the
/// ~17ms `sample_processes` work never drifts the grid; a deadline more
/// than a full interval behind (suspend / overshot work) resyncs onto
/// `now + interval` instead of burst-sampling stale catch-up diffs. The
/// calm grid uses the same free-running discipline ([`calm_step`]).
#[test]
fn deadline_advance_is_drift_free_and_resyncs_when_late() {
    let interval = Duration::from_millis(256);
    let t0 = Instant::now();
    // On time: 17ms of work leaves the grid untouched (next = t0 + 256).
    let scheduled = t0;
    let now = scheduled + Duration::from_millis(17);
    assert_eq!(
        advance_deadline(scheduled, now, interval),
        scheduled + interval
    );
    // A full interval+ behind: resync onto now + interval.
    let late = t0;
    let now = late + Duration::from_millis(5_000);
    assert_eq!(advance_deadline(late, now, interval), now + interval);
    // P7: `calm_step` fires on the deadline and resyncs the same way.
    let calm_interval = Duration::from_secs(1);
    let (due, next) = calm_step(t0, t0, calm_interval);
    assert!(due, "first calm tick always fires");
    assert_eq!(next, t0 + calm_interval);
    let now = t0 + Duration::from_millis(5_000);
    let (due, next) = calm_step(now, t0, calm_interval);
    assert!(due, "a late calm deadline still fires");
    assert_eq!(next, now + calm_interval, "resync onto now + interval");
}

/// The loop feeds [`poll_sleep`] the remaining time to the (re)armed
/// deadlines; the saturating subtraction never underflows on a missed
/// deadline.
#[test]
fn net_deadline_subtraction_is_saturating() {
    let now = Instant::now();
    let future = now + Duration::from_millis(200);
    let due_in = future.saturating_duration_since(now);
    assert!(
        due_in > Duration::from_millis(150) && due_in <= Duration::from_millis(200),
        "got {due_in:?}"
    );
    // A "now" past the deadline saturates to zero instead of underflowing.
    let later = now + Duration::from_millis(500);
    assert_eq!(future.saturating_duration_since(later), Duration::ZERO);
}

/// The calm cadences for the thread tests (1 Hz tick + 1M-second
/// sub-cadences with both gates off — the grid test only needs the tick).
fn thread_test_cadences() -> CalmCadences {
    CalmCadences {
        tick: Duration::from_secs(1),
        disks: Duration::from_secs(1_000_000),
        gpu: Duration::from_secs(1_000_000),
        battery: Duration::from_secs(1_000_000),
        gpu_enabled: false,
        battery_enabled: false,
    }
}

/// N2 (R2) end-to-end: a spawned poller thread wakes at the network's own
/// deadline. With a 600ms CPU tick + 800ms net cadence the old quantized
/// grid was `ceil(800/600)·600 = 1200ms` (3 samples in 2.6s); the fixed
/// wake lands ≥4 samples on the 800ms grid, each gap near the deadline.
#[test]
fn poller_thread_wakes_net_at_its_own_deadline() {
    let cpu_log: SharedLog<ott_core::SystemSnapshot> = Arc::new(Mutex::new(SampleLog::new(
        ott_core::DEFAULT_HISTORY_SAMPLES,
    )));
    let net_log: SharedLog<ott_core::NetworkSnapshot> =
        Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let poller = TelemetryPoller::spawn(
        provider,
        PollCadences {
            cpu: Duration::from_millis(600),
            net: Duration::from_millis(800),
            calm: thread_test_cadences(),
        },
        egui::Context::default(),
        cpu_log,
        net_log,
    );
    std::thread::sleep(Duration::from_millis(2_600));
    let samples = poller.drain_net();
    drop(poller);
    assert!(
        samples.len() >= 4,
        "expected the 800ms grid (≥4 samples in 2.6s), got {}",
        samples.len()
    );
    for pair in samples.windows(2) {
        let gap = pair[1].at_ms.saturating_sub(pair[0].at_ms);
        assert!(
            (550..=1_100).contains(&gap),
            "net gap {gap}ms off the 800ms deadline grid"
        );
    }
}

/// A provider that counts `reload_geo` calls — the observable signal for
/// the PA10 geo-request consumption on the calm tick.
struct GeoCountingProvider {
    reloads: Arc<AtomicUsize>,
}

impl ott_core::TelemetryProvider for GeoCountingProvider {
    fn sample(&mut self) -> ott_core::SystemSnapshot {
        ott_core::SystemSnapshot::zeroed()
    }

    fn reload_geo(&mut self) {
        self.reloads.fetch_add(1, Ordering::SeqCst);
    }
}

/// P7/PA10: the geo request rides the poller thread —
/// `request_geo_reload` sets the flag and the next calm tick consumes it
/// exactly once (the resolver reload runs HERE, off the UI thread), while
/// the calm lane keeps delivering the socket table.
#[test]
fn geo_request_is_consumed_on_the_calm_tick() {
    let reloads = Arc::new(AtomicUsize::new(0));
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(GeoCountingProvider {
        reloads: reloads.clone(),
    })));
    let cpu_log: SharedLog<ott_core::SystemSnapshot> = Arc::new(Mutex::new(SampleLog::new(
        ott_core::DEFAULT_HISTORY_SAMPLES,
    )));
    let net_log: SharedLog<ott_core::NetworkSnapshot> =
        Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
    let poller = TelemetryPoller::spawn(
        provider,
        PollCadences {
            cpu: Duration::from_millis(600),
            net: Duration::from_millis(800),
            calm: thread_test_cadences(),
        },
        egui::Context::default(),
        cpu_log,
        net_log,
    );
    // Let the first calm tick land, then request the reload.
    std::thread::sleep(Duration::from_millis(100));
    poller.request_geo_reload();
    // The next 1 Hz calm tick consumes the flag (≤1s later); two more
    // ticks pass, so a double-consume would show as 2.
    std::thread::sleep(Duration::from_millis(2_300));
    let drained = poller.drain_calm();
    drop(poller);
    assert_eq!(
        reloads.load(Ordering::SeqCst),
        1,
        "the calm tick consumes the geo request exactly once"
    );
    assert!(
        drained.socket.is_some(),
        "the calm lane keeps delivering the socket table"
    );
}
