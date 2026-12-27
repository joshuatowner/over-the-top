//! DD1: physical-disk → partition inventory for the Disk Deep-Dive (E09).
//!
//! Contract per `04_disk_deep_dive/FEASIBILITY.md` §3.1(a) and the
//! `04_disk_deep_dive_r2` reference renders (identity strip + `LIVE SYSFS
//! INVENTORY` ledger):
//!
//! - **Zero shell, zero new crates:** plain `std::fs` reads of `/sys/block`
//!   — no `lsblk`/`smartctl` subprocess, no disk-scan crate (E09 §4
//!   "hand-rolled scanner" verdict).
//! - **Allow-list filter:** keep `nvme*n*`, `sd*`, `vd*`, `mmcblk*`;
//!   everything else (`loop*`, `ram*`, `zram*`, `sr*`, `dm-*`, `md*`,
//!   `mmcblk0rpmb`, …) is dropped per the lsblk convention — the
//!   footer states it verbatim: "LOOP*/DM*/MD* FILTERED OUT".
//! - **Grouping:** the kernel nests partitions under their disk's sysfs
//!   directory (`/sys/block/sda/sda1`, host-verified on kernel 7.3); the
//!   scanner walks both the top level and each surviving disk's
//!   subdirectories. Loose top-level partitions (flat-kernel layouts)
//!   resolve via canonical parent + name-suffix fallback (E09 §3.1(a));
//!   the `partitions/` subdirectory E09 mentions does not exist on this
//!   kernel — the nested walk replaces it.
//! - **Sizes are 512-B sectors** (`/sys/block/<dev>/size` × 512) regardless
//!   of physical sector size (E09 §7.3); `start`/`size` parse defensively
//!   (garbage → 0, never a panic).
//! - **Identity degrades per field, never per view:** NVMe exposes
//!   `model`/`serial` on the controller directory (no `vendor` file),
//!   ATA/SATA on the SCSI LUN (`vendor`/`model`/`serial`); missing or
//!   empty files → `None` rows (E09 §5 rule 1).
//! - **Bus honesty:** NVMe/MMC/Virtio detect from the device-name family;
//!   SATA additionally requires a libata `ata<N>` path component — SAS,
//!   USB and pvscsi `sd*` devices stay [`Bus::Unknown`] (wwid/host-driver
//!   refinement is future work, DD3).
//! - **`rotational` stays raw** (`Some(true/false)` from
//!   `queue/rotational`, `None` when unreadable) because the r2 ledger
//!   renders it verbatim; [`DiskClass`] is the derived view.
//! - **Non-Linux (CG4):** macOS gets the native IOKit `IOMedia` walk
//!   ([`macos::MacOsDiskInventory`], unprivileged, per-field honest
//!   degrades); Windows gets the query-only physical-drive IOCTL lane
//!   ([`win32::Win32DiskInventory`], T7a/DE1 — zero UAC, identity/bus/
//!   capacity unprivileged; the GPT/MBR partition-layout lane stays
//!   admin-only per DE1 §3 and degrades to empty partitions).

mod macos;
mod mock;
pub(crate) mod sysfs;
// DF1: the live /proc/self/mounts → PartitionUsage join — the missing
// usage sampler behind the blank-partition report (the live provider's
// trait default handed the DD4 map an empty join).
pub(crate) mod mounts;
// T7a: the Windows query-only storage-IOCTL inventory (DE1).
mod win32;

pub use mock::{mock_partition_usage, MockDiskInventory};
pub use sysfs::SysfsDiskInventory;

// CG4/T7a: the platform's physical-disk inventory source. macOS runs
// the IOKit `IOMedia` walk, Windows the query-only storage-IOCTL lane;
// every other platform keeps the sysfs stub's empty inventory (the
// deep-dive entry simply never opens).
#[cfg(target_os = "macos")]
pub(crate) use macos::MacOsDiskInventory as SystemDiskInventory;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) use sysfs::SysfsDiskInventory as SystemDiskInventory;
#[cfg(target_os = "windows")]
pub(crate) use win32::Win32DiskInventory as SystemDiskInventory;

/// Transport bus of a physical disk, as far as unprivileged sysfs can
/// honestly tell (E09 §3.1(a) sketch, trimmed to detectable variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    /// NVMe namespace (`nvme0n1`) — controller dir exposes model/serial.
    Nvme,
    /// SATA behind libata (positive `ata<N>` path component required).
    Sata,
    /// eMMC / SD (`mmcblk0`).
    Mmc,
    /// Virtio-blk (`vda`).
    Virtio,
    /// SAS, USB mass storage, pvscsi or anything else the name/path does
    /// not identify — rendered dim, never guessed.
    Unknown,
}

