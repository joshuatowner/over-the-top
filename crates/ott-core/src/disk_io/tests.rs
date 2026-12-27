//! DD2 contract tests: delta rate math, the zero/backwards-timestamp
//! and counter-reset guards, and the 60-sample per-device ring
//! (`/proc/diskstats` parsing fixtures live in `procfs_tests`).

use super::{DiskIoCounters, DiskIoTracker};

/// Build a counters row for the math tests (`ms_doing_io` defaults to
/// 0 — the busy-% tests set it explicitly; five arguments keep the
/// workspace `too_many_arguments` lint).
fn counters(
    name: &str,
    reads: u64,
    sectors_read: u64,
    writes: u64,
    sectors_written: u64,
) -> DiskIoCounters {
    DiskIoCounters {
        name: name.to_owned(),
        reads_completed: reads,
        sectors_read,
        ms_doing_io: 0,
        writes_completed: writes,
        sectors_written,
    }
}

/// First feed only baselines: no rate, no ring entry yet.
#[test]
fn first_observe_only_baselines() {
    let mut tracker = DiskIoTracker::new();
    assert!(tracker
        .observe(&counters("sda", 100, 1_000, 50, 500), 0)
        .is_none());
    assert!(tracker.history("sda").is_none());
    assert!(tracker.latest("sda").is_none());
}

/// Rates over a known 2 s window: sectors × 512 ÷ dt for B/s,
/// completions ÷ dt for IOPS, `ms_doing_io` ÷ (dt × 1000) for busy %.
#[test]
fn rates_over_a_two_second_window() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 100, 1_000, 50, 500), 0);
    let mut next = counters("sda", 300, 5_000, 250, 4_500);
    next.ms_doing_io = 1_500;
    let sample = tracker.observe(&next, 2).expect("rate after baseline");
    assert_eq!(sample.ts_s, 2);
    // 4 000 sectors × 512 B ÷ 2 s = 1 024 000 B/s each way.
    assert!((sample.read_bps - 1_024_000.0).abs() < 1e-9);
    assert!((sample.write_bps - 1_024_000.0).abs() < 1e-9);
    // 200 completions ÷ 2 s = 100 IOPS each way.
    assert!((sample.read_iops - 100.0).abs() < 1e-9);
    assert!((sample.write_iops - 100.0).abs() < 1e-9);
    // 1 500 ms ÷ 2 000 ms = 75 % busy.
    assert!((sample.busy_pct - 75.0).abs() < 1e-9);
}

/// `busy_pct` clamps to 0–100 even if the kernel over-reports
/// `ms_doing_io` for the window (defensive, never NaN/inf).
#[test]
fn busy_pct_clamps_to_100() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 0);
    let mut busy = counters("sda", 0, 0, 0, 0);
    busy.ms_doing_io = 9_000;
    let sample = tracker.observe(&busy, 5).expect("rate after baseline");
    assert_eq!(sample.busy_pct, 100.0);
}

/// Counter reset (total below the baseline, e.g. controller re-init):
/// zero delta, never a wrap — the other direction keeps climbing.
#[test]
fn counter_reset_contributes_zero_not_wrap() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 1_000, 5_000, 10, 100), 0);
    let sample = tracker
        .observe(&counters("sda", 1_200, 10, 60, 900), 1)
        .expect("rate after reset");
    assert_eq!(sample.read_bps, 0.0);
    assert_eq!(sample.read_iops, 200.0);
    assert_eq!(sample.write_bps, 800.0 * 512.0);
    assert_eq!(sample.write_iops, 50.0);
}

/// Zero-elapsed window: no rate, and the baseline is kept so the next
/// valid window measures from the original anchor (full delta).
#[test]
fn zero_dt_keeps_the_original_baseline() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 10);
    // Same timestamp twice: no rate, no ring entry.
    assert!(tracker
        .observe(&counters("sda", 5, 500, 5, 500), 10)
        .is_none());
    assert!(tracker.history("sda").is_none());
    // The next valid window still measures from ts 10.
    let sample = tracker
        .observe(&counters("sda", 10, 1_000, 10, 1_000), 12)
        .expect("rate over the combined window");
    assert_eq!(sample.read_bps, 1_000.0 * 512.0 / 2.0);
    assert_eq!(sample.write_iops, 5.0);
}

/// Backwards timestamp (clock jumped back): ignored, baseline intact —
/// the following window measures from the last valid anchor.
#[test]
fn backwards_timestamp_is_ignored() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 100);
    tracker.observe(&counters("sda", 10, 1_000, 10, 1_000), 105);
    // Clock runs backwards: no rate, baseline stays at ts 105.
    assert!(tracker
        .observe(&counters("sda", 99, 9_000, 99, 9_000), 102)
        .is_none());
    // dt measured from ts 105, not 102.
    let sample = tracker
        .observe(&counters("sda", 20, 2_000, 20, 2_000), 107)
        .expect("rate over the valid window");
    assert_eq!(sample.read_bps, 1_000.0 * 512.0 / 2.0);
}

