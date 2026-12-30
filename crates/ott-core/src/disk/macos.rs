//! M4: macOS APFS duplicate-volume dedup + system-helper mount filter
//! for the disk panel (`SysinfoProvider::sample_disks` →
//! [`super::build_partitions`]).
//!
//! Root cause (live Apple Silicon field report): macOS mounts ONE APFS
//! *container* as several browsable volumes — the sealed-system pair
//! (`/` + `/System/Volumes/Data`, both "Macintosh HD") plus every
//! user-created volume in the same container ("workplace", …) — and
//! sysinfo 0.40.5's `Disk` rows for all of them carry the **container**
//! capacity/available values (crate source `src/unix/apple/disk.rs`:
//! `name()` = the volume name via `kCFURLVolumeNameKey`,
//! `file_system()` = `statfs.f_fstypename` ("apfs"), `mount_point()` =
//! `statfs.f_mntonname`; the `disk<N>s<M>` BSD name stays internal).
//! Result: N identical bars per container in the disk panel. sysinfo
//! does skip non-browsable snapshots/hidden volumes, but the browsable
//! siblings above survive its filter.
//!
//! The filter/dedup below is pure (no FFI, no platform gates inside), so
//! Linux tests pin every rule; `sample_disks` calls it under
//! `#[cfg(target_os = "macos")]` only (the `battery/macos.rs` pattern):
//!
//! 1. drop the macOS system-helper mounts (VM swap, Preboot, Update,
//!    xarts, iSCPreboot, Hardware, Recovery, `/private/var/vm`,
//!    `/Volumes/.timemachine*` local snapshots);
//! 2. collapse APFS rows (`fs_type` = "apfs", case-insensitive) that
//!    share one container — an equal `/dev/disk<N>` name prefix when the
//!    row carries a device name, else an equal container `capacity` —
//!    keeping ONE row per container and preferring the user-facing
//!    mount (`/`, then `/System/Volumes/Data`, then the first
//!    encountered). DF2: the capacity-only key is the intermittent
//!    duplicate-row fix — sibling volumes are statfs'd microseconds
//!    apart on a live container, so `available` drifts by a few KB
//!    between the calls and the old `(capacity, available)` pair key
//!    intermittently failed to match, splitting one container into
//!    duplicate `Macintosh HD` rows; the container total is stable;
//! 3. drop blank/empty-name rows (DF2: a row with no volume name can be
//!    neither displayed nor keyed — DF1's `filter_raw` already drops
//!    them upstream in `sample_disks`; this is the module's own
//!    contract depth).
//!
//! Never fabricates: the survivor keeps its own fields verbatim, and a
//! row with no container signal (zero capacity, no device name) is never
//! merged — kept honest, never guessed.

// Off-macOS the pure filter has no production caller (the fixture tests
// are its only consumer) — the scoped allow keeps `clippy -D warnings`
// green without gating the helpers out of cross-platform test runs (the
// `battery/macos.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::RawPartition;

/// macOS system-helper mounts: APFS container siblings that are never
/// user-facing storage (VM swapfiles, the Preboot/Update/xarts/
/// iSCPreboot/Hardware/Recovery helpers, the sleepimage directory, …).
/// Matched case-insensitively — Apple filesystems default to
/// case-insensitive, and these paths are system-owned, never user data.
const HELPER_MOUNTS: [&str; 8] = [
    "/System/Volumes/VM",
    "/System/Volumes/Preboot",
    "/System/Volumes/Update",
    "/System/Volumes/xarts",
    "/System/Volumes/iSCPreboot",
    "/System/Volumes/Hardware",
    "/System/Volumes/Recovery",
    "/private/var/vm",
];

/// Local Time Machine snapshot mounts (`/Volumes/.timemachineXXXX`, the
/// suffix a random hex id) — prefix match.
const TIME_MACHINE_PREFIX: &str = "/Volumes/.timemachine";

/// The APFS filesystem type as `statfs.f_fstypename` reports it
/// (compared case-insensitively).
const FS_APFS: &str = "apfs";

