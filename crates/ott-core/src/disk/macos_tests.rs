//! M4 contract tests: the macOS system-helper mount filter and the APFS
//! container-collapse dedup ([`super::macos`]) — pure rules pinned on
//! every OS (the `battery/macos_tests.rs` pattern). The live dedup only
//! runs inside `sample_disks` under `#[cfg(target_os = "macos")]`.

use super::macos::{container_number, dedup_apfs_mounts, is_helper_mount, survivor_rank};
use super::RawPartition;

/// One raw mount row: the fields the dedup stage reads (name/mount/fs/
/// capacity — DF2 dropped `available` from the container key because it
/// drifts between statfs calls); `free`/`inodes` stay `None` unless a
/// test sets them (the survivor must keep whatever it carries).
fn row(name: &str, mount: &str, fs: &str, capacity: u64, available: u64) -> RawPartition {
    RawPartition {
        name: name.to_owned(),
        mount_point: mount.to_owned(),
        fs_type: fs.to_owned(),
        capacity,
        available,
        free: None,
        inodes: None,
    }
}

/// The labels of the surviving rows, in output order.
fn labels(rows: Vec<RawPartition>) -> Vec<String> {
    dedup_apfs_mounts(rows)
        .into_iter()
        .map(|r| r.name)
        .collect()
}

/// The system-helper mounts only: everything drops — no helper row may
/// survive as a collapse-group representative (the filter runs BEFORE
/// the dedup, so a container whose only mounts are helpers vanishes
/// entirely instead of showing one bogus bar).
#[test]
fn helper_mounts_drop_without_a_survivor_row() {
    let out = dedup_apfs_mounts(vec![
        row("VM", "/System/Volumes/VM", "apfs", 500, 250),
        row("Preboot", "/System/Volumes/Preboot", "apfs", 500, 250),
        row("Update", "/System/Volumes/Update", "apfs", 500, 250),
        row("xarts", "/System/Volumes/xarts", "apfs", 500, 250),
        row("iSCPreboot", "/System/Volumes/iSCPreboot", "apfs", 500, 250),
        row("Hardware", "/System/Volumes/Hardware", "apfs", 500, 250),
        row("Recovery", "/System/Volumes/Recovery", "apfs", 500, 250),
        row("vm", "/private/var/vm", "apfs", 500, 250),
        row("tm", "/Volumes/.timemachineA1B2C3D4", "apfs", 500, 250),
    ]);
    assert!(out.is_empty(), "helper mounts must never surface: {out:?}");
}

/// The helper match is case-insensitive (Apple filesystems default to
/// case-insensitive) — and the user-facing `/System/Volumes/Data` is
/// NOT a helper (it is the preferred survivor).
#[test]
fn helper_match_is_case_insensitive_and_spares_data_volume() {
    for mount in [
        "/system/volumes/vm",
        "/SYSTEM/VOLUMES/PREBOOT",
        "/Private/var/vm",
        "/volumes/.timemachineFF00",
    ] {
        assert!(is_helper_mount(mount), "{mount} must be a helper mount");
    }
    for mount in [
        "/",
        "/System/Volumes/Data",
        "/System/Volumes",
        "/private/var",
        "/Volumes/External",
    ] {
        assert!(!is_helper_mount(mount), "{mount} must survive");
    }
    // An empty mount point (provider could not read one) is not a helper.
    assert!(!is_helper_mount(""));
}

/// The sealed-system pair + a user-created volume in the same container
/// (identical container capacity/available) collapse to ONE row — the
/// `/` root wins the preference.
#[test]
fn sealed_pair_and_user_volume_collapse_to_root() {
    let out = dedup_apfs_mounts(vec![
        row(
            "Macintosh HD",
            "/",
            "apfs",
            494_384_795_648,
            120_000_000_000,
        ),
        row(
            "Macintosh HD",
            "/System/Volumes/Data",
            "apfs",
            494_384_795_648,
            120_000_000_000,
        ),
        row(
            "workplace",
            "/Volumes/workplace",
            "apfs",
            494_384_795_648,
            120_000_000_000,
        ),
    ]);
    assert_eq!(out.len(), 1, "one bar per APFS container");
    assert_eq!(out[0].mount_point, "/");
    assert_eq!(out[0].name, "Macintosh HD");
}

