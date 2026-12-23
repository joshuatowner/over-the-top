//! DD1 contract tests: allow-list classification, partition-suffix
//! stripping, bus/class derivation and the E09 §6 mock inventory
//! (fixture-tree sysfs parsing lives in `sysfs_tests`).

use super::mock::MockDiskInventory;
use super::sysfs::{bus_of, class_of, classify, strip_partition_suffix, Family};
use super::{Bus, DiskClass, DiskInventoryProvider};
use std::path::Path;

/// DD1 allow-list: `nvme*n*`, `sd*`, `vd*`, `mmcblk*` and their
/// partitions are kept.
#[test]
fn classify_keeps_allowed_families() {
    for name in [
        "nvme0n1",
        "nvme0n1p1",
        "nvme1n2p3",
        "sda",
        "sda1",
        "sda12",
        "sdb",
        "sdaa",
        "vda",
        "vdb2",
        "mmcblk0",
        "mmcblk0p1",
        "mmcblk12p3",
    ] {
        assert!(classify(name).is_some(), "{name} must pass the allow-list");
    }
}

/// DD1 filters: loop/ram/zram (snap noise), optical, logical volumes,
/// RPMB and malformed names are dropped (the r2 footer: "LOOP*/DM*/MD*
/// FILTERED PER V1 RULES").
#[test]
fn classify_drops_noise_devices() {
    for name in [
        "loop0",
        "loop0p1",
        "loop7",
        "ram0",
        "ram11",
        "zram0",
        "zram0p1",
        "sr0",
        "sr1",
        "dm-0",
        "dm-1",
        "md127",
        "fd0",
        "mmcblk0rpmb", // RPMB replay device is not a disk
        "nvme0",       // controller, not a namespace
        "nvme0n",      // namespace without digits
        "nvme0c0w1",   // non-namespace NVMe attr name
        "sd",          // bare prefix
        "vd",
        "sd1", // digits without a letter tail
        "",
        "tmpfs",
        "udev",
    ] {
        assert!(classify(name).is_none(), "{name} must be filtered out");
    }
}

/// Family-aware suffix strip (E09 §3.1(a) fallback): `p<N>` for
/// nvme/mmcblk, trailing digits for sd/vd; whole-device names yield
/// `None` (they are never partitions).
#[test]
fn strip_partition_suffix_is_family_aware() {
    assert_eq!(strip_partition_suffix("nvme0n1p1"), Some("nvme0n1"));
    assert_eq!(strip_partition_suffix("mmcblk0p12"), Some("mmcblk0"));
    assert_eq!(strip_partition_suffix("sda12"), Some("sda"));
    assert_eq!(strip_partition_suffix("vdb2"), Some("vdb"));
    assert_eq!(strip_partition_suffix("sda"), None);
    assert_eq!(strip_partition_suffix("nvme0n1"), None);
    assert_eq!(strip_partition_suffix("mmcblk0"), None);
    // Filtered families never resolve to a parent.
    assert_eq!(strip_partition_suffix("loop0p1"), None);
}

/// Class derivation (E09 §2): NVMe is always solid state; everything
/// else follows `queue/rotational`, unreadable → `Unknown`.
#[test]
fn class_follows_bus_then_rotational() {
    assert_eq!(class_of(Bus::Nvme, Some(true)), DiskClass::NvmeSsd);
    assert_eq!(class_of(Bus::Nvme, None), DiskClass::NvmeSsd);
    assert_eq!(class_of(Bus::Sata, Some(true)), DiskClass::Hdd);
    assert_eq!(class_of(Bus::Sata, Some(false)), DiskClass::Ssd);
    assert_eq!(class_of(Bus::Sata, None), DiskClass::Unknown);
    assert_eq!(class_of(Bus::Mmc, Some(false)), DiskClass::Ssd);
    assert_eq!(class_of(Bus::Unknown, Some(true)), DiskClass::Hdd);
}

