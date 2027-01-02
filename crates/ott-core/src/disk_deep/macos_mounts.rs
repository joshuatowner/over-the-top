//! macOS live mount/usage join for the DD4 partition map (`getfsstat` →
//! [`PartitionUsage`], zero shell, zero new crates).
//!
//! Root cause of the macOS "everything FREE + cannot run File Usage" bug:
//! `mounts::live_partition_usage()` previously returned `Vec::new()` on
//! non-Linux, leaving every macOS partition with `mount = None`,
//! `fs_type = None`, and `usage_pct = None`.
//!
//! On macOS, a single `getfsstat(..., MNT_NOWAIT)` walk returns every
//! mounted filesystem's `f_mntfromname` (`/dev/disk3s1s1`, `/dev/disk3s5`),
//! `f_mntonname` (`/`, `/System/Volumes/Data`), `f_fstypename` (`apfs`),
//! and block counts (`f_blocks`, `f_bfree`, `f_bavail`).
//!
//! APFS snapshot alias handling: Catalina+ mounts `/` from a sealed APFS
//! snapshot device (`/dev/disk3s1s1`), whereas IOKit `IOMedia` lists the
//! volume partition as `disk3s1` (two-segment `disk<N>s<M>`). When a
//! snapshot mount has no direct parent-volume row, [`build_usage_rows`]
//! also aliases it onto `disk3s1` (and container base `disk3` when a
//! synthesized APFS container attaches as a partition under `disk0`),
//! preferring `/` or `/System/Volumes/Data` over auxiliary system mounts.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::HashSet;

use super::PartitionUsage;

/// One raw `statfs` entry extracted for pure, cross-platform testing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StatfsRow {
    /// `/dev/`-stripped BSD device name (`disk3s1s1`, `disk3s5`, `disk4s1`).
    pub bsd_name: String,
    /// Mount point path (`/`, `/System/Volumes/Data`, `/Volumes/Backup`).
    pub mount_point: String,
    /// Filesystem type (`apfs`, `msdos`, `exfat`, …).
    pub fs_type: String,
    /// Total data blocks (`f_blocks`).
    pub blocks: u64,
    /// Free blocks (`f_bfree`).
    pub bfree: u64,
    /// Free blocks available to unprivileged users (`f_bavail`).
    pub bavail: u64,
}

/// Compute the honest df-matched usage percentage from `statfs` block
/// counts: `used = blocks - bfree`, `usable = used + bavail`.
pub(super) fn statfs_usage_pct(blocks: u64, bfree: u64, bavail: u64) -> Option<f32> {
    if blocks == 0 {
        return None;
    }
    let used = blocks.saturating_sub(bfree);
    let usable = used.saturating_add(bavail);
    if usable > 0 {
        Some(((used as f64 / usable as f64) * 100.0).clamp(0.0, 100.0) as f32)
    } else {
        Some(0.0)
    }
}

/// If `bsd` is an APFS snapshot device (`disk<N>s<M>s<K>`, i.e. ≥ 2 `s<digits>`
/// suffixes), strip the trailing snapshot segment (`disk3s1s1` → `disk3s1`).
pub(super) fn strip_apfs_snapshot(bsd: &str) -> Option<&str> {
    let rest = bsd.strip_prefix("disk")?;
    let mut segs = rest.split('s');
    let disk_num = segs.next()?;
    let slice_num = segs.next()?;
    let snap_num = segs.next()?;
    if disk_num.is_empty()
        || !disk_num.bytes().all(|b| b.is_ascii_digit())
        || slice_num.is_empty()
        || !slice_num.bytes().all(|b| b.is_ascii_digit())
        || snap_num.is_empty()
        || !snap_num.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let prefix_len = "disk".len() + disk_num.len() + 1 + slice_num.len();
    Some(&bsd[..prefix_len])
}

/// Priority for choosing which mount wins when aliasing onto an APFS volume
/// or container base: `/` > `/System/Volumes/Data` > `/Volumes/*` > other.
fn mount_priority(mount: &str) -> u8 {
    if mount == "/" {
        3
    } else if mount == "/System/Volumes/Data" {
        2
    } else if mount.starts_with("/Volumes/") {
        1
    } else {
        0
    }
}

/// Build [`PartitionUsage`] rows from extracted `statfs` entries (pure —
/// fixture-tested on every OS):
/// 1. Emit every direct `/dev/disk*` mount (highest-priority mount wins if
///    the same BSD name appears more than once).
/// 2. For APFS snapshot mounts (`disk3s1s1` → `disk3s1`), emit a fallback
///    row for the parent volume `disk3s1` if it had no direct mount.
/// 3. For synthesized APFS containers (`disk3s*` → `disk3`), emit a
///    fallback row for `disk3` if it had no direct mount (covers the case
///    where `disk3` is attached as a partition under `disk0`).
pub(super) fn build_usage_rows(mut rows: Vec<StatfsRow>) -> Vec<PartitionUsage> {
    // Sort highest mount priority first so `/` and `/System/Volumes/Data`
    // claim volume/container aliases ahead of `/System/Volumes/VM` or Preboot.
    rows.sort_by(|a, b| {
        mount_priority(&b.mount_point)
            .cmp(&mount_priority(&a.mount_point))
            .then_with(|| a.bsd_name.cmp(&b.bsd_name))
    });

    let mut out: Vec<PartitionUsage> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Pass 1: direct BSD device names.
    for row in &rows {
        if !row.bsd_name.starts_with("disk") {
            continue;
        }
        if seen.insert(row.bsd_name.clone()) {
            out.push(to_usage(&row.bsd_name, row));
        }
    }

    // Pass 2: APFS snapshot parent-volume aliases (`disk3s1s1` → `disk3s1`).
    for row in &rows {
        if let Some(parent_vol) = strip_apfs_snapshot(&row.bsd_name) {
            if seen.insert(parent_vol.to_owned()) {
                out.push(to_usage(parent_vol, row));
            }
        }
    }

    // Pass 3: APFS container base aliases (`disk3s1s1` / `disk3s5` → `disk3`).
    for row in &rows {
        let base = super::macos::slice_base(&row.bsd_name);
        if base != row.bsd_name && base.starts_with("disk") && seen.insert(base.to_owned()) {
            out.push(to_usage(base, row));
        }
    }

    out
}

