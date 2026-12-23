//! Linux `/proc/diskstats` reader: the defensive row parser (DD2,
//! E09 §3.1(b)).
//!
//! Pure `std::fs` text read — zero shell, zero new crates. Parsing is
//! platform-agnostic std code over the table text (fixture-testable
//! anywhere); only the provider's real-path entry is
//! `cfg(target_os = "linux")` — non-Linux samples no counters.

// Off-Linux the stub provider below is the only production consumer, so
// the portable table parsers (fixture-tested by `procfs_tests` on every
// OS, ready for the E09 phase-3 Win/mac ports) have no production caller
// there — the scoped allow keeps `clippy -D warnings` green on
// Windows/macOS without gating the parsers out of the cross-platform test
// runs (PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use super::DiskIoCounters;

/// The kernel's per-block-device I/O statistics table (world-readable,
/// no privileges — E09 §3.1(b)).
const PROC_DISKSTATS: &str = "/proc/diskstats";

/// Physical-disk I/O counters backed by `/proc/diskstats`.
///
/// Zero shell, zero new crates. Non-Linux platforms return an empty
/// counter list cleanly for now (Windows/macOS ports are E09 phase-3
/// scope: `IOCTL_DISK_PERFORMANCE` / IOKit statistics).
pub struct ProcDiskIo;

#[cfg(target_os = "linux")]
impl super::DiskIoProvider for ProcDiskIo {
    fn sample_counters(&mut self) -> Vec<DiskIoCounters> {
        let table = std::fs::read_to_string(PROC_DISKSTATS).unwrap_or_default();
        parse_diskstats_table(&table)
    }
}

#[cfg(not(target_os = "linux"))]
impl super::DiskIoProvider for ProcDiskIo {
    fn sample_counters(&mut self) -> Vec<DiskIoCounters> {
        Vec::new()
    }
}

/// Parse a whole `/proc/diskstats` table into per-device counters,
/// sorted by device name for determinism (the kernel's row order is
/// stable but not contractual). Unreadable/malformed input yields an
/// empty list, never a panic.
pub(super) fn parse_diskstats_table(table: &str) -> Vec<DiskIoCounters> {
    let mut rows: Vec<DiskIoCounters> = table.lines().filter_map(parse_diskstats_line).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// Parse one `/proc/diskstats` row: `major minor name f1 … fN`.
///
/// Defensive contract (E09 §3.1(b)): the row needs 14 numeric fields
/// after the name; trailing extras (discards, kernel ≥ 4.18; flushes,
/// kernel ≥ 5.5) are ignored. Anything shorter, non-numeric, or with a
/// missing device name is dropped.
pub(super) fn parse_diskstats_line(line: &str) -> Option<DiskIoCounters> {
    let mut cols = line.split_whitespace();
    let name = cols.nth(2)?.to_owned();
    let fields = parse_first_14(&mut cols)?;
    Some(DiskIoCounters {
        name,
        reads_completed: fields[0],
        sectors_read: fields[2],
        ms_doing_io: fields[5],
        writes_completed: fields[7],
        sectors_written: fields[9],
    })
}

/// The first 14 numeric fields (the kernel ≤ 2.6 ABI plus the discard
/// counters); `None` as soon as a field is missing or non-numeric.
fn parse_first_14<'a>(cols: &mut impl Iterator<Item = &'a str>) -> Option<[u64; 14]> {
    let mut fields = [0u64; 14];
    for field in fields.iter_mut() {
        *field = cols.next()?.parse().ok()?;
    }
    Some(fields)
}
