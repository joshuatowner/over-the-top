//! FU2 probe helpers: device/dev plumbing, the deterministic readdir
//! sort, and the E12 §3 HDD auto-degrade sysfs probe. Split out of
//! `scanner.rs` for the 500-line budget (house rule).

use std::fs;
use std::path::Path;

/// Mount-boundary predicate (E12 §5.2): a child dir crosses a boundary
/// when both devices are known and differ; an unknown device (probe
/// failure, off-unix) keeps the walk going — honest degradation, never
/// a guessed boundary. `pub(super)` so the unit tests can pin it (a
/// real two-device fixture needs root; the mock carries the §9
/// `/mnt/nas` story instead).
pub(super) fn boundary_hit(parent_dev: Option<u64>, child_dev: Option<u64>) -> bool {
    match (parent_dev, child_dev) {
        (Some(p), Some(c)) => p != c,
        _ => false,
    }
}

/// Read a directory fully, sorted by name (deterministic child indices
/// and hardlink ownership; readdir order is otherwise arbitrary).
pub(super) fn collect_sorted(entries: fs::ReadDir) -> Vec<fs::DirEntry> {
    let mut sorted: Vec<fs::DirEntry> = entries.flatten().collect();
    sorted.sort_by_key(|e| e.file_name());
    sorted
}

/// `st_dev` of a path (unix; kernel `MKDEV` encoding `major << 20 |
/// minor`); `None` off-unix or when unreadable.
#[cfg(unix)]
pub(super) fn unix_dev(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).ok().map(|md| md.dev())
}

#[cfg(not(unix))]
pub(super) fn unix_dev(_path: &Path) -> Option<u64> {
    None
}

/// `st_dev` of an already-fetched `Metadata` (unix); `None` elsewhere.
#[cfg(unix)]
pub(super) fn unix_dev_of(md: &fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(md.dev())
}

#[cfg(not(unix))]
pub(super) fn unix_dev_of(_md: &fs::Metadata) -> Option<u64> {
    None
}

/// E12 §3 HDD auto-degrade: rotational roots get the serial path (head
/// thrash beats parallelism on spinning rust); everything else uses
/// `available_parallelism`. Reuses DD1's exact `queue/rotational` parse
/// (FU1 §3: "reuse it, no new reader") via a `st_dev` →
/// `/sys/block/*/dev` match; any probe failure keeps the parallel
/// default.
pub fn recommended_workers(root: &Path) -> usize {
    let parallel = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 64);
    if on_rotational_disk(root) {
        1
    } else {
        parallel
    }
}

/// Whether `root`'s backing block device reports `queue/rotational == 1`
/// (Linux sysfs probe; `false` on probe failure or off-Linux).
#[cfg(all(unix, target_os = "linux"))]
fn on_rotational_disk(root: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(md) = fs::metadata(root).ok() else {
        return false;
    };
    let dev = md.dev();
    let (major, minor) = (dev >> 20, dev & 0xFFFFF);
    let Ok(block_disks) = fs::read_dir("/sys/block") else {
        return false;
    };
    for disk in block_disks.flatten() {
        let Ok(content) = fs::read_to_string(disk.path().join("dev")) else {
            continue;
        };
        let Some((ma, mi)) = parse_dev_spec(&content) else {
            continue;
        };
        if (ma, mi) == (major, minor) {
            return crate::disk_deep::sysfs::read_rotational(&disk.path()) == Some(true);
        }
    }
    false
}

/// Parse a `/sys/block/*/dev` `"major:minor"` spec line.
#[cfg(all(unix, target_os = "linux"))]
fn parse_dev_spec(content: &str) -> Option<(u64, u64)> {
    let (ma, mi) = content.trim().split_once(':')?;
    Some((ma.trim().parse().ok()?, mi.trim().parse().ok()?))
}

/// Off-Linux (or probe-failed) keeps the parallel default.
#[cfg(not(all(unix, target_os = "linux")))]
fn on_rotational_disk(_root: &Path) -> bool {
    false
}
