//! DD1 deterministic mock inventory (E09 §6 — the `04_disk_deep_dive_r2`
//! three-disk family): `nvme0n1` (NVMe-SSD 1.82 TiB), `sda` (SATA SSD,
//! carries the 91 % red usage story) and `sdb` (rotational HDD, the
//! `Unavailable(NoUdisks)` hero). Byte-stable — reading never advances
//! any frame counter.
//!
//! Partition geometry is exact arithmetic off the §6 totals: each disk's
//! partitions tile the capacity from sector 2048 (1 MiB head), so the
//! DD4 partition map and the DD6 renders stay internally consistent.

use super::{Bus, DiskClass, DiskInventoryProvider, DiskPartition, PartitionUsage, PhysicalDisk};

/// Deterministic [`DiskInventoryProvider`] handing out the fixed E09 §6
/// inventory — tests, `--demo` and the DD4–DD6 modal work all render the
/// same three disks.
#[derive(Debug, Clone)]
pub struct MockDiskInventory {
    disks: Vec<PhysicalDisk>,
}

impl MockDiskInventory {
    /// The E09 §6 three-disk contract (nvme0n1 → sda → sdb, the order
    /// the r2 renders and `disk_detail_*_1120x720.png` references use).
    pub fn standard() -> Self {
        Self::fixed(vec![nvme0n1(), sda(), sdb()])
    }

    /// Container seam: no disks at all (the deep-dive entry never opens).
    pub fn empty() -> Self {
        Self { disks: Vec::new() }
    }

    /// Escape hatch for arbitrary fixed inventories (DD2/DD3 tests build
    /// their own edge cases).
    pub fn fixed(disks: Vec<PhysicalDisk>) -> Self {
        Self { disks }
    }
}

impl DiskInventoryProvider for MockDiskInventory {
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        self.disks.clone()
    }
}

/// 512 MiB EFI system partition (the §6 `p1`/`sda1` row).
const EFI_SIZE: u64 = 512 * 1024 * 1024;
/// First partition LBA (1 MiB head — the GPT convention).
const FIRST_LBA: u64 = 2048;
/// Sectors per MiB (512-B unit geometry).
const SECTORS_PER_MIB: u64 = 2048;

/// `nvme0n1` — SAMSUNG MZVLB2T0HALB, NVMe-SSD, 1.82 TiB
/// (2,000,398,934,016 B); p1 512 MiB vfat `/boot/efi`, p2 16 MiB
/// msftres, p3 1.82 TiB ext4 `/` (the §6 partition row). NVMe exposes no
/// `vendor` file — `None`, honest per the sysfs reader contract.
fn nvme0n1() -> PhysicalDisk {
    let size = 2_000_398_934_016;
    let p2_start = FIRST_LBA + EFI_SIZE / 512;
    let p3_start = p2_start + (16 * SECTORS_PER_MIB);
    PhysicalDisk {
        name: "nvme0n1".to_owned(),
        vendor: None,
        model: Some("SAMSUNG MZVLB2T0HALB".to_owned()),
        serial: Some("S4EVNF0M328417X".to_owned()),
        bus: Bus::Nvme,
        disk_class: DiskClass::NvmeSsd,
        size_bytes: size,
        rotational: Some(false),
        removable: false,
        partitions: vec![
            DiskPartition {
                name: "nvme0n1p1".to_owned(),
                size_bytes: EFI_SIZE,
                start_sector: FIRST_LBA,
                partname: None,
                fs_type: None,
                fs_label: None,
            },
            DiskPartition {
                name: "nvme0n1p2".to_owned(),
                size_bytes: 16 * 1024 * 1024,
                start_sector: p2_start,
                partname: None,
                fs_type: None,
                fs_label: None,
            },
            DiskPartition {
                name: "nvme0n1p3".to_owned(),
                size_bytes: size - EFI_SIZE - 16 * 1024 * 1024,
                start_sector: p3_start,
                partname: None,
                fs_type: None,
                fs_label: None,
            },
        ],
    }
}

