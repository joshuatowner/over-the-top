//! CG4 macOS IOMedia walk contract tests: the `MediaFields` →
//! role/row mapping (the DD1 allow-list posture ported to the media
//! tree). The live IOKit smoke only runs on macOS.

use super::macos::{disk_from_media, media_role, partition_from_media, MediaFields, MediaRole};
use super::{Bus, DiskClass};

fn media(bsd: &str, size: i64, whole: Option<bool>) -> MediaFields {
    MediaFields {
        bsd_name: Some(bsd.to_owned()),
        size_bytes: Some(size),
        whole,
        removable: None,
    }
}

/// Whole `disk*` media → [`MediaRole::WholeDisk`]; non-whole `disk*`
/// slices → [`MediaRole::Partition`]; nameless media, non-`disk*` names
/// and a missing `Whole` property all skip (never guessed).
#[test]
fn media_role_classification() {
    assert_eq!(
        media_role(&media("disk0", 1_000, Some(true))),
        MediaRole::WholeDisk
    );
    assert_eq!(
        media_role(&media("disk0s1", 500, Some(false))),
        MediaRole::Partition
    );
    assert_eq!(media_role(&MediaFields::default()), MediaRole::Skip);
    assert_eq!(media_role(&media("cdrom0", 0, Some(true))), MediaRole::Skip);
    assert_eq!(media_role(&media("disk0", 0, None)), MediaRole::Skip);
}

/// Whole-disk row: name/size/removable map; identity + rotational stay
/// `None` (the honest CG4 degrades); NVMe bus derives the SSD class,
/// anything else stays Unknown.
#[test]
fn disk_row_mapping() {
    let mut fields = media("disk1", 500_107_862_016, Some(true));
    fields.removable = Some(false);
    let disk = disk_from_media(&fields, Bus::Unknown);
    assert_eq!(disk.name, "disk1");
    assert_eq!(disk.size_bytes, 500_107_862_016);
    assert!(!disk.removable);
    assert!(disk.vendor.is_none());
    assert!(disk.model.is_none());
    assert!(disk.serial.is_none());
    assert_eq!(disk.rotational, None);
    assert_eq!(disk.disk_class, DiskClass::Unknown);
    assert_eq!(
        disk_from_media(&fields, Bus::Nvme).disk_class,
        DiskClass::NvmeSsd
    );
}

/// Removable media keeps its flag (USB sticks, card readers).
#[test]
fn removable_flag_maps() {
    let mut fields = media("disk2", 1, Some(true));
    fields.removable = Some(true);
    assert!(disk_from_media(&fields, Bus::Unknown).removable);
}

/// Negative or missing sizes → 0 (the sysfs scanner's garbage posture).
#[test]
fn size_degrades_to_zero() {
    let mut fields = media("disk0", -5, Some(true));
    assert_eq!(disk_from_media(&fields, Bus::Unknown).size_bytes, 0);
    fields.size_bytes = None;
    assert_eq!(disk_from_media(&fields, Bus::Unknown).size_bytes, 0);
}

/// Partition row: name/size map; `start_sector` stays 0 — `IOMedia.h`
/// has no offset key, so geometry is the documented unknown degrade.
#[test]
fn partition_row_mapping() {
    let part = partition_from_media(&media("disk0s1", 240_057_409_280, Some(false)));
    assert_eq!(part.name, "disk0s1");
    assert_eq!(part.size_bytes, 240_057_409_280);
    assert_eq!(part.start_sector, 0);
}

/// Live smoke (macOS only): the scan never panics and every row keeps
/// the `disk*` naming invariant (this dev host is Linux → not run).
#[test]
#[cfg(target_os = "macos")]
fn macos_inventory_smoke_never_panics() {
    use super::DiskInventoryProvider;
    let mut inventory = super::macos::MacOsDiskInventory;
    for disk in inventory.scan_disks() {
        assert!(disk.name.starts_with("disk"));
        assert!(disk.partitions.iter().all(|p| p.name.starts_with("disk")));
    }
}
