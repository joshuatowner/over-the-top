//! Disk partition telemetry: the v1 `PartitionInfo` port plus the v1
//! `diskRows.tsx` filter/sort pipeline over raw mounted-filesystem rows.

/// M4: the macOS APFS duplicate-volume dedup + system-helper mount
/// filter (pure, fixture-tested on every OS; called by
/// `sysinfo_provider::sample_disks` under `#[cfg(target_os = "macos")]`).
pub(crate) mod macos;

/// SA4: filesystem inode counts from one `statvfs` (`f_files` total /
/// `f_ffree` free) — the same syscall that feeds [`RawPartition::free`],
/// so inode telemetry costs zero extra syscalls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InodeCounts {
    /// Total inodes the filesystem tracks (`f_files`).
    pub total: u64,
    /// Free inodes (`f_ffree`).
    pub free: u64,
}

/// A raw mounted-filesystem row before v1 filtering: what a provider
/// (sysinfo `Disk` or the mock table) hands to [`build_partitions`].
#[derive(Debug, Clone, PartialEq)]
pub struct RawPartition {
    /// Device path as the OS reports it (e.g. `/dev/sdb2`; on macOS the
    /// volume name, e.g. `Macintosh HD` — sysinfo 0.40.5 maps
    /// `Disk::name()` from `kCFURLVolumeNameKey`).
    pub name: String,
    /// Mount point as the OS reports it (e.g. `/`, `/System/Volumes/Data`,
    /// `/mnt/data`; empty when the provider cannot read one). M4: the
    /// macOS dedup stage keys the system-helper filter and the
    /// user-facing survivor preference off it.
    pub mount_point: String,
    /// Filesystem type (empty when the provider cannot read one).
    pub fs_type: String,
    /// Total capacity in bytes.
    pub capacity: u64,
    /// Free/available space in bytes (statvfs `f_bavail`).
    pub available: u64,
    /// Free space in bytes *including* reserved blocks (statvfs `f_bfree`),
    /// what `df` subtracts for its `Used` column; `None` when unreadable,
    /// in which case [`build_partitions`] falls back to `available`.
    pub free: Option<u64>,
    /// SA4: inode counts from the same statvfs sample; `None` when the
    /// sample failed or the filesystem reports no inodes (`f_files == 0`,
    /// e.g. pseudo-FS) — [`PartitionInfo::inodes_pct`] then stays `None`
    /// and its alert rule stays dormant.
    pub inodes: Option<InodeCounts>,
}

/// One display-ready partition row (v1 `src/ts/data/disk.ts` `PartitionInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct PartitionInfo {
    /// Device name with the `/dev/` prefix stripped (v1 `filterName`).
    pub label: String,
    /// Filesystem type (v1 `fsType`).
    pub fs_type: String,
    /// Total capacity in bytes (v1 `capacity`).
    pub capacity: u64,
    /// Used bytes, `capacity - free` (v1 `usage` = df's `Used`, reserved
    /// blocks excluded; falls back to `capacity - available`).
    pub usage: u64,
    /// Used percent 0..=100 (v1 `usagePercent`).
    pub usage_percent: f32,
    /// SA4: inode usage percent 0..=100 — `100 · (total − free) / total`
    /// over the statvfs [`InodeCounts`]; `None` when the filesystem
    /// reports no inodes or the sample failed (the `DiskInodesPct`
    /// alert row stays dormant).
    pub inodes_pct: Option<f32>,
}