/// Without `/`, the data volume is the preferred survivor over a user
/// volume (rank 1 beats rank 2).
#[test]
fn data_volume_preferred_when_root_absent() {
    let out = dedup_apfs_mounts(vec![
        row("workplace", "/Volumes/workplace", "apfs", 500, 250),
        row("Macintosh HD", "/System/Volumes/Data", "apfs", 500, 250),
    ]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].mount_point, "/System/Volumes/Data");
}

/// Ranks: `/` (0) < `/System/Volumes/Data` (1) < anything else (2),
/// case-insensitively for the data volume.
#[test]
fn survivor_ranks_order_the_preferred_mounts() {
    assert!(survivor_rank("/") < survivor_rank("/System/Volumes/Data"));
    assert!(survivor_rank("/System/Volumes/Data") < survivor_rank("/Volumes/x"));
    assert_eq!(
        survivor_rank("/SYSTEM/VOLUMES/DATA"),
        survivor_rank("/System/Volumes/Data")
    );
    assert_eq!(survivor_rank("/Volumes/a"), survivor_rank("/Volumes/b"));
}

/// Distinct capacities stay distinct containers (never merged) — the
/// capacity half of the group key still separates real containers.
#[test]
fn distinct_capacities_stay_separate() {
    let out = dedup_apfs_mounts(vec![
        row("SSD-A", "/Volumes/a", "apfs", 500, 250),
        row("SSD-B", "/Volumes/b", "apfs", 499, 250), // other capacity
        row("SSD-C", "/Volumes/c", "apfs", 501, 249), // other capacity
    ]);
    assert_eq!(labels(out), ["SSD-A", "SSD-B", "SSD-C"]);
}

/// DF2: the intermittent duplicate-row fix — sibling volumes of ONE
/// container are statfs'd microseconds apart on a live filesystem, so
/// `available` drifts by a few KB between the calls; the old
/// `(capacity, available)` pair key intermittently failed to match and
/// split one container into duplicate `Macintosh HD` rows. Capacity-only
/// keying collapses them regardless of the drift.
#[test]
fn available_drift_never_splits_one_container() {
    let out = dedup_apfs_mounts(vec![
        row(
            "Macintosh HD",
            "/",
            "apfs",
            494_384_795_648,
            120_000_000_000,
        ),
        // statfs'd moments later: available drifted, capacity stable.
        row(
            "Macintosh HD",
            "/System/Volumes/Data",
            "apfs",
            494_384_795_648,
            119_999_996_160,
        ),
        row(
            "workplace",
            "/Volumes/workplace",
            "apfs",
            494_384_795_648,
            119_999_990_272,
        ),
    ]);
    assert_eq!(
        out.len(),
        1,
        "one bar per container despite available drift: {out:?}"
    );
    assert_eq!(out[0].mount_point, "/");
}

/// DF2: blank/empty-name rows drop — a row with no volume name can be
/// neither displayed nor keyed (DF1's `filter_raw` already drops them
/// upstream in `sample_disks`; this pins the module's own contract).
#[test]
fn blank_name_rows_drop() {
    let out = dedup_apfs_mounts(vec![
        row("", "/Volumes/x", "apfs", 500, 250),
        row("   ", "/Volumes/y", "apfs", 500, 250),
        row("\t", "/Volumes/z", "hfs", 500, 250),
        row("Real", "/Volumes/real", "apfs", 500, 250),
    ]);
    assert_eq!(labels(out), ["Real"]);
}

/// Only APFS rows collapse: ext4/fuseblk rows with identical
/// capacity/available pass through (two different Linux disks must
/// never merge), while the fs-type match is case-insensitive ("APFS",
/// "Apfs" still collapse).
#[test]
fn non_apfs_never_collapses_and_apfs_match_is_case_insensitive() {
    let out = dedup_apfs_mounts(vec![
        row("ext4-a", "/mnt/a", "ext4", 500, 250),
        row("ext4-b", "/mnt/b", "ext4", 500, 250),
        row("fuse", "/mnt/f", "fuseblk", 500, 250),
    ]);
    assert_eq!(labels(out), ["ext4-a", "ext4-b", "fuse"]);

    let out = dedup_apfs_mounts(vec![
        row("up", "/Volumes/up", "APFS", 500, 250),
        row("mixed", "/Volumes/mixed", "Apfs", 500, 250),
    ]);
    assert_eq!(labels(out), ["up"], "case-insensitive apfs must collapse");
}

