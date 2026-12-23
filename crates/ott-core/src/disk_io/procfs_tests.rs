//! DD2 parser fixtures: current-kernel `/proc/diskstats` rows, legacy
//! 14-field rows, malformed/short rows, and a guarded real-host smoke
//! over the live table.

use super::procfs::{parse_diskstats_line, parse_diskstats_table};
// Provider-trait smoke imports — the live-`/proc` smoke is Linux-only (PK4).
#[cfg(target_os = "linux")]
use super::procfs::ProcDiskIo;
#[cfg(target_os = "linux")]
use super::DiskIoProvider;
#[cfg(target_os = "linux")]
use std::path::Path;

/// Host-format rows: `major minor name` + numeric fields (this kernel
/// prints 17; the upstream ABI runs from exactly 14 on old kernels to
/// 20 with discard/flush counters — E09 §3.1(b)). The defensive parse
/// takes the first 14 and ignores everything after. Output is
/// name-sorted. Field positions: f1 reads completed, f3 sectors read,
/// f6 ms doing I/O, f8 writes completed, f10 sectors written.
#[test]
fn parses_current_kernel_rows() {
    let table = "  8       16 sdb 69593 0 10063388 34052 15779 1526333 12336360 124606 0 39369 159303 0 0 0 0 67 645\n\
                 259       0 nvme0n1 132652772 792096 2447396234 234555053 6716684 4820390 \
                 1010804856 42096374 0 7817609 276912987 0 0 0 0 256812 261559\n";
    let rows = parse_diskstats_table(table);
    assert_eq!(rows.len(), 2);
    // Sorted by name: nvme0n1 < sdb regardless of kernel row order.
    assert_eq!(rows[0].name, "nvme0n1");
    assert_eq!(rows[1].name, "sdb");

    let nvme = &rows[0];
    assert_eq!(nvme.reads_completed, 132_652_772); // f1
    assert_eq!(nvme.sectors_read, 2_447_396_234); // f3
    assert_eq!(nvme.ms_doing_io, 4_820_390); // f6
    assert_eq!(nvme.writes_completed, 42_096_374); // f8
    assert_eq!(nvme.sectors_written, 7_817_609); // f10

    let sdb = &rows[1];
    assert_eq!(sdb.reads_completed, 69_593); // f1
    assert_eq!(sdb.sectors_read, 10_063_388); // f3
    assert_eq!(sdb.ms_doing_io, 1_526_333); // f6
    assert_eq!(sdb.writes_completed, 124_606); // f8
    assert_eq!(sdb.sectors_written, 39_369); // f10
}

/// Old-kernel rows carry exactly 14 numeric fields (no discards, no
/// flushes) — the defensive parse accepts them verbatim.
#[test]
fn parses_legacy_14_field_rows() {
    // f1=100 f2=10 f3=2000 f4=50 f5=0 f6=0 f7=0 f8=300 f9=0
    // f10=60 f11=0 f12=0 f13=0 f14=0  →  exactly 14 fields.
    let table = "  8       0 sda 100 10 2000 50 0 0 0 300 0 60 0 0 0 0\n";
    let rows = parse_diskstats_table(table);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "sda");
    assert_eq!(rows[0].reads_completed, 100); // f1
    assert_eq!(rows[0].sectors_read, 2_000); // f3
    assert_eq!(rows[0].ms_doing_io, 0); // f6
    assert_eq!(rows[0].writes_completed, 300); // f8
    assert_eq!(rows[0].sectors_written, 60); // f10
}

/// Defensive parse: short rows (< 14 numeric fields), non-numeric
/// fields and nameless rows are dropped; well-formed rows survive.
#[test]
fn drops_malformed_rows() {
    let table = "\
this is not a diskstats row
  8       0 sda 1 2 3 4 5 6 7 8 9 10 11 12 13 14
  8       1 sda1 1 2 3 four 5 6 7 8 9 10 11 12 13 14 15
  8       2
  8       3 sda3 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25
";
    let rows = parse_diskstats_table(table);
    assert_eq!(
        rows.len(),
        2,
        "junk row, non-numeric row and short row dropped"
    );
    assert_eq!(rows[0].name, "sda");
    assert_eq!(rows[1].name, "sda3");
    // sda: exactly 14 fields (1..14) → f1=1, f3=3, f6=6, f8=8, f10=10.
    assert_eq!(rows[0].reads_completed, 1);
    assert_eq!(rows[0].sectors_written, 10);
    // sda3: 19 fields (7..25), extras ignored → f1=7, f10=16.
    assert_eq!(rows[1].reads_completed, 7);
    assert_eq!(rows[1].sectors_written, 16);
}

/// Empty/whitespace tables yield no rows, never a panic.
#[test]
fn empty_table_yields_no_rows() {
    assert!(parse_diskstats_table("").is_empty());
    assert!(parse_diskstats_table("\n   \n").is_empty());
    assert!(parse_diskstats_line("  8  0").is_none());
}

/// DD2 smoke on real hosts: the live `/proc/diskstats` table parses
/// into non-empty, sorted, well-formed counters (skipped where the
/// file is not mounted — containers/chroots).
#[cfg(target_os = "linux")]
#[test]
fn proc_disk_io_smoke_on_real_hosts() {
    if !Path::new("/proc/diskstats").exists() {
        return;
    }
    let counters = ProcDiskIo.sample_counters();
    assert!(!counters.is_empty(), "host must report block devices");
    let mut names: Vec<&str> = counters.iter().map(|c| c.name.as_str()).collect();
    let sorted = names.clone();
    names.sort();
    assert_eq!(names, sorted, "counters must be name-sorted");
    assert!(names.iter().all(|name| !name.is_empty()));
}
