//! DF5: the kernel uevent text format — the `PARTNAME` extraction
//! (research §3.3: `/sys/block/<disk>/<part>/uevent` is world-readable
//! and always present, the zero-privilege zero-shell source of the real
//! GPT partition name for **unmounted** partitions).
//!
//! Host-verified layout (kernel 7.3, Arch — `cat -A` on `sda1`): one
//! `KEY=value` line per row, LF-terminated, `PARTNAME` sitting between
//! `PARTN` and `PARTUUID` (position varies — the parser scans, never
//! indexes). GPT names are UTF-16 in the partition table and converted
//! by the kernel; a defensive trim keeps a stray trailing space (or CRLF
//! fixture) from leaking into the name, and an empty/whitespace value
//! degrades to `None` like every other missing field (E09 §5 rule 1).
//!
//! The parser is pure `&str` code (fixture-tested anywhere, see
//! `uevent_tests`); only [`read_partname`] touches the filesystem, and
//! its sole production caller is the DD1 sysfs scan.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::fs;
use std::path::Path;

/// The uevent key carrying the GPT partition name.
const PARTNAME_KEY: &str = "PARTNAME=";

/// Extract the `PARTNAME` value from a uevent blob: the first
/// `PARTNAME=` line, trimmed, empty → `None` (never a blank name).
pub(super) fn partname_from_uevent(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(PARTNAME_KEY))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// Read one partition directory's `uevent` and extract its `PARTNAME`
/// (missing file / missing key / blank value → `None`, never a panic).
pub(super) fn read_partname(part_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(part_dir.join("uevent")).ok()?;
    partname_from_uevent(&text)
}