/// Drive class derived from bus + `queue/rotational` (E09 §2 sketch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskClass {
    /// NVMe namespace — always solid state by construction.
    NvmeSsd,
    /// Non-rotational (SATA SSD, eMMC, …).
    Ssd,
    /// Rotational spinning rust.
    Hdd,
    /// `queue/rotational` unreadable and not NVMe.
    Unknown,
}

/// One partition of a [`PhysicalDisk`] (DD1 inventory scope: name +
/// geometry; mount/fs/usage join arrives with the DD4 partition map).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskPartition {
    /// Device name (`sda1`, `nvme0n1p1`).
    pub name: String,
    /// Capacity in bytes (`size` attribute × 512; 0 when unreadable).
    pub size_bytes: u64,
    /// LBA start offset in 512-B sectors (`start` attribute) — the
    /// lsblk-conventional partition-map ordering key.
    pub start_sector: u64,
}

/// One physical disk row of the deep-dive inventory (E09 §2 sketch,
/// DD1 scope: identity + geometry; IO/temp/SMART land in DD2/DD3).
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalDisk {
    /// Device name with the `/dev/` prefix stripped (`nvme0n1`, `sda`).
    pub name: String,
    /// ATA/SATA `device/vendor`; `None` for NVMe (no vendor file exists)
    /// and whenever the controller hides it.
    pub vendor: Option<String>,
    /// Trimmed sysfs `model` (NVMe reports it space-padded — trim on read).
    pub model: Option<String>,
    /// Trimmed sysfs `serial`; `None` when the controller exposes none.
    pub serial: Option<String>,
    /// Transport bus (name family + libata path check).
    pub bus: Bus,
    /// Derived class (NVMe → [`DiskClass::NvmeSsd`], else rotational).
    pub disk_class: DiskClass,
    /// Capacity in bytes (`size` × 512; 0 when unreadable).
    pub size_bytes: u64,
    /// Raw `queue/rotational` (`None` = unreadable — the r2 ledger renders
    /// the raw value, so it is kept separate from [`DiskClass`]).
    pub rotational: Option<bool>,
    /// `removable` attribute == 1 (USB sticks, card readers, hot-swap bays).
    pub removable: bool,
    /// Child partitions, ordered by (`start_sector`, `name`).
    pub partitions: Vec<DiskPartition>,
}

/// Per-partition mount/usage join row for the DD4 partition map.
///
/// E09 §6 defers the usage join to DD4 ("usage joins with the DD4
/// partition map, geometry lands here"): [`DiskPartition`] carries the
/// geometry (name/size/start), this row joins the mounted-filesystem
/// story (mount point, fs type, used %) by partition name. Every field
/// past `name` degrades independently — `None` = unmounted/unreadable,
/// and the map renders `—` rather than guessing (E09 §5 rule 1).
#[derive(Debug, Clone, PartialEq)]
pub struct PartitionUsage {
    /// Partition device name — the join key against
    /// [`DiskPartition::name`].
    pub name: String,
    /// Mount point (`/home`); `None` when unmounted or unreadable.
    pub mount: Option<String>,
    /// Filesystem type (`ext4`, `msftres`); `None` when unknown.
    pub fs_type: Option<String>,
    /// Used percent 0..=100 (the v1 `usagePercent` grammar); `None`
    /// when the filesystem is unmounted or unreadable.
    pub usage_pct: Option<f32>,
}

/// Source of the physical-disk inventory (DD1 seam; DD4–DD6 wire the
/// detail modal to it).
///
/// Implementations must be cheap enough for a slow poll (a `/sys/block`
/// readdir plus small text reads); blocking work belongs on the caller's
/// thread. Default: no disks (the container/chroot auto-hide seam — the
/// deep-dive entry simply never opens).
pub trait DiskInventoryProvider: Send {
    /// Fresh physical-disk inventory, disks sorted by name; empty when
    /// sysfs is unreadable or holds no allow-listed disk.
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        Vec::new()
    }
}

// The fixture tree is a symlink farm (`std::os::unix::fs::symlink`;
// Windows symlink creation needs privileges) — unix-only test run,
// the portable scan logic itself stays compiled everywhere (PK4).
#[cfg(test)]
mod macos_tests;
#[cfg(test)]
mod mounts_tests;
#[cfg(all(test, unix))]
mod sysfs_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod win32_tests;