/// Port of the v1 `diskRows.tsx` / `diskDisplay.tsx` pipeline: drop rows with
/// neither filesystem type nor usage (v1 `partition.fsType || partition.usage`),
/// then sort by capacity desc with usage desc as tie-break (v1 `sortDisks`).
pub fn build_partitions(raw: Vec<RawPartition>) -> Vec<PartitionInfo> {
    let mut rows: Vec<PartitionInfo> = raw
        .into_iter()
        .map(|r| {
            // v1/df `Used` = capacity − free (reserved blocks excluded);
            // without a free reading fall back to capacity − available.
            let free = r.free.unwrap_or(r.available);
            let usage = r.capacity.saturating_sub(free);
            // v1 `usagePercent` = 100 · used / (used + available).
            let usable = usage.saturating_add(r.available);
            let usage_percent = if usable > 0 {
                (usage as f32 / usable as f32) * 100.0
            } else {
                0.0
            };
            // SA4: inode usage % from the same statvfs sample — a
            // zero-inode filesystem (f_files == 0) or a missing sample
            // stays None (the alert row stays dormant, never a false 0).
            let inodes_pct = r.inodes.and_then(|i| {
                if i.total > 0 {
                    let used = i.total.saturating_sub(i.free);
                    Some((used as f32 / i.total as f32) * 100.0)
                } else {
                    None
                }
            });
            PartitionInfo {
                label: r.name.strip_prefix("/dev/").unwrap_or(&r.name).to_owned(),
                fs_type: r.fs_type,
                capacity: r.capacity,
                usage,
                usage_percent,
                inodes_pct,
            }
        })
        .filter(|p| !p.fs_type.is_empty() || p.usage > 0)
        .collect();
    // v1 `sortDisks`: capacity desc, usage desc on ties (stable sort keeps
    // the OS mount order for full ties, mirroring modern JS sort stability).
    rows.sort_by(|a, b| b.capacity.cmp(&a.capacity).then(b.usage.cmp(&a.usage)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, fs_type: &str, capacity: u64, available: u64) -> RawPartition {
        RawPartition {
            name: name.to_owned(),
            // The v1 filter/sort pipeline never reads the mount point —
            // only the M4 macOS dedup stage does (its own fixtures fill
            // it in).
            mount_point: String::new(),
            fs_type: fs_type.to_owned(),
            capacity,
            available,
            free: None,
            inodes: None,
        }
    }

    /// Same as [`raw`] but with a statvfs `f_bfree` reading.
    fn raw_with_free(
        name: &str,
        fs_type: &str,
        capacity: u64,
        available: u64,
        free: u64,
    ) -> RawPartition {
        RawPartition {
            free: Some(free),
            ..raw(name, fs_type, capacity, available)
        }
    }

    /// SA4: same as [`raw`] but with statvfs inode counts.
    fn raw_with_inodes(
        name: &str,
        fs_type: &str,
        capacity: u64,
        available: u64,
        inodes: InodeCounts,
    ) -> RawPartition {
        RawPartition {
            inodes: Some(inodes),
            ..raw(name, fs_type, capacity, available)
        }
    }

    /// v1 `filterName`: `/dev/` stripped; non-device names kept verbatim.
    #[test]
    fn label_strips_dev_prefix() {
        let rows = build_partitions(vec![
            raw("/dev/sdb2", "fuseblk", 100, 0),
            raw("tmpfs", "tmpfs", 100, 0),
        ]);
        assert_eq!(rows[0].label, "sdb2");
        assert_eq!(rows[1].label, "tmpfs");
    }

    /// v1 `partition.fsType || partition.usage`: rows with neither are
    /// dropped; either one alone keeps the row.
    #[test]
    fn filter_requires_fs_type_or_usage() {
        let rows = build_partitions(vec![
            raw("/dev/empty", "", 0, 0),          // dropped
            raw("/dev/used", "", 500, 100),       // kept: usage > 0
            raw("/dev/fsless", "ext4", 500, 500), // kept: fs type present
        ]);
        assert_eq!(
            rows.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["used", "fsless"]
        );
    }

    /// v1 `sortDisks`: capacity desc, usage desc tie-break; `usage` is
    /// `capacity - available` and the percent is derived from it.
    #[test]
    fn sort_capacity_desc_then_usage_desc() {
        let rows = build_partitions(vec![
            raw("/dev/small", "ext4", 500, 100),     // usage 400
            raw("/dev/big_low", "ext4", 1_000, 900), // usage 100
            raw("/dev/big_high", "ext4", 1_000, 0),  // usage 1000
        ]);
        assert_eq!(
            rows.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            ["big_high", "big_low", "small"]
        );
        let big = &rows[0];
        assert_eq!(big.usage, 1_000);
        assert!((big.usage_percent - 100.0).abs() < f32::EPSILON);
        assert!((rows[2].usage_percent - 80.0).abs() < 1e-4);
    }

    /// Zero-capacity rows must not divide by zero.
    #[test]
    fn zero_capacity_is_safe() {
        let rows = build_partitions(vec![raw("/dev/zero", "ext4", 0, 0)]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].usage_percent, 0.0);
        assert_eq!(rows[0].usage, 0);
    }

    /// T38: with a statvfs `f_bfree` reading, usage is df's `Used`
    /// (capacity − free, reserved excluded) and the percent is v1's
    /// `used / (used + available)` — not `usage / capacity`.
    #[test]
    fn reserved_blocks_follow_df_used_and_v1_percent() {
        // 1000 GB fs, 400 GB user-available, 500 GB truly free (100 reserved).
        let rows = build_partitions(vec![raw_with_free("/dev/res", "ext4", 1000, 400, 500)]);
        assert_eq!(rows[0].usage, 500, "capacity - free, reserved excluded");
        // v1: 100 · 500 / (500 + 400) ≈ 55.56, not 500/1000 = 50.
        assert!((rows[0].usage_percent - 55.5556).abs() < 1e-3);
    }

    /// SA4: inode usage % = 100 · (total − free) / total over the statvfs
    /// counts; a filesystem reporting zero inodes (or no sample) stays
    /// `None` — the `DiskInodesPct` alert row stays dormant, never a
    /// false 0 %.
    #[test]
    fn inode_percent_computes_and_degrades() {
        let rows = build_partitions(vec![
            raw_with_inodes(
                "/dev/a",
                "ext4",
                1000,
                500,
                InodeCounts {
                    total: 1000,
                    free: 750,
                },
            ),
            raw_with_inodes(
                "/dev/b",
                "ext4",
                1000,
                500,
                InodeCounts { total: 0, free: 0 },
            ),
            raw("/dev/c", "ext4", 1000, 500),
        ]);
        assert!((rows[0].inodes_pct.unwrap() - 25.0).abs() < 1e-4);
        assert_eq!(rows[1].inodes_pct, None, "zero-inode fs stays dormant");
        assert_eq!(rows[2].inodes_pct, None, "missing sample stays dormant");
        // A fully-exhausted inode table reads 100, not a divide-by-zero.
        let full = build_partitions(vec![raw_with_inodes(
            "/dev/full",
            "ext4",
            1000,
            500,
            InodeCounts {
                total: 512,
                free: 0,
            },
        )]);
        assert!((full[0].inodes_pct.unwrap() - 100.0).abs() < 1e-4);
    }
}

/// M4: the macOS dedup/filter contract tests (sibling-module pattern,
/// see `network/route_tests.rs`).
#[cfg(test)]
mod macos_tests;