/// Bus honesty: name families decide NVMe/MMC/Virtio; `sd*` needs a
/// libata `ata<N>` path component for SATA — SAS/USB/pvscsi paths and
/// non-digit `ata*` components stay `Unknown` rather than guessing.
#[test]
fn bus_detection_name_family_then_libata_path() {
    let any = Path::new("/sys/block");
    assert_eq!(bus_of("nvme0n1", any), Bus::Nvme);
    assert_eq!(bus_of("mmcblk0", any), Bus::Mmc);
    assert_eq!(bus_of("vda", any), Bus::Virtio);

    let ata = Path::new("/sys/devices/pci/0000:00:17.0/ata2/host1/target1:0:0/1:0:0:0/block/sda");
    assert_eq!(bus_of("sda", ata), Bus::Sata);
    let ata12 = Path::new("/sys/devices/pci/ata12/host0/block/sda");
    assert_eq!(bus_of("sda", ata12), Bus::Sata);

    // USB mass storage (host-verified `sdd` topology) and SAS/pvscsi
    // paths carry no `ata<N>` component.
    let usb = Path::new("/sys/devices/pci/0000:74:00.4/usb6/6-2/6-2:1.0/host10/block/sda");
    assert_eq!(bus_of("sda", usb), Bus::Unknown);
    let sas = Path::new("/sys/devices/pci/0000:04:00.0/mpt3sas0/host0/block/sda");
    assert_eq!(bus_of("sda", sas), Bus::Unknown);
    // A non-digit `ata*` component is not libata.
    let fake = Path::new("/sys/devices/atax/block/sda");
    assert_eq!(bus_of("sda", fake), Bus::Unknown);
}

/// E09 §6 mock contract — `nvme0n1`: NVMe-SSD 1.82 TiB, controller
/// identity without a vendor file, non-rotational.
#[test]
fn mock_nvme0n1_matches_e09_contract() {
    let disks = MockDiskInventory::standard().scan_disks();
    let nvme = &disks[0];
    assert_eq!(nvme.name, "nvme0n1");
    assert_eq!(nvme.model.as_deref(), Some("SAMSUNG MZVLB2T0HALB"));
    assert_eq!(nvme.vendor, None); // NVMe sysfs has no vendor file
    assert_eq!(nvme.bus, Bus::Nvme);
    assert_eq!(nvme.disk_class, DiskClass::NvmeSsd);
    assert_eq!(nvme.size_bytes, 2_000_398_934_016);
    assert_eq!(nvme.rotational, Some(false));
    assert!(!nvme.removable);
}

/// E09 §6 mock contract — `sda`: SATA SSD 931.5 GiB carrying the 91 %
/// red-usage story (usage joins with the DD4 partition map).
#[test]
fn mock_sda_matches_e09_contract() {
    let disks = MockDiskInventory::standard().scan_disks();
    let sda = &disks[1];
    assert_eq!(sda.name, "sda");
    assert_eq!(sda.vendor.as_deref(), Some("Samsung"));
    assert_eq!(sda.model.as_deref(), Some("Samsung SSD 870 EVO 1TB"));
    assert_eq!(sda.bus, Bus::Sata);
    assert_eq!(sda.disk_class, DiskClass::Ssd);
    assert_eq!(sda.size_bytes, 1_000_204_886_016);
    assert_eq!(sda.rotational, Some(false));
    assert!(!sda.removable);
}

/// E09 §6 mock contract — `sdb`: SATA HDD 465.8 GiB, the
/// `Unavailable(NoUdisks)` hero and `ROTATIONAL 1 (SYSFS)` ledger rows.
#[test]
fn mock_sdb_matches_e09_contract() {
    let disks = MockDiskInventory::standard().scan_disks();
    let sdb = &disks[2];
    assert_eq!(sdb.name, "sdb");
    assert_eq!(sdb.vendor.as_deref(), Some("WDC"));
    assert_eq!(sdb.model.as_deref(), Some("WDC WD5000LPVX"));
    assert_eq!(sdb.bus, Bus::Sata);
    assert_eq!(sdb.disk_class, DiskClass::Hdd);
    assert_eq!(sdb.size_bytes, 500_107_862_016);
    assert_eq!(sdb.rotational, Some(true)); // the r2 `ROTATIONAL 1` row
}