/// One container-collapse group key (see [`apfs_group`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ApfsGroup {
    /// Same `/dev/disk<N>` device-name container (N = the whole-device
    /// number: `disk3s1` + `disk3s5` share N = 3).
    Dev(u64),
    /// Same container-reported `capacity` (DF2: capacity alone —
    /// `available` drifts by a few KB between the statfs calls that
    /// sample the sibling volumes, so it must never be part of the key;
    /// the container total is stable).
    Cap(u64),
}

/// M4/DF2: filter + dedup one raw mount list — blank/empty-name rows and
/// system-helper mounts drop, APFS container siblings collapse to ONE row
/// (the user-facing mount wins; the group key is the device prefix or the
/// container `capacity` alone — never the drifting `available`), everything
/// else passes through in input order.
pub(crate) fn dedup_apfs_mounts(rows: Vec<RawPartition>) -> Vec<RawPartition> {
    let mut out: Vec<RawPartition> = Vec::with_capacity(rows.len());
    for row in rows
        .into_iter()
        // DF2: a row with no volume name can be neither displayed nor
        // keyed — drop it (DF1's `filter_raw` already does this upstream;
        // this is the module's own contract depth).
        .filter(|r| !r.name.trim().is_empty())
        .filter(|r| !is_helper_mount(&r.mount_point))
    {
        let Some(group) = apfs_group(&row) else {
            out.push(row);
            continue;
        };
        match out.iter().position(|kept| apfs_group(kept) == Some(group)) {
            // A same-container row already stands: keep the higher-ranked
            // mount as the survivor (first-encountered wins ties).
            Some(pos) if survivor_rank(&row.mount_point) < survivor_rank(&out[pos].mount_point) => {
                out[pos] = row;
            }
            Some(_) => {}
            None => out.push(row),
        }
    }
    out
}

/// True when `mount` is a macOS system-helper mount (never user-facing
/// storage): the exact [`HELPER_MOUNTS`] list or a local Time Machine
/// snapshot mount ([`TIME_MACHINE_PREFIX`]). Case-insensitive.
/// `pub(super)` so the sibling `macos_tests` can pin it directly.
pub(super) fn is_helper_mount(mount: &str) -> bool {
    HELPER_MOUNTS
        .iter()
        .any(|helper| mount.eq_ignore_ascii_case(helper))
        || mount
            .get(..TIME_MACHINE_PREFIX.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(TIME_MACHINE_PREFIX))
}

/// The container-collapse group of an APFS row, or `None` when the row
/// is not APFS or carries no container signal (zero capacity AND no
/// device name — never merged, never guessed). DF2: the capacity
/// fallback keys on `capacity` alone — `available` drifts by a few KB
/// between the statfs calls that sample the sibling volumes (the
/// intermittent duplicate `Macintosh HD` rows), the container total
/// does not.
fn apfs_group(row: &RawPartition) -> Option<ApfsGroup> {
    if !row.fs_type.eq_ignore_ascii_case(FS_APFS) {
        return None;
    }
    if let Some(device) = container_number(&row.name) {
        return Some(ApfsGroup::Dev(device));
    }
    (row.capacity > 0).then_some(ApfsGroup::Cap(row.capacity))
}

/// The whole-device number behind a `disk<N>` device name — optional
/// `/dev/` prefix, `disk` + digits (`disk3s1` → 3, `disk12` → 12);
/// anything else (volume names like "Macintosh HD", `rdisk*`, a bare
/// `disk`, an overflowing number) is `None` (no container signal from
/// the name — the capacity pair decides instead).
pub(super) fn container_number(name: &str) -> Option<u64> {
    let base = name.strip_prefix("/dev/").unwrap_or(name);
    let rest = base.strip_prefix("disk")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// Survivor rank for a mount point — lower wins: the sealed-system root
/// `/`, then the data volume `/System/Volumes/Data`, then everything
/// else (first-encountered order breaks ties).
pub(super) fn survivor_rank(mount: &str) -> u8 {
    if mount == "/" {
        0
    } else if mount.eq_ignore_ascii_case("/System/Volumes/Data") {
        1
    } else {
        2
    }
}
