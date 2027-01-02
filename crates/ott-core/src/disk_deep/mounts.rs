//! Live mount/usage join for the DD4 partition map (DF1): `/proc/self/
//! mounts` rows → [`PartitionUsage`], keyed by the same partition name
//! the DD1 sysfs scan emits.
//!
//! Root cause of the blank-partition report (DF1): the live provider had
//! no `sample_partition_usage` implementation, so the trait default
//! handed the map an empty join — every row degraded to `—` mount,
//! `—` fs and an empty usage track. This module is the missing sampler:
//!
//! - **Join key:** the mounts device column is the device special file
//!   (`/dev/nvme0n1p6`); stripping the `/dev/` prefix yields exactly the
//!   sysfs directory name the DD1 scan uses as `DiskPartition::name`.
//!   Nested `/dev/...` paths (`mapper/`, `disk/by-*`) and pseudo-devices
//!   (`tmpfs`, `overlay`, `udev`, …) drop through the same DD1
//!   allow-list ([`super::sysfs::classify`]) — LUKS/dm mounts degrade to
//!   `—` rather than guessing at the backing partition.
//! - **Usage grammar:** the v1/T38 percent — `used = capacity − f_bfree`,
//!   `pct = 100 · used / (used + f_bavail)` (df's `Used` excludes
//!   reserved blocks) — from one `statvfs` syscall per mounted row
//!   (existing `libc` dep; zero shell, zero new crates). A failed
//!   statvfs keeps mount + fs and drops only `usage_pct` (per-field
//!   degrade, E09 §5 rule 1).
//! - **Escapes:** the mounts(5) octal escapes (`\040` space, `\011` tab,
//!   `\012` newline, `\134` backslash) decode in the mount/fs fields, so
//!   space-bearing mount points join honestly.
//!
//! The parser is pure `&str` code (fixture-tested anywhere, see
//! `mounts_tests`); only the live entry reads procfs and stats mount
//! points (`cfg(target_os = "linux")` — non-Linux samples an empty join).

// Off-Linux the empty stub below is the only production consumer, so the
// portable parser has no production caller there — the scoped allow keeps
// `clippy -D warnings` green on Windows/macOS without gating the parser
// out of the cross-platform test runs (same discipline as `sysfs`, PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::HashSet;
// procfs reader + statvfs join are Linux-only (the portable parser below
// is fixture-tested everywhere) — gating the imports keeps the
// Windows/macOS cross-checks warning-free.
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;

use super::PartitionUsage;

/// The kernel mount table (mounts(5)): `<device> <mount point> <fs type>
/// <super options> <dump> <pass>`.
const MOUNTS_PATH: &str = "/proc/self/mounts";

/// One parsed mounts row before the statvfs join.
pub(super) struct MountRow {
    /// `/dev/`-stripped partition name — the DD1 join key.
    pub(super) name: String,
    /// Decoded mount point.
    pub(super) mount: String,
    /// Filesystem type as the kernel reports it.
    pub(super) fs_type: String,
}

/// Live join: `/proc/self/mounts` → [`PartitionUsage`] rows (empty when
/// procfs is unreadable — the container/chroot seam).
#[cfg(target_os = "linux")]
pub(crate) fn live_partition_usage() -> Vec<PartitionUsage> {
    scan_partition_usage(Path::new(MOUNTS_PATH))
}

/// macOS live join: `getfsstat` → [`PartitionUsage`] rows (including APFS
/// snapshot `disk3s1s1` → `disk3s1` and container `disk3` aliases).
#[cfg(target_os = "macos")]
pub(crate) fn live_partition_usage() -> Vec<PartitionUsage> {
    super::macos_mounts::live_partition_usage()
}

/// Windows/other seam: no mount-usage join yet.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn live_partition_usage() -> Vec<PartitionUsage> {
    Vec::new()
}