/// The per-device ring is the default 60 samples and wraps: pushing a
/// 61st sample evicts the oldest, iteration stays chronological.
#[test]
fn ring_retains_60_samples_and_wraps() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 0);
    for ts in 1..=61 {
        tracker.observe(&counters("sda", ts, ts, ts, ts), ts);
    }
    let ring = tracker.history("sda").expect("ring after samples");
    assert_eq!(ring.capacity(), 60, "DD2 pins the 60-sample ring");
    assert_eq!(ring.len(), 60);
    let samples: Vec<_> = ring.iter().collect();
    // ts 0 baselined; ts 1..=61 produced 61 samples → oldest (ts 1)
    // evicted by the wrap.
    assert_eq!(samples.first().expect("ring non-empty").ts_s, 2);
    assert_eq!(samples.last().expect("ring non-empty").ts_s, 61);
    assert!(samples.windows(2).all(|w| w[0].ts_s < w[1].ts_s));
    // `latest` mirrors the ring tail.
    assert_eq!(
        tracker.latest("sda").copied(),
        samples.last().map(|sample| **sample)
    );
}

/// Rings are strictly per-device: interleaved devices never bleed into
/// each other's history.
#[test]
fn history_is_per_device() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 0);
    tracker.observe(&counters("nvme0n1", 0, 0, 0, 0), 0);
    tracker.observe(&counters("sda", 1, 100, 1, 100), 1);
    tracker.observe(&counters("nvme0n1", 2, 200, 2, 200), 1);
    let sda = tracker.latest("sda").expect("sda sample");
    let nvme = tracker.latest("nvme0n1").expect("nvme sample");
    assert_eq!(sda.read_bps, 100.0 * 512.0);
    assert_eq!(nvme.read_bps, 200.0 * 512.0);
    assert_eq!(tracker.history("sda").expect("sda ring").len(), 1);
    assert_eq!(tracker.history("nvme0n1").expect("nvme ring").len(), 1);
    assert!(tracker.history("sdb").is_none());
}

/// `devices` enumerates every device with a recorded sample, sorted
/// (deterministic row order for whole-tracker walkers like the alerts
/// bus); a device that only baselined (no valid window yet) stays out,
/// and `retain` drops it like any other state.
#[test]
fn devices_lists_sampled_devices_sorted() {
    let mut tracker = DiskIoTracker::new();
    assert!(tracker.devices().is_empty());
    // sda + sdb baseline at ts 0; only sda gets a second feed.
    tracker.observe(&counters("sdb", 0, 0, 0, 0), 0);
    tracker.observe(&counters("sda", 0, 0, 0, 0), 0);
    tracker.observe(&counters("sda", 1, 100, 1, 100), 1);
    assert_eq!(tracker.devices(), ["sda"], "baseline-only sdb stays out");
    tracker.observe(&counters("sdb", 1, 100, 1, 100), 1);
    tracker.observe(&counters("nvme0n1", 0, 0, 0, 0), 0);
    tracker.observe(&counters("nvme0n1", 1, 10, 1, 10), 1);
    assert_eq!(tracker.devices(), ["nvme0n1", "sda", "sdb"], "sorted");
    tracker.retain(|name| name != "sda");
    assert_eq!(tracker.devices(), ["nvme0n1", "sdb"]);
}

/// `retain` drops vanished devices (unplug/teardown hygiene) without
/// touching the survivors; a reappearing device re-baselines cleanly.
#[test]
fn retain_drops_vanished_devices() {
    let mut tracker = DiskIoTracker::new();
    tracker.observe(&counters("sda", 0, 0, 0, 0), 0);
    tracker.observe(&counters("sdb", 0, 0, 0, 0), 0);
    tracker.observe(&counters("sda", 1, 100, 1, 100), 1);
    tracker.observe(&counters("sdb", 1, 100, 1, 100), 1);

    tracker.retain(|name| name == "sda");
    assert!(tracker.history("sdb").is_none());
    assert!(tracker.latest("sdb").is_none());
    assert!(tracker.history("sda").is_some());

    // sdb reappears: first feed baselines again, no stale rate.
    assert!(tracker
        .observe(&counters("sdb", 7, 700, 7, 700), 2)
        .is_none());
    let sample = tracker
        .observe(&counters("sdb", 8, 800, 8, 800), 3)
        .expect("rate on the re-baselined device");
    assert_eq!(sample.read_bps, 100.0 * 512.0);
}