/// A zero-capacity APFS row carries no container signal (capacity AND
/// available are both zero) — it is never merged with anything, even an
/// identical-looking sibling.
#[test]
fn zero_capacity_apfs_rows_never_collapse() {
    let out = dedup_apfs_mounts(vec![
        row("phantom-1", "/Volumes/p1", "apfs", 0, 0),
        row("phantom-2", "/Volumes/p2", "apfs", 0, 0),
    ]);
    assert_eq!(labels(out), ["phantom-1", "phantom-2"]);
}

/// Device-name container signal: `/dev/disk3s1` + `/dev/disk3s5` share
/// the whole-device number 3 → one row, even though a capacity-only
/// key would also have merged the DIFFERENT container `disk5s1` (same
/// capacity pair on purpose — the device prefix must win).
#[test]
fn device_name_container_prefix_groups_slices() {
    let out = dedup_apfs_mounts(vec![
        row("disk3s1", "/dev/disk3s1", "apfs", 100, 50),
        row("disk5s1", "/dev/disk5s1", "apfs", 100, 50), // different container!
        row("disk3s5", "/dev/disk3s5", "apfs", 100, 50), // same container as row 0
    ]);
    assert_eq!(
        labels(out),
        ["disk3s1", "disk5s1"],
        "first-encountered slice wins"
    );
}

/// A device-named row and a volume-named row carry different signal
/// kinds (Dev vs Cap) — they never merge across kinds (the safe
/// direction: a real macOS host names every row by volume, so all
/// siblings group by capacity; mixed input stays honest).
#[test]
fn device_and_volume_names_do_not_mix_groups() {
    let out = dedup_apfs_mounts(vec![
        row("disk3s1", "/dev/disk3s1", "apfs", 100, 50),
        row("Macintosh HD", "/", "apfs", 100, 50),
    ]);
    assert_eq!(out.len(), 2, "Dev- and Cap-keyed rows stay separate");
}

/// Survivor selection is stable: equal ranks keep the FIRST encountered
/// row, and survivors keep their input order.
#[test]
fn first_encountered_wins_and_order_is_preserved() {
    let out = dedup_apfs_mounts(vec![
        row("ext4", "/mnt/e", "ext4", 900, 100),
        row("alpha", "/Volumes/alpha", "apfs", 500, 250),
        row("beta", "/Volumes/beta", "apfs", 500, 250),
    ]);
    assert_eq!(labels(out), ["ext4", "alpha"]);
}

/// The survivor keeps its OWN fields verbatim — no synthesis across the
/// collapsed siblings (free/inodes/capacity/available/name/mount all
/// come from the preferred row).
#[test]
fn survivor_keeps_its_own_fields() {
    let mut root = row("Macintosh HD", "/", "apfs", 500, 250);
    root.free = Some(111);
    root.inodes = Some(crate::disk::InodeCounts {
        total: 1000,
        free: 400,
    });
    let mut data = row("Macintosh HD", "/System/Volumes/Data", "apfs", 500, 250);
    data.free = Some(222);
    let out = dedup_apfs_mounts(vec![data, root]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].mount_point, "/");
    assert_eq!(out[0].free, Some(111), "the survivor's own free reading");
    assert_eq!(
        out[0].inodes,
        Some(crate::disk::InodeCounts {
            total: 1000,
            free: 400,
        }),
        "the survivor's own inode counts"
    );
}

/// The device-number parser: `/dev/` optional, `disk` + digits required,
/// slice suffixes ignored, garbage degrades to `None` (never guessed).
#[test]
fn container_number_parses_disk_names() {
    assert_eq!(container_number("/dev/disk3s1"), Some(3));
    assert_eq!(container_number("disk3s5"), Some(3));
    assert_eq!(container_number("/dev/disk12"), Some(12));
    assert_eq!(container_number("/dev/disk0s1s2"), Some(0));
    assert_eq!(container_number("Macintosh HD"), None);
    assert_eq!(container_number("disk"), None, "no digits → no signal");
    assert_eq!(container_number("/dev/rdisk1"), None, "raw devices skip");
    assert_eq!(container_number("/dev/diskx"), None);
    assert_eq!(
        container_number("/dev/disk99999999999999999999999"),
        None,
        "overflow degrades, never wraps"
    );
}

/// Empty input stays empty (the degenerate provider seam).
#[test]
fn empty_input_stays_empty() {
    assert!(dedup_apfs_mounts(Vec::new()).is_empty());
}
