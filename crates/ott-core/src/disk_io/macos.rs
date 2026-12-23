//! macOS per-disk I/O counters via the IOKit `IOBlockStorageDriver`
//! "Statistics" dictionary (CG5, `XPLAT_COLLECTORS.md` §4) — the same
//! source `iostat -d` reads, unprivileged and zero-shell.
//!
//! Join (pinned against `apple-oss-distributions/system_cmds/iostat.c`,
//! the Apple-blessed consumer): iterate whole-disk `IOMedia` entries
//! (`Whole == true`, `disk*` BSD name), take the entry's IOService-plane
//! parent — `iostat` proves with `IOObjectConformsTo` that it is the
//! `IOBlockStorageDriver` — and read that driver's `Statistics` sub-
//! dictionary. The row name is the media's BSD name (`disk0`, …), the
//! exact join key the DD1 macOS inventory produces, so the deep-dive
//! ring lights up with zero UI change.
//!
//! Keys and units are pinned against `IOStorageFamily/
//! IOBlockStorageDriver.h` + `.cpp` (CG5 corrections to CG3 §4's sketch
//! — recorded in `XPLAT_COLLECTORS.md` §10): the statistic keys are the
//! **spaced** `"Bytes (Read)"` / `"Operations (Write)"` forms, and the
//! time keys (`"Total Time (Read/Write)"`) are cumulative per-request
//! service time in **nanoseconds** (`addToBytesTransferred`'s
//! `absolutetime_to_nanoseconds` path). `DiskIoCounters` counts 512-B
//! sectors, so bytes divide by 512 and ns divide by 1e6 for `ms_doing_io`
//! (the busy-% proxy: summed service time, clamped 0–100 % by `rates()`
//! — overlapping NVMe commands can over-count, never under-state).
//!
//! Any missing/negative counter drops the row (the Linux parser's
//! malformed-row posture — never a fabricated zero); an unreadable
//! registry yields an empty list (the container seam).

// Off-macOS the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::DiskIoCounters;

/// IOKit class names + property keys (pinned: `IOBlockStorageDriver.h`
/// constants, `IOMedia.h` keys, the `"BSD Name"` literal — the same
/// set the DD1 macOS walk uses).
const CLASS_IOMEDIA: &str = "IOMedia";
const CLASS_BLOCK_DRIVER: &str = "IOBlockStorageDriver";
const KEY_BSD_NAME: &str = "BSD Name";
const KEY_WHOLE: &str = "Whole";
const KEY_STATISTICS: &str = "Statistics";
const KEY_BYTES_READ: &str = "Bytes (Read)";
const KEY_BYTES_WRITTEN: &str = "Bytes (Write)";
const KEY_OPS_READ: &str = "Operations (Read)";
const KEY_OPS_WRITTEN: &str = "Operations (Write)";
const KEY_TOTAL_READ_NS: &str = "Total Time (Read)";
const KEY_TOTAL_WRITE_NS: &str = "Total Time (Write)";
/// `DiskIoCounters` byte counters are 512-B sectors (the DD2 contract).
const SECTOR_BYTES: u64 = 512;
/// Nanoseconds per millisecond (`Total Time` is cumulative ns).
const NS_PER_MS: u64 = 1_000_000;

/// Per-disk I/O counters backed by the `IOBlockStorageDriver` registry
/// walk (CG5).
///
/// Zero shell, zero new crates. Unreadable registry → empty counter
/// list (the DD2 container seam); whole-disk rows only — partitions
/// share their whole disk's driver counters, so per-partition rows
/// would double-count.
pub struct MacOsDiskIo;

#[cfg(target_os = "macos")]
impl super::DiskIoProvider for MacOsDiskIo {
    fn sample_counters(&mut self) -> Vec<DiskIoCounters> {
        scan_block_io()
    }
}

/// One driver's extracted `Statistics` fields — plain values so the
/// mapping below stays pure and fixture-testable on every OS.
#[derive(Debug, Default, Clone)]
pub(super) struct StatsFields {
    pub bytes_read: Option<i64>,
    pub bytes_written: Option<i64>,
    pub ops_read: Option<i64>,
    pub ops_written: Option<i64>,
    pub total_read_ns: Option<i64>,
    pub total_write_ns: Option<i64>,
}

