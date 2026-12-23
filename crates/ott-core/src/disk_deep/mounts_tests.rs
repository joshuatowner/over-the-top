//! DF1 join tests: the `/proc/self/mounts` parser (portable fixture
//! strings) and the live `statvfs` scan (host-shaped fixture file),
//! pinned against the exact blank-partition mismatch — the live provider
//! used to hand the map an empty usage join, so every row degraded to
//! `—`. The join key under test: `/dev/nvme0n1p6` must emit exactly the
//! sysfs name `nvme0n1p6` that the DD1 scan and the DD4 `partition_rows`
//! join match on.

// `Path`/`PathBuf` only feed the Linux-gated live statvfs tests below —
// gating the imports keeps the Windows/macOS cross-checks warning-free
// (the `mounts` precedent).
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

use super::mounts::{parse_mounts, partition_name, unescape_field};

/// The host-verified mount table shape (DF1): real `/dev/*` partitions
/// join, pseudo-devices and dm/LUKS paths drop, and the first mount of a
/// device wins over bind duplicates.
#[test]
fn parse_mounts_joins_only_real_block_devices() {
    let text = "\
/dev/nvme0n1p6 / ext4 rw,relatime 0 0
tmpfs /dev/shm tmpfs rw,nosuid 0 0
/dev/sdc1 /boot vfat rw,relatime,fmask=0022 0 0
overlay /var/lib/docker/x/merged overlay rw,lowerdir=abc 0 0
/dev/mapper/luks-ab12 /home ext4 rw 0 0
/dev/sdb2 /data fuseblk rw,nosuid,nodev 0 0
/dev/sdb2 /mnt/bind ext4 rw 0 0
udev /dev devtmpfs rw 0 0
junk-line
";
    let rows = parse_mounts(text);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["nvme0n1p6", "sdc1", "sdb2"]);
    assert_eq!(rows[0].mount, "/");
    assert_eq!(rows[0].fs_type, "ext4");
    assert_eq!(rows[2].mount, "/data"); // first mount wins the dedup
}

/// The exact DF1 mismatch: the mounts device column `/dev/nvme0n1p6`
/// must emit the join key `nvme0n1p6` — byte-identical to the DD1 sysfs
/// scan's partition name; nested /dev paths and allow-list noise drop.
#[test]
fn partition_name_is_the_sysfs_join_key() {
    assert_eq!(
        partition_name("/dev/nvme0n1p6").as_deref(),
        Some("nvme0n1p6")
    );
    assert_eq!(partition_name("/dev/sdb2").as_deref(), Some("sdb2"));
    // A whole-disk filesystem is an honest (if join-less) row.
    assert_eq!(partition_name("/dev/sdc").as_deref(), Some("sdc"));
    // Nested /dev paths name logical volumes, not physical partitions.
    assert_eq!(partition_name("/dev/mapper/root"), None);
    assert_eq!(partition_name("/dev/disk/by-label/BOOT"), None);
    // Pseudo-devices and allow-list noise drop.
    assert_eq!(partition_name("tmpfs"), None);
    assert_eq!(partition_name("overlay"), None);
    assert_eq!(partition_name("/dev/loop0"), None);
    assert_eq!(partition_name(""), None);
}

/// mounts(5) octal escapes decode so space-bearing mount points join; a
/// malformed trailing escape stays verbatim (never a panic).
#[test]
fn unescape_field_decodes_mounts_escapes() {
    assert_eq!(unescape_field("/mnt/my\\040disk"), "/mnt/my disk");
    assert_eq!(unescape_field("/a\\011b\\134c"), "/a\tb\\c");
    assert_eq!(unescape_field("plain"), "plain");
    assert_eq!(unescape_field("/trunc\\4"), "/trunc\\4");
}

/// The live scan (DF1): a host-shaped fixture table stats real mount
/// points — the joined row carries the sysfs join key, the mount, the fs
/// and a real percent; a gone mount degrades to `usage_pct: None` while
/// keeping mount + fs (per-field, never per-view).
#[cfg(target_os = "linux")]
#[test]
fn scan_partition_usage_stats_and_degrades() {
    let path = temp_mounts_file(
        "/dev/nvme0n1p6 / ext4 rw,relatime 0 0\n\
         /dev/sda9 /ott-no-such-mount ext4 rw 0 0\n",
    );
    let rows = super::mounts::scan_partition_usage(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(rows.len(), 2);
    let root = &rows[0];
    assert_eq!(root.name, "nvme0n1p6"); // the exact DF1 join key
    assert_eq!(root.mount.as_deref(), Some("/"));
    assert_eq!(root.fs_type.as_deref(), Some("ext4"));
    let pct = root.usage_pct.expect("statvfs(/) must answer");
    assert!((0.0..=100.0).contains(&pct));
    let gone = &rows[1];
    assert_eq!(gone.name, "sda9");
    assert_eq!(gone.mount.as_deref(), Some("/ott-no-such-mount"));
    assert_eq!(gone.usage_pct, None); // statvfs fails → percent only drops
}

/// An unreadable mount table (container/chroot seam) is empty, never a
/// panic.
#[cfg(target_os = "linux")]
#[test]
fn scan_partition_usage_unreadable_is_empty() {
    assert!(super::mounts::scan_partition_usage(Path::new("/nonexistent/mounts")).is_empty());
}

/// Unique per-test temp file for the fixture mount tables (only the
/// Linux-gated live-scan tests call it — gated to keep the cross-checks
/// warning-free).
#[cfg(target_os = "linux")]
fn temp_mounts_file(content: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "ott_mounts_fixture_{}_{}",
        std::process::id(),
        line!()
    ));
    std::fs::write(&path, content).expect("write mounts fixture");
    path
}