/// Scan a mounts table into usage rows: parse, then `statvfs` each row's
/// mount point for the v1 percent. A failed statvfs (mount gone,
/// unreadable) keeps mount + fs and drops only the percent — never the
/// whole row (E09 §5 rule 1).
#[cfg(target_os = "linux")]
pub(crate) fn scan_partition_usage(mounts_path: &Path) -> Vec<PartitionUsage> {
    let Ok(text) = fs::read_to_string(mounts_path) else {
        return Vec::new();
    };
    parse_mounts(&text)
        .into_iter()
        .map(|row| {
            let usage_pct = statvfs_usage(Path::new(&row.mount)).map(|(capacity, free, avail)| {
                let used = capacity.saturating_sub(free);
                let usable = used.saturating_add(avail);
                if usable > 0 {
                    (used as f32 / usable as f32) * 100.0
                } else {
                    0.0
                }
            });
            PartitionUsage {
                name: row.name,
                mount: Some(row.mount),
                fs_type: Some(row.fs_type),
                usage_pct,
            }
        })
        .collect()
}

/// Parse a mounts table into allow-listed join rows: keep `/dev/<block>`
/// rows whose basename passes the DD1 allow-list, decode the mounts(5)
/// escapes, keep the first mount of a device (bind-mount duplicates) and
/// drop junk lines — never a panic.
pub(super) fn parse_mounts(text: &str) -> Vec<MountRow> {
    let mut rows: Vec<MountRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for line in text.lines() {
        let mut cols = line.split(' ');
        let (Some(device), Some(mount), Some(fs_type)) = (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let Some(name) = partition_name(device) else {
            continue;
        };
        if !seen.insert(name.clone()) {
            continue;
        }
        rows.push(MountRow {
            name,
            mount: unescape_field(mount),
            fs_type: unescape_field(fs_type),
        });
    }
    rows
}

/// Join key from a mounts device column: `/dev/` prefix stripped, nested
/// paths (`/dev/mapper/…`, `/dev/disk/by-*`) rejected — they name logical
/// volumes, not physical partitions — and the basename held to the DD1
/// allow-list ([`super::sysfs::classify`]).
pub(super) fn partition_name(device: &str) -> Option<String> {
    let base = device.strip_prefix("/dev/")?;
    if base.contains('/') {
        return None;
    }
    super::sysfs::classify(base)
        .is_some()
        .then(|| base.to_owned())
}

/// Decode a mounts(5) field: the octal escapes `\040` (space), `\011`
/// (tab), `\012` (newline) and `\134` (backslash) become their
/// characters; a malformed trailing escape stays verbatim (never a
/// panic).
pub(super) fn unescape_field(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let octal: String = chars.by_ref().take(3).collect();
        match u32::from_str_radix(&octal, 8).ok().and_then(char::from_u32) {
            Some(decoded) if octal.len() == 3 => out.push(decoded),
            _ => {
                out.push('\\');
                out.push_str(&octal);
            }
        }
    }
    out
}

/// `statvfs` a mount point → `(capacity, free, available)` bytes:
/// `f_blocks × f_frsize`, `f_bfree × f_frsize` (free *including*
/// reserved — df's `Used` subtracts exactly this) and `f_bavail ×
/// f_frsize` (unprivileged free). `None` when the syscall fails.
#[cfg(target_os = "linux")]
fn statvfs_usage(mount: &Path) -> Option<(u64, u64, u64)> {
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;

    let path = std::ffi::CString::new(mount.as_os_str().as_bytes()).ok()?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `stat` a valid out param; libc
    // fills the struct completely before returning.
    let rc = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    // SAFETY: rc == 0 means the out param is fully initialized.
    let stat = unsafe { stat.assume_init() };
    let frsize = u128::from(stat.f_frsize);
    let bytes = |blocks: libc::fsblkcnt_t| {
        frsize
            .saturating_mul(u128::from(blocks))
            .try_into()
            .unwrap_or(u64::MAX)
    };
    Some((
        bytes(stat.f_blocks),
        bytes(stat.f_bfree),
        bytes(stat.f_bavail),
    ))
}
