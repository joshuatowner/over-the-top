//! SA4 net-err tests: the `/proc/net/dev` table parser + the delta rate
//! tracker. Pure over fixture tables and injected `Instant`s (no
//! sleeping); the live-host smoke is Linux-gated.

use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use super::read_net_dev;
use super::{parse_net_dev_line, parse_net_dev_table, NetDevCounters, NetErrTracker};

/// A real-shaped table: the two header lines plus `lo` and `eth0` rows
/// (16 numeric fields each — rx bytes/packets/errs/drop/… + tx …).
const TABLE: &str = "Inter-|   Receive                                                |  Transmit\n\
                     face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n\
                        lo: 2283304   15023    0    0    0     0          0         0 2283304   15023    0    0    0     0       0          0\n\
                      eth0: 9123456   43210    7   13    0     0          0         0 8765432   40000    2    5    0     0       0          0\n";

fn row(name: &str, rx_errs: u64, rx_drop: u64, tx_errs: u64, tx_drop: u64) -> NetDevCounters {
    NetDevCounters {
        name: name.to_owned(),
        rx_errs,
        rx_drop,
        tx_errs,
        tx_drop,
    }
}

#[test]
fn table_parser_skips_headers_and_extracts_error_columns() {
    let rows = parse_net_dev_table(TABLE);
    assert_eq!(rows.len(), 2, "headers drop, rows sorted by name");
    assert_eq!(rows[0].name, "eth0");
    assert_eq!(rows[0].rx_errs, 7);
    assert_eq!(rows[0].rx_drop, 13);
    assert_eq!(rows[0].tx_errs, 2);
    assert_eq!(rows[0].tx_drop, 5);
    assert_eq!(rows[0].total(), 27);
    assert_eq!(rows[1].name, "lo");
    assert_eq!(rows[1].total(), 0);
}

#[test]
fn table_parser_drops_malformed_rows() {
    // Short field count, non-numeric field, empty name, and the header
    // lines (no `name:` column) all drop — never a panic.
    let table = "Inter-|   Receive |  Transmit\n\
                 face |bytes packets errs drop\n\
                 eth0: 1 2 3\n\
                 eth0: x 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16\n\
                 : 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16\n\
                 wlan0: 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16\n";
    let rows = parse_net_dev_table(table);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "wlan0");
    // A single well-formed line parses standalone.
    let line = parse_net_dev_line("  eth0: 1141975 768 0 0 0 0 0 0 1247654 800 1 2 0 0 0 0")
        .expect("well-formed row");
    assert_eq!(
        (line.rx_errs, line.rx_drop, line.tx_errs, line.tx_drop),
        (0, 0, 1, 2)
    );
}

#[test]
fn tracker_baselines_then_measures_exact_rate() {
    let mut tracker = NetErrTracker::default();
    let t0 = Instant::now();
    // First feed: baseline only.
    assert!(tracker.observe(t0, &[row("eth0", 0, 0, 0, 0)]).is_none());
    assert_eq!(tracker.last(), None);
    // Second feed over 2s: 6 events total (3 rx errs + 1 rx drop +
    // 2 tx errs) → 3/s.
    let rows = [row("eth0", 3, 1, 2, 0)];
    let rate = tracker
        .observe(t0 + Duration::from_secs(2), &rows)
        .expect("rate after baseline");
    assert!((rate - 3.0).abs() < 1e-9, "6 events over 2s = 3/s");
    assert_eq!(tracker.last(), Some(rate));
}

#[test]
fn tracker_ignores_new_interface_history_and_drops_gone_ones() {
    let mut tracker = NetErrTracker::default();
    let t0 = Instant::now();
    tracker.observe(t0, &[row("eth0", 100, 100, 0, 0)]);
    // A brand-new interface with heavy history contributes zero delta
    // (no spike from its past); eth0 keeps climbing.
    let rows = [row("eth0", 101, 100, 0, 0), row("veth9", 500, 500, 0, 0)];
    let rate = tracker
        .observe(t0 + Duration::from_secs(1), &rows)
        .expect("window after baseline");
    assert!((rate - 1.0).abs() < 1e-9, "only eth0's +1 counts: {rate}");
    // eth0 leaves the table: its history drops out (no negative delta);
    // the surviving interface's climb still measures (+3 over 1s).
    let rows = [row("veth9", 503, 500, 0, 0)];
    let rate = tracker
        .observe(t0 + Duration::from_secs(2), &rows)
        .expect("window after vanish");
    assert!((rate - 3.0).abs() < 1e-9, "only veth9's +3 counts: {rate}");
    // Counter reset on a known interface: zero delta, never a wrap.
    let rows = [row("veth9", 1, 0, 0, 0)];
    let rate = tracker
        .observe(t0 + Duration::from_secs(3), &rows)
        .expect("reset window");
    assert!((0.0..1.0).contains(&rate), "reset saturates: {rate}");
}

#[test]
fn tracker_keeps_baseline_on_tiny_windows() {
    let mut tracker = NetErrTracker::default();
    let t0 = Instant::now();
    tracker.observe(t0, &[row("eth0", 0, 0, 0, 0)]);
    // Sub-millisecond window: no rate, baseline untouched — the next
    // valid window still measures from the original anchor.
    assert!(tracker
        .observe(t0 + Duration::from_micros(100), &[row("eth0", 5, 0, 0, 0)])
        .is_none());
    let rate = tracker
        .observe(t0 + Duration::from_secs(1), &[row("eth0", 5, 0, 0, 0)])
        .expect("combined window");
    assert!((rate - 5.0).abs() < 1e-9);
}

/// SA4 live smoke (Linux): the table reads, every row is well-formed,
/// and the tracker produces a finite, non-negative rate after two feeds.
#[cfg(target_os = "linux")]
#[test]
fn linux_net_dev_reads_and_rates() {
    let rows = read_net_dev().expect("/proc/net/dev readable");
    assert!(!rows.is_empty(), "at least the loopback row");
    let mut tracker = NetErrTracker::default();
    let t0 = Instant::now();
    tracker.observe(t0, &rows);
    if let Some(rate) = tracker.observe(t0 + Duration::from_millis(50), &rows) {
        assert!(rate.is_finite() && rate >= 0.0, "rate: {rate}");
    }
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "rows are name-sorted");
}