fn to_usage(name: &str, row: &StatfsRow) -> PartitionUsage {
    PartitionUsage {
        name: name.to_owned(),
        mount: Some(row.mount_point.clone()),
        fs_type: (!row.fs_type.is_empty()).then(|| row.fs_type.clone()),
        usage_pct: statfs_usage_pct(row.blocks, row.bfree, row.bavail),
    }
}

/// Live macOS partition usage sampler via `getfsstat(..., MNT_NOWAIT)`.
#[cfg(target_os = "macos")]
pub(crate) fn live_partition_usage() -> Vec<PartitionUsage> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count < 1 {
        return Vec::new();
    }
    let count = count as usize;
    let mut buf: Vec<libc::statfs> = Vec::with_capacity(count);
    buf.resize_with(count, || unsafe { std::mem::zeroed() });
    let Some(byte_size) = count.checked_mul(std::mem::size_of::<libc::statfs>()) else {
        return Vec::new();
    };
    let Ok(byte_size) = libc::c_int::try_from(byte_size) else {
        return Vec::new();
    };
    let filled = unsafe { libc::getfsstat(buf.as_mut_ptr(), byte_size, libc::MNT_NOWAIT) };
    if filled < 1 {
        return Vec::new();
    }
    let filled = (filled as usize).min(count);
    let raw: Vec<StatfsRow> = buf[..filled].iter().filter_map(statfs_row_of).collect();
    build_usage_rows(raw)
}

#[cfg(target_os = "macos")]
fn statfs_row_of(entry: &libc::statfs) -> Option<StatfsRow> {
    let from = unsafe { std::ffi::CStr::from_ptr(entry.f_mntfromname.as_ptr()) }.to_string_lossy();
    let to = unsafe { std::ffi::CStr::from_ptr(entry.f_mntonname.as_ptr()) }.to_string_lossy();
    let fs = unsafe { std::ffi::CStr::from_ptr(entry.f_fstypename.as_ptr()) }.to_string_lossy();
    let bsd = from.strip_prefix("/dev/")?;
    if bsd.is_empty() || to.is_empty() || !bsd.starts_with("disk") {
        return None;
    }
    Some(StatfsRow {
        bsd_name: bsd.to_owned(),
        mount_point: to.into_owned(),
        fs_type: fs.into_owned(),
        blocks: entry.f_blocks,
        bfree: entry.f_bfree,
        bavail: entry.f_bavail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apfs_snapshot_aliases_onto_volume_and_container() {
        let rows = vec![
            StatfsRow {
                bsd_name: "disk3s4".to_owned(),
                mount_point: "/System/Volumes/VM".to_owned(),
                fs_type: "apfs".to_owned(),
                blocks: 1000,
                bfree: 400,
                bavail: 400,
            },
            StatfsRow {
                bsd_name: "disk3s1s1".to_owned(),
                mount_point: "/".to_owned(),
                fs_type: "apfs".to_owned(),
                blocks: 1000,
                bfree: 350,
                bavail: 350,
            },
            StatfsRow {
                bsd_name: "disk3s5".to_owned(),
                mount_point: "/System/Volumes/Data".to_owned(),
                fs_type: "apfs".to_owned(),
                blocks: 1000,
                bfree: 350,
                bavail: 350,
            },
        ];
        let usage = build_usage_rows(rows);

        // Snapshot `disk3s1s1` aliases onto `disk3s1` with `/` + 65% usage.
        let vol = usage.iter().find(|u| u.name == "disk3s1").expect("disk3s1");
        assert_eq!(vol.mount.as_deref(), Some("/"));
        assert_eq!(vol.fs_type.as_deref(), Some("apfs"));
        assert!((vol.usage_pct.unwrap() - 65.0).abs() < 0.01);

        // Direct Data volume `disk3s5` keeps its own mount and usage.
        let data = usage.iter().find(|u| u.name == "disk3s5").expect("disk3s5");
        assert_eq!(data.mount.as_deref(), Some("/System/Volumes/Data"));
        assert!((data.usage_pct.unwrap() - 65.0).abs() < 0.01);

        // Synthesized container `disk3` aliases to `/` (highest priority), not VM.
        let container = usage.iter().find(|u| u.name == "disk3").expect("disk3");
        assert_eq!(container.mount.as_deref(), Some("/"));
        assert!((container.usage_pct.unwrap() - 65.0).abs() < 0.01);
    }

    #[test]
    fn strip_apfs_snapshot_handles_snapshots_and_ignores_plain_slices() {
        assert_eq!(strip_apfs_snapshot("disk3s1s1"), Some("disk3s1"));
        assert_eq!(strip_apfs_snapshot("disk10s2s4"), Some("disk10s2"));
        assert_eq!(strip_apfs_snapshot("disk3s1"), None);
        assert_eq!(strip_apfs_snapshot("disk3"), None);
    }
}
