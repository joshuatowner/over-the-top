//! CG5 Win32 disk-I/O contract tests: the `DISK_PERFORMANCE` →
//! [`DiskIoCounters`] mapping (bytes → 512-B sectors, 100-ns times →
//! ms, negative clamp). The live IOCTL smoke only runs on Windows.

use super::win32::{counters_from_perf, DiskPerformance};

fn perf() -> DiskPerformance {
    DiskPerformance {
        bytes_read: 4_096,
        bytes_written: 8_192,
        read_time: 50_000,
        write_time: 70_000,
        idle_time: 900_000,
        read_count: 12,
        write_count: 34,
        ..DiskPerformance::default()
    }
}

/// Bytes divide by 512; op counts pass through; the busy time is
/// `(ReadTime + WriteTime) / 10_000` (100 ns → ms).
#[test]
fn maps_units_onto_counters() {
    let counters = counters_from_perf("PhysicalDrive0".to_owned(), &perf());
    assert_eq!(counters.name, "PhysicalDrive0");
    assert_eq!(counters.sectors_read, 8);
    assert_eq!(counters.sectors_written, 16);
    assert_eq!(counters.reads_completed, 12);
    assert_eq!(counters.writes_completed, 34);
    assert_eq!(counters.ms_doing_io, 12);
}

/// Negative counters clamp to zero (defensive — the API never emits
/// them; a garbage block must never wrap into a huge delta).
#[test]
fn negative_counters_clamp_to_zero() {
    let mut p = perf();
    p.bytes_read = -4_096;
    p.read_time = -1;
    let counters = counters_from_perf("PhysicalDrive1".to_owned(), &p);
    assert_eq!(counters.sectors_read, 0);
    assert_eq!(counters.ms_doing_io, 7);
}

/// An idle disk (zero bytes/times, zero counts) maps to all-zero
/// counters — a valid idle row, never dropped.
#[test]
fn idle_disk_maps_to_zeros() {
    let counters = counters_from_perf("PhysicalDrive2".to_owned(), &DiskPerformance::default());
    assert_eq!(
        (
            counters.sectors_read,
            counters.sectors_written,
            counters.ms_doing_io
        ),
        (0, 0, 0)
    );
}

/// Live smoke (Windows only): sampling never panics and every row is
/// well-formed (a `PhysicalDrive<N>` name). This dev host is Linux →
/// not run.
#[test]
#[cfg(target_os = "windows")]
fn win32_provider_smoke_never_panics() {
    use super::win32::Win32DiskIo;
    use super::DiskIoProvider;
    let mut provider = Win32DiskIo;
    for counters in provider.sample_counters() {
        assert!(
            counters.name.starts_with("PhysicalDrive"),
            "row name: {}",
            counters.name
        );
    }
}
