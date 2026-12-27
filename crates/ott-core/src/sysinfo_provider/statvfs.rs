//! T38/SA4: the per-mount `statvfs` sample — free bytes **and** inode
//! counts from one syscall (zero extra I/O).
//!
//! sysinfo's `Disk` drops `f_bfree` (and never surfaces inodes), hence
//! this direct syscall (no subprocess). SA4 rides the *same* call for
//! `f_files`/`f_ffree`: the inode telemetry the `DiskInodesPct` alert
//! metric consumes costs zero additional syscalls.
//!
//! Linux-only by contract (the T38 precedent): the whole module is gated
//! at the declaration, and the provider's call site degrades to `None`
//! off-Linux — the inode alert rows stay dormant there.

use crate::disk::InodeCounts;

/// One `statvfs` sample for a mount point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StatvfsReading {
    /// Free space in bytes *including* reserved blocks
    /// (`f_bfree × f_frsize`) — what `df` subtracts for its `Used`.
    pub free: u64,
    /// Inode counts (`f_files`/`f_ffree`); `None` when the filesystem
    /// reports no inodes (`f_files == 0`, e.g. pseudo-FS).
    pub inodes: Option<InodeCounts>,
}

/// `statvfs` a mount point → [`StatvfsReading`]. `None` when the syscall
/// fails (mount gone, unreadable) — the caller degrades per field.
pub(super) fn statvfs_reading(mount: &std::path::Path) -> Option<StatvfsReading> {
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
    // u128 intermediate: the statvfs block fields are `c_ulong` (32 or 64
    // bit), and the product must not saturate below u64 on either.
    let free = u128::from(stat.f_frsize)
        .saturating_mul(u128::from(stat.f_bfree))
        .try_into()
        .unwrap_or(u64::MAX);
    // Inode counts: `f_files == 0` means the fs tracks no inodes (the
    // alert row stays dormant); the counts themselves are plain quantities
    // (no block-size scaling), widened through u128 like the byte math.
    let total = u64::try_from(u128::from(stat.f_files)).ok();
    let inodes = total.filter(|&t| t > 0).map(|t| InodeCounts {
        total: t,
        free: u64::try_from(u128::from(stat.f_ffree)).unwrap_or(0),
    });
    Some(StatvfsReading { free, inodes })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SA4 live smoke: `/` answers a statvfs sample; the inode counts are
    /// honest (present on ext4/xfs hosts, `None` only on inode-less
    /// pseudo filesystems) and never inverted (free ≤ total).
    #[test]
    fn root_answers_a_reading() {
        let reading = statvfs_reading(std::path::Path::new("/")).expect("statvfs(/)");
        if let Some(inodes) = reading.inodes {
            assert!(inodes.total > 0, "total is nonzero by construction");
            assert!(
                inodes.free <= inodes.total,
                "free inodes cannot exceed total"
            );
        }
    }
}
