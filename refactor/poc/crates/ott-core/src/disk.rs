//! Disk partition telemetry: the v1 `PartitionInfo` port plus the v1
//! `diskRows.tsx` filter/sort pipeline over raw mounted-filesystem rows.

/// A raw mounted-filesystem row before v1 filtering: what a provider
/// (sysinfo `Disk` or the mock table) hands to [`build_partitions`].
#[derive(Debug, Clone, PartialEq)]
pub struct RawPartition {
    /// Device path as the OS reports it (e.g. `/dev/sdb2`).
    pub name: String,
    /// Filesystem type (empty when the provider cannot read one).
    pub fs_type: String,
    /// Total capacity in bytes.
    pub capacity: u64,
    /// Free/available space in bytes.
    pub available: u64,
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
    /// Used bytes, `capacity - available` (v1 `usage`).
    pub usage: u64,
    /// Used percent 0..=100 (v1 `usagePercent`).
    pub usage_percent: f32,
}

/// Port of the v1 `diskRows.tsx` / `diskDisplay.tsx` pipeline: drop rows with
/// neither filesystem type nor usage (v1 `partition.fsType || partition.usage`),
/// then sort by capacity desc with usage desc as tie-break (v1 `sortDisks`).
pub fn build_partitions(raw: Vec<RawPartition>) -> Vec<PartitionInfo> {
    let mut rows: Vec<PartitionInfo> = raw
        .into_iter()
        .map(|r| {
            let usage = r.capacity.saturating_sub(r.available);
            let usage_percent = if r.capacity > 0 {
                (usage as f32 / r.capacity as f32) * 100.0
            } else {
                0.0
            };
            PartitionInfo {
                label: r.name.strip_prefix("/dev/").unwrap_or(&r.name).to_owned(),
                fs_type: r.fs_type,
                capacity: r.capacity,
                usage,
                usage_percent,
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
            fs_type: fs_type.to_owned(),
            capacity,
            available,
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
}