/// `sda` — Samsung SSD 870 EVO 1TB, SATA SSD, 931.5 GiB
/// (1,000,204,886,016 B); sda1 512 MiB vfat `/boot/efi` 12 %, sda2
/// 953.9 GB ext4 `/home` **91 % → `#c40606`** (the §6 red-usage story —
/// usage joins with the DD4 partition map, geometry lands here).
fn sda() -> PhysicalDisk {
    let size = 1_000_204_886_016;
    PhysicalDisk {
        name: "sda".to_owned(),
        vendor: Some("Samsung".to_owned()),
        model: Some("Samsung SSD 870 EVO 1TB".to_owned()),
        serial: Some("S3ZANM0KB92314D".to_owned()),
        bus: Bus::Sata,
        disk_class: DiskClass::Ssd,
        size_bytes: size,
        rotational: Some(false),
        removable: false,
        partitions: vec![
            DiskPartition {
                name: "sda1".to_owned(),
                size_bytes: EFI_SIZE,
                start_sector: FIRST_LBA,
                partname: None,
                fs_type: None,
                fs_label: None,
            },
            DiskPartition {
                name: "sda2".to_owned(),
                size_bytes: size - EFI_SIZE,
                start_sector: FIRST_LBA + EFI_SIZE / 512,
                partname: None,
                fs_type: None,
                fs_label: None,
            },
        ],
    }
}

/// `sdb` — WDC WD5000LPVX, SATA HDD (rotational), 465.8 GiB
/// (500,107,862,016 B); sdb1 465.8 GiB ntfs `/data` 44 % — the
/// `Unavailable(NoUdisks)` hero and `ROTATIONAL 1 (SYSFS)` ledger rows.
fn sdb() -> PhysicalDisk {
    let size = 500_107_862_016;
    PhysicalDisk {
        name: "sdb".to_owned(),
        vendor: Some("WDC".to_owned()),
        model: Some("WDC WD5000LPVX".to_owned()),
        serial: Some("WX41A0L9V30215".to_owned()),
        bus: Bus::Sata,
        disk_class: DiskClass::Hdd,
        size_bytes: size,
        rotational: Some(true),
        removable: false,
        partitions: vec![DiskPartition {
            name: "sdb1".to_owned(),
            size_bytes: size - FIRST_LBA * 512,
            start_sector: FIRST_LBA,
            partname: None,
            fs_type: None,
            fs_label: None,
        }],
    }
}

/// E10 §6 partition mount/usage join fixture (the DD4 partition-map
/// story): `nvme0n1` p1 512 MiB vfat `/boot/efi` 34 %, p2 16 MiB
/// `msftres` unmounted (no mount, no usage), p3 1.82 TiB ext4 `/` 62 %;
/// `sda` sda1 12 %, sda2 **91 % → `#c40606`**; `sdb` sdb1 465.8 GiB
/// ntfs `/data` 44 %. Names join [`MockDiskInventory`]'s partition
/// geometry exactly; unknown disks get no rows (the map renders `—`).
/// Byte-stable.
pub fn mock_partition_usage(disk: &str) -> Vec<PartitionUsage> {
    let row =
        |name: &str, mount: Option<&str>, fs: Option<&str>, pct: Option<f32>| PartitionUsage {
            name: name.to_owned(),
            mount: mount.map(str::to_owned),
            fs_type: fs.map(str::to_owned),
            usage_pct: pct,
        };
    match disk {
        "nvme0n1" => vec![
            row("nvme0n1p1", Some("/boot/efi"), Some("vfat"), Some(34.0)),
            row("nvme0n1p2", None, Some("msftres"), None),
            row("nvme0n1p3", Some("/"), Some("ext4"), Some(62.0)),
        ],
        "sda" => vec![
            row("sda1", Some("/boot/efi"), Some("vfat"), Some(12.0)),
            row("sda2", Some("/home"), Some("ext4"), Some(91.0)),
        ],
        "sdb" => vec![row("sdb1", Some("/data"), Some("ntfs"), Some(44.0))],
        _ => Vec::new(),
    }
}
