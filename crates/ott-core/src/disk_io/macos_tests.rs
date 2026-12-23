//! CG5 macOS disk-I/O contract tests: the `StatsFields` →
//! [`DiskIoCounters`] mapping (bytes → 512-B sectors, ns → ms busy
//! time, missing/negative → row drop). The live registry smoke only
//! runs on macOS.

use super::macos::{counters_from_stats, StatsFields};

fn fields() -> StatsFields {
    StatsFields {
        bytes_read: Some(1_048_576),
        bytes_written: Some(2_097_152),
        ops_read: Some(100),
        ops_written: Some(200),
        total_read_ns: Some(5_000_000),
        total_write_ns: Some(7_000_000),
    }
}

/// Bytes divide by 512 into sectors; op counts pass through; the busy
/// time is the summed read+write service time in ms.
#[test]
fn maps_units_onto_counters() {
    let counters = counters_from_stats("disk0".to_owned(), &fields()).expect("counters");
    assert_eq!(counters.name, "disk0");
    assert_eq!(counters.sectors_read, 1_048_576 / 512);
    assert_eq!(counters.sectors_written, 2_097_152 / 512);
    assert_eq!(counters.reads_completed, 100);
    assert_eq!(counters.writes_completed, 200);
    assert_eq!(counters.ms_doing_io, 12_000_000 / 1_000_000);
}

/// A sub-ms total (ns < 1e6) floors to 0 ms — the busy % simply reads
/// zero for the window, never a fabricated value.
#[test]
fn sub_ms_busy_time_floors_to_zero() {
    let mut f = fields();
    f.total_read_ns = Some(999);
    f.total_write_ns = Some(0);
    let counters = counters_from_stats("disk1".to_owned(), &f).expect("counters");
    assert_eq!(counters.ms_doing_io, 0);
}

/// Every one of the six counters, absent in turn, drops the row — a
/// partial/garbage statistics dictionary never fabricates a zero
/// (E09 §5 rule 1).
#[test]
fn any_missing_counter_drops_the_row() {
    for drop_field in 0..6 {
        let mut f = fields();
        match drop_field {
            0 => f.bytes_read = None,
            1 => f.bytes_written = None,
            2 => f.ops_read = None,
            3 => f.ops_written = None,
            4 => f.total_read_ns = None,
            _ => f.total_write_ns = None,
        }
        assert!(
            counters_from_stats("disk0".to_owned(), &f).is_none(),
            "field {drop_field} missing must drop the row"
        );
    }
}

/// Negative counters are garbage → the row drops (never a wrap).
#[test]
fn negative_counters_drop_the_row() {
    let mut f = fields();
    f.bytes_read = Some(-1);
    assert!(counters_from_stats("disk0".to_owned(), &f).is_none());
    let mut f = fields();
    f.total_write_ns = Some(-5_000_000);
    assert!(counters_from_stats("disk0".to_owned(), &f).is_none());
}

/// A zero-traffic disk (all-zero counters) is a valid row — zeros are
/// readings, not gaps (the delta engine then reports idle rates).
#[test]
fn zero_traffic_is_a_valid_row() {
    let f = StatsFields::default();
    let counters = counters_from_stats(
        "disk2".to_owned(),
        &StatsFields {
            bytes_read: Some(0),
            bytes_written: Some(0),
            ops_read: Some(0),
            ops_written: Some(0),
            total_read_ns: Some(0),
            total_write_ns: Some(0),
        },
    )
    .expect("zero-traffic row");
    assert_eq!((counters.sectors_read, counters.ms_doing_io), (0, 0));
    let _ = f;
}

/// Live smoke (macOS only): sampling never panics and every row is
/// well-formed (a whole-disk `disk*` name — the join key). This dev
/// host is Linux → not run.
#[test]
#[cfg(target_os = "macos")]
fn macos_provider_smoke_never_panics() {
    use super::macos::MacOsDiskIo;
    use super::DiskIoProvider;
    let mut provider = MacOsDiskIo;
    for counters in provider.sample_counters() {
        assert!(
            counters.name.starts_with("disk"),
            "row name: {}",
            counters.name
        );
    }
}
