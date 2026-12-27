//! SA4 host-metrics tests: the `/proc/stat` iowait parser + tracker,
//! the PSI parser, and the load-per-core collector. The trackers are
//! pure over injected `Instant`s (no sleeping); the live-host smokes
//! are Linux-gated like the rest of the procfs suite.

use std::time::{Duration, Instant};

use super::{
    load_per_core, parse_cpu_stat_line, parse_psi_some_avg10, CpuIowaitTracker, CpuStatTimes,
    HostReadings, HostStats,
};
#[cfg(target_os = "linux")]
use super::{psi_some_avg10, read_cpu_stat, PsiResource};

/// A well-formed aggregate line: user 100, nice 0, system 30, idle 5000,
/// iowait 100, irq 10, softirq 20, steal 5 (+ the guest extras a modern
/// kernel appends).
const AGGREGATE_LINE: &str = "cpu  100 0 30 5000 100 10 20 5 40 0";

fn times(user: u64, nice: u64, system: u64, idle: u64, iowait: u64) -> CpuStatTimes {
    CpuStatTimes {
        user,
        user_nice: nice,
        system,
        idle,
        iowait,
        irq: 0,
        softirq: 0,
        steal: 0,
    }
}

#[test]
fn cpu_stat_line_parses_the_aggregate_row() {
    let parsed = parse_cpu_stat_line(AGGREGATE_LINE).expect("aggregate line");
    assert_eq!(parsed.user, 100);
    assert_eq!(parsed.user_nice, 0);
    assert_eq!(parsed.system, 30);
    assert_eq!(parsed.idle, 5000);
    assert_eq!(parsed.iowait, 100);
    assert_eq!(parsed.irq, 10);
    assert_eq!(parsed.softirq, 20);
    assert_eq!(parsed.steal, 5);
    // The trailing guest/guest_nice extras stay unparsed (guest time is
    // already accounted for in `user`).
    assert_eq!(parsed.total(), 100 + 30 + 5000 + 100 + 10 + 20 + 5);
}

#[test]
fn cpu_stat_line_rejects_non_aggregate_and_malformed() {
    // Per-CPU lines carry their own label — the tracker wants the
    // aggregate only.
    assert!(parse_cpu_stat_line("cpu0 50 0 10 2000 20 5 10 0").is_none());
    // Short / non-numeric / empty rows drop, never panic.
    assert!(parse_cpu_stat_line("cpu 1 2 3").is_none());
    assert!(parse_cpu_stat_line("cpu x 2 3 4 5 6 7 8").is_none());
    assert!(parse_cpu_stat_line("").is_none());
    assert!(parse_cpu_stat_line("intr 12345").is_none());
}

#[test]
fn iowait_tracker_baselines_then_measures_exact_percent() {
    let mut tracker = CpuIowaitTracker::default();
    let t0 = Instant::now();
    // First feed: baseline only.
    assert!(tracker.observe(t0, times(100, 0, 30, 5000, 100)).is_none());
    assert_eq!(tracker.last(), None);
    // Second feed: total delta 1000, iowait delta 50 → exactly 5 %.
    let pct = tracker
        .observe(t0 + Duration::from_secs(1), times(500, 0, 80, 5500, 150))
        .expect("rate after baseline");
    assert!((pct - 5.0).abs() < 1e-9);
    assert_eq!(tracker.last(), Some(pct));
}

#[test]
fn iowait_tracker_degrades_on_frozen_tiny_and_reset_windows() {
    let mut tracker = CpuIowaitTracker::default();
    let t0 = Instant::now();
    // Baseline.
    tracker.observe(t0, times(100, 0, 30, 5000, 100));
    // A valid window anchors at t0+1s: total delta 1000, iowait delta
    // 50 → exactly 5 %.
    let pct = tracker
        .observe(t0 + Duration::from_secs(1), times(500, 0, 80, 5500, 150))
        .expect("window after baseline");
    assert!((pct - 5.0).abs() < 1e-9);
    // Frozen table (identical totals): no denominator — dormant, anchor
    // kept (the next valid window still measures from the original one).
    assert!(tracker
        .observe(t0 + Duration::from_secs(2), times(500, 0, 80, 5500, 150))
        .is_none());
    // Sub-millisecond window: no rate, baseline untouched.
    assert!(tracker
        .observe(
            t0 + Duration::from_secs(1) + Duration::from_micros(200),
            times(520, 0, 80, 5500, 150)
        )
        .is_none());
    // The next valid window still measures from the t0+1s anchor: total
    // delta 2000, iowait delta 50 → 2.5 %.
    let pct = tracker
        .observe(t0 + Duration::from_secs(2), times(1500, 0, 130, 6400, 200))
        .expect("combined window");
    assert!((pct - 2.5).abs() < 1e-9);
    // A full counter reset (every field below the baseline): the total
    // saturates to zero — indistinguishable from a frozen table, so the
    // window stays dormant and the anchor is kept, never a wrap.
    assert!(tracker
        .observe(t0 + Duration::from_secs(3), times(10, 0, 5, 200, 1))
        .is_none());
}

#[test]
fn psi_parser_reads_the_some_line_avg10() {
    let text = "some avg10=1.25 avg60=0.75 avg300=0.50 total=123456\n\
                full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
    assert_eq!(parse_psi_some_avg10(text), Some(1.25));
    // A `full`-only file (or junk) has no `some` row → None.
    assert!(parse_psi_some_avg10("full avg10=9.9 total=0\n").is_none());
    assert!(parse_psi_some_avg10("").is_none());
    assert!(parse_psi_some_avg10("some avg60=1.0 total=0\n").is_none());
}

/// The load collector: honest `None` on the platforms that report none
/// (Windows — the rule stays dormant instead of reading a fabricated 0);
/// on every Unix host it is a finite, non-negative ratio.
#[test]
fn load_per_core_is_honest() {
    if let Some(load) = load_per_core() {
        assert!(load.is_finite() && load >= 0.0, "load per core: {load}");
    }
    #[cfg(not(target_os = "windows"))]
    assert!(
        load_per_core().is_some(),
        "every Unix host reports a load average"
    );
}

/// P7: the readings bundle mirrors the getters exactly — a fresh bundle
/// is dormant (every reading `None`, the default), and one tick's bundle
/// equals the four getter calls (the poller-seam delivery is the plain
/// data, so the UI side never touches the tracker state).
#[test]
fn readings_bundle_mirrors_the_getters() {
    let mut stats = HostStats::new();
    assert_eq!(stats.readings(), HostReadings::default(), "fresh: dormant");

    let t0 = Instant::now();
    stats.tick(t0);
    let bundle = stats.readings();
    assert_eq!(bundle.iowait_pct, stats.iowait_pct());
    assert_eq!(bundle.load_per_core, stats.load_per_core());
    assert_eq!(bundle.psi, stats.psi());
    assert_eq!(bundle.net_err_per_sec, stats.net_err_per_sec());
}

/// SA4 live smoke (Linux): the aggregate `/proc/stat` line parses, and
/// every PSI reading is either honestly absent (no PSI) or a valid
/// percentage.
#[cfg(target_os = "linux")]
#[test]
fn linux_procfs_readers_answer() {
    let times = read_cpu_stat().expect("/proc/stat aggregate line");
    assert!(times.total() > 0, "kernel ticks advance");
    for resource in [PsiResource::Cpu, PsiResource::Memory, PsiResource::Io] {
        if let Some(pct) = psi_some_avg10(resource) {
            assert!(
                (0.0..=100.0).contains(&pct),
                "{resource:?} PSI out of band: {pct}"
            );
        }
    }
}
