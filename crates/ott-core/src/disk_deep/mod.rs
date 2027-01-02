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
//! - **DF3 (macOS click resolution):** [`volume_owner`] resolves the disk
//!   panel's volume-name rows (`Macintosh HD` — sysinfo never surfaces the
//!   BSD name) to the inventory disk behind them; `None` off macOS.
//! - **DF4 (virtual-disk click resolution):** [`dm_backing`] resolves a
//!   mounted `dm-crypt`/LUKS/LVM row (`dm-*`/`mapper/*` — the DD1
//!   allow-list drops them from the inventory) transitively through
//!   `/sys/block/dm-N/slaves/*` to the backing physical disk + partition,
//!   tagged from `dm/uuid` (`CRYPT-`/`LUKS2-`/`LVM2-`); `None` off Linux.
//! - **DF5 (unmounted partition metadata):** [`uevent`] extracts the
//!   kernel's `PARTNAME` from `/sys/block/<disk>/<part>/uevent` during
//!   the scan, and [`udisks`] optionally enriches every partition with
//!   UDisks2 `Block.IdType`/`Block.IdLabel` behind the ≥60 s cache —
//!   the unprivileged fs-type/label story for *unmounted* partitions
//!   (research §3.3), degrading per-field to `None`.

mod macos;
mod macos_mounts;
mod mock;
pub(crate) mod sysfs;
// DF1: the live /proc/self/mounts → PartitionUsage join — the missing
// usage sampler behind the blank-partition report (the live provider's
// trait default handed the DD4 map an empty join).
pub(crate) mod mounts;
// DF4: the device-mapper (dm-crypt/LUKS/LVM) virtual-disk resolver — a
// mounted `dm-*`/`mapper/*` panel row → its backing physical disk +
// partition (research §3.2 Option A; unprivileged transitive
// `/sys/block` walk).
mod dm;
// DF5: the kernel uevent `PARTNAME` extractor — the unprivileged GPT
// partition name behind the sysfs scan (research §3.3).
mod uevent;
// DF5: the optional cached UDisks2 `Block.IdType`/`Block.IdLabel`
// enrichment — the unprivileged fs-type/label story for unmounted
// partitions (research §3.3; `udisks` feature + Linux only live lane).
mod udisks;
// T7a: the Windows query-only storage-IOCTL inventory (DE1).
mod win32;

pub use macos::volume_owner;
pub use mock::{mock_partition_usage, MockDiskInventory};
pub use sysfs::SysfsDiskInventory;
// DF4: the virtual-disk click resolver (ott-ui's overlay click path).
pub use dm::{dm_backing, DmBacking, VirtualKind};
// DF5: the cached UDisks2 partition-metadata enrichment (the provider's
// inventory seam; Linux + `udisks` feature only).
#[cfg(all(feature = "udisks", target_os = "linux"))]
pub(crate) use udisks::enrich_inventory;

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
    /// DF5: GPT partition name from the unprivileged
    /// `/sys/block/<disk>/<part>/uevent` `PARTNAME` (e.g. `Basic data
    /// partition`); `None` when the kernel exposes none — the honest
    /// per-field degrade (E09 §5 rule 1).
    pub partname: Option<String>,
    /// DF5: filesystem type from the optional cached UDisks2
    /// `Block.IdType` enrichment (research §3.3 — the only unprivileged
    /// fs-type source for *unmounted* partitions); `None` without the
    /// `udisks` feature, a live bus, or an entry. Mounted partitions
    /// keep the kernel's live mount-table fs ([`PartitionUsage::fs_type`]),
    /// which outranks this at render time.
    pub fs_type: Option<String>,
    /// DF5: volume label from the optional cached UDisks2
    /// `Block.IdLabel` enrichment; `None` when unknown/unlabeled.
    pub fs_label: Option<String>,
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
mod dm_tests;
// DF4: the `/sys/block`-shaped fixture tree (symlink farms are
// unix-only — the `sysfs_tests` pattern).
#[cfg(all(test, unix))]
mod dm_fixture_tests;
#[cfg(test)]
mod macos_tests;
#[cfg(test)]
mod mounts_tests;
#[cfg(all(test, unix))]
mod sysfs_tests;
#[cfg(test)]
mod tests;
// DF5: the pure uevent `PARTNAME` parser tests (every OS — no fixture
// farm needed; the scan integration rides `sysfs_tests`).
#[cfg(test)]
mod uevent_tests;
// DF5: the UDisks2 metadata merge contract (pure on every OS; the
// `udisks`-gated D-Bus extraction + live smoke ride inside).
#[cfg(test)]
mod udisks_tests;
#[cfg(test)]
mod win32_tests;