/// Mock partition geometry tiles each disk exactly from sector 2048:
/// nvme p1 512 MiB + p2 16 MiB + p3 = total; sda1 + sda2 = total;
/// sdb1 + 1 MiB head = total (§6 rows).
#[test]
fn mock_partition_geometry_is_exact() {
    let disks = MockDiskInventory::standard().scan_disks();

    let nvme = &disks[0];
    assert_eq!(
        nvme.partitions
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["nvme0n1p1", "nvme0n1p2", "nvme0n1p3"]
    );
    assert_eq!(nvme.partitions[0].size_bytes, 512 * 1024 * 1024);
    assert_eq!(nvme.partitions[1].size_bytes, 16 * 1024 * 1024);
    let nvme_sum: u64 = nvme.partitions.iter().map(|p| p.size_bytes).sum();
    assert_eq!(nvme_sum, nvme.size_bytes);
    assert_eq!(nvme.partitions[0].start_sector, 2048);
    assert_eq!(nvme.partitions[1].start_sector, 2048 + 512 * 2048);
    assert_eq!(
        nvme.partitions[2].start_sector,
        2048 + 512 * 2048 + 16 * 2048
    );

    let sda = &disks[1];
    assert_eq!(sda.partitions.len(), 2);
    let sda_sum: u64 = sda.partitions.iter().map(|p| p.size_bytes).sum();
    assert_eq!(sda_sum, sda.size_bytes);

    let sdb = &disks[2];
    assert_eq!(sdb.partitions.len(), 1);
    assert_eq!(sdb.partitions[0].start_sector, 2048);
    assert_eq!(sdb.partitions[0].size_bytes + 2048 * 512, sdb.size_bytes);
}

/// The mock is byte-stable: repeated scans hand out identical
/// inventories and never advance internal state.
#[test]
fn mock_is_deterministic() {
    let mut provider = MockDiskInventory::standard();
    let first = provider.scan_disks();
    let second = provider.scan_disks();
    assert_eq!(first, second);
    assert!(MockDiskInventory::empty().scan_disks().is_empty());
    // Family enum round-trip pin (classification is Copy + Eq).
    assert_eq!(classify("sda1"), Some(Family::Sd));
}

/// DD4 partition-map join fixture: every usage row joins a
/// [`MockDiskInventory`] partition name exactly, and repeated calls are
/// byte-stable.
#[test]
fn mock_partition_usage_joins_inventory() {
    use super::mock::mock_partition_usage;

    let mut provider = MockDiskInventory::standard();
    for disk in provider.scan_disks() {
        let usage = mock_partition_usage(&disk.name);
        // Every usage row joins exactly one inventory partition.
        for row in &usage {
            assert!(
                disk.partitions.iter().any(|p| p.name == row.name),
                "{}: usage row {} does not join the inventory",
                disk.name,
                row.name
            );
        }
        // Byte-stable: repeated calls hand out identical rows.
        assert_eq!(usage, mock_partition_usage(&disk.name));
    }
}

/// The `nvme0n1` §6 rows: p1 `/boot/efi` vfat 34 %, p2 the honest
/// unmounted `msftres` degrade (no mount, no usage), p3 `/` ext4 62 %.
#[test]
fn mock_partition_usage_nvme_rows() {
    use super::mock::mock_partition_usage;

    let nvme = mock_partition_usage("nvme0n1");
    assert_eq!(nvme.len(), 3);
    assert_eq!(nvme[0].mount.as_deref(), Some("/boot/efi"));
    assert_eq!(nvme[0].fs_type.as_deref(), Some("vfat"));
    assert_eq!(nvme[0].usage_pct, Some(34.0));
    // p2: msftres reserved partition — unmounted, no usage story.
    assert_eq!(nvme[1].mount, None);
    assert_eq!(nvme[1].fs_type.as_deref(), Some("msftres"));
    assert_eq!(nvme[1].usage_pct, None);
    assert_eq!(nvme[2].mount.as_deref(), Some("/"));
    assert_eq!(nvme[2].usage_pct, Some(62.0));
}

/// The `sda`/`sdb` §6 rows — including the sda2 91 % red-usage story —
/// and the unknown-disk empty contract.
#[test]
fn mock_partition_usage_sda_sdb_rows() {
    use super::mock::mock_partition_usage;

    let sda = mock_partition_usage("sda");
    assert_eq!(sda.len(), 2);
    assert_eq!(sda[0].usage_pct, Some(12.0));
    // The §6 red-usage story: sda2 /home at 91 % (≥ 90 → `#c40606`).
    assert_eq!(sda[1].mount.as_deref(), Some("/home"));
    assert_eq!(sda[1].usage_pct, Some(91.0));

    let sdb = mock_partition_usage("sdb");
    assert_eq!(sdb.len(), 1);
    assert_eq!(sdb[0].mount.as_deref(), Some("/data"));
    assert_eq!(sdb[0].fs_type.as_deref(), Some("ntfs"));
    assert_eq!(sdb[0].usage_pct, Some(44.0));

    // Unknown disks get no rows (the map renders `—`).
    assert!(mock_partition_usage("vda").is_empty());
}