/// Map one driver's statistics onto a whole-disk [`DiskIoCounters`]
/// (pure — fixture tested everywhere). `None` when any of the six
/// counters is absent or negative: a partial/garbage dictionary drops
/// the row instead of fabricating a zero (E09 §5 rule 1).
pub(super) fn counters_from_stats(name: String, fields: &StatsFields) -> Option<DiskIoCounters> {
    let bytes_read = non_negative(fields.bytes_read)?;
    let bytes_written = non_negative(fields.bytes_written)?;
    let ops_read = non_negative(fields.ops_read)?;
    let ops_written = non_negative(fields.ops_written)?;
    let read_ns = non_negative(fields.total_read_ns)?;
    let write_ns = non_negative(fields.total_write_ns)?;
    Some(DiskIoCounters {
        name,
        reads_completed: ops_read as u64,
        writes_completed: ops_written as u64,
        sectors_read: (bytes_read as u64) / SECTOR_BYTES,
        sectors_written: (bytes_written as u64) / SECTOR_BYTES,
        ms_doing_io: ((read_ns + write_ns) as u64) / NS_PER_MS,
    })
}

/// Negative/garbage counters → `None` (the row drops; never a wrap).
fn non_negative(value: Option<i64>) -> Option<i64> {
    value.filter(|&v| v >= 0)
}

// --- macOS-only: the live registry walk -----------------------------------

#[cfg(target_os = "macos")]
fn scan_block_io() -> Vec<DiskIoCounters> {
    use crate::xplat::{io_object_release, ServiceIterator};
    let Some(iterator) = ServiceIterator::new(CLASS_IOMEDIA) else {
        return Vec::new();
    };
    let mut rows: Vec<DiskIoCounters> = Vec::new();
    for entry in iterator {
        if let Some(counters) = counters_for_media(entry) {
            rows.push(counters);
        }
        io_object_release(entry);
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// Whole-disk gate + driver-ancestor counters for one `IOMedia` entry.
/// `None` for non-whole media, non-`disk*` names, a missing driver
/// ancestor, or a malformed statistics dictionary (the row drops).
#[cfg(target_os = "macos")]
fn counters_for_media(entry: u32) -> Option<DiskIoCounters> {
    use crate::xplat::{io_conforms_to, io_object_release, io_parent_of};
    let (name, whole) = media_identity(entry);
    let is_whole_disk =
        whole == Some(true) && name.as_deref().is_some_and(|n| n.starts_with("disk"));
    if !is_whole_disk {
        return None;
    }
    // iostat's join: the media's IOService parent is the driver.
    let parent = io_parent_of(entry)?;
    let stats = io_conforms_to(parent, CLASS_BLOCK_DRIVER)
        .then(|| stats_of(parent))
        .flatten();
    io_object_release(parent);
    let name = name?;
    stats.and_then(|fields| counters_from_stats(name, &fields))
}

/// `(BSD name, Whole)` of one `IOMedia` entry (the DD1 identity keys).
#[cfg(target_os = "macos")]
fn media_identity(entry: u32) -> (Option<String>, Option<bool>) {
    use crate::xplat::{cf_dict_bool, cf_dict_string, cf_release, io_entry_properties};
    let Some(props) = io_entry_properties(entry) else {
        return (None, None);
    };
    let identity = (
        cf_dict_string(props, KEY_BSD_NAME),
        cf_dict_bool(props, KEY_WHOLE),
    );
    cf_release(props);
    identity
}

/// The six counters of one driver's nested `Statistics` dictionary
/// (owned by the entry's property snapshot — never released here).
#[cfg(target_os = "macos")]
fn stats_of(driver: u32) -> Option<StatsFields> {
    use crate::xplat::{cf_dict_i64, cf_dict_value, cf_release, io_entry_properties};
    let props = io_entry_properties(driver)?;
    let stats = cf_dict_value(props, KEY_STATISTICS)? as crate::xplat::CFDictionaryRef;
    let fields = StatsFields {
        bytes_read: cf_dict_i64(stats, KEY_BYTES_READ),
        bytes_written: cf_dict_i64(stats, KEY_BYTES_WRITTEN),
        ops_read: cf_dict_i64(stats, KEY_OPS_READ),
        ops_written: cf_dict_i64(stats, KEY_OPS_WRITTEN),
        total_read_ns: cf_dict_i64(stats, KEY_TOTAL_READ_NS),
        total_write_ns: cf_dict_i64(stats, KEY_TOTAL_WRITE_NS),
    };
    cf_release(props);
    Some(fields)
}
