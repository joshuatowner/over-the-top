//! macOS physical-disk inventory via the IOKit `IOMedia` registry walk
//! (CG4, `XPLAT_COLLECTORS.md` §3): unprivileged
//! `IOServiceMatching("IOMedia")` iteration + CF-property reads, mapped
//! onto the same [`PhysicalDisk`]/[`DiskPartition`] rows the Linux
//! `/sys/block` scanner produces — the DD1 trait and every widget stay
//! untouched.
//!
//! Property keys are pinned against `IOStorageFamily/IOMedia.h`
//! (`"Size"`/`"Whole"`/`"Removable"`) plus the `"BSD Name"` literal
//! (no header constant; confirmed via ioreg/Apple docs). Honest
//! degrades where IOMedia exposes nothing unprivileged:
//!
//! - **identity** (vendor/model/serial) stays `None` — the
//!   `IOBlockStorageDevice`/controller key names need hardware
//!   verification (CG3 §3);
//! - **rotational** stays `None` → [`super::DiskClass::Unknown`] (no
//!   public property);
//! - **bus** proves [`Bus::Nvme`] only via an `IONVMeController`
//!   ancestor ([`io_conforms_to`](crate::xplat) subclass match);
//!   SATA/AHCI refinement waits for the same hardware pass;
//! - **partition `start_sector`** stays 0 — `IOMedia.h` has no offset
//!   key (the documented "unknown geometry" degrade).
//!
//! Windows stays on the sysfs stub's empty inventory: the physical-drive
//! IOCTL path needs elevation verification + GPT/MBR layout parsing
//! (CG3 §3 caveat) — not straightforward, deferred.

// Off-macOS the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
use super::DiskInventoryProvider;
use super::{Bus, DiskPartition, PhysicalDisk};

/// IOMedia property keys (pinned: `IOMedia.h` constants + the `"BSD
/// Name"` literal).
const KEY_BSD_NAME: &str = "BSD Name";
const KEY_SIZE: &str = "Size";
const KEY_WHOLE: &str = "Whole";
const KEY_REMOVABLE: &str = "Removable";
/// `kIOMediaClass` — the media class (subclasses: optical media ride
/// along and are filtered by the disk-name rule below).
const CLASS_IOMEDIA: &str = "IOMedia";
/// The one controller class this v1 can prove unprivileged.
const CLASS_NVME_CONTROLLER: &str = "IONVMeController";
/// Ancestor-hop budget for the bus/whole-ancestor walks.
const MAX_ANCESTRY_HOPS: u32 = 8;

/// Physical-disk inventory backed by the IOKit `IOMedia` walk (CG4).
///
/// Zero shell, zero new crates. Every field degrades per the per-field
/// contract above; an unreadable registry yields an empty inventory
/// (the DD1 container/chroot seam).
pub struct MacOsDiskInventory;

#[cfg(target_os = "macos")]
impl DiskInventoryProvider for MacOsDiskInventory {
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        scan_iomedia()
    }
}

/// One IOMedia's extracted registry fields — plain values so the
/// classification/assembly below stays pure and fixture-testable on
/// every OS.
#[derive(Debug, Default, Clone)]
pub(super) struct MediaFields {
    pub bsd_name: Option<String>,
    pub size_bytes: Option<i64>,
    pub whole: Option<bool>,
    pub removable: Option<bool>,
}

/// Media role behind the DD1 allow-list posture: whole `disk*` media
/// become inventory rows; non-whole `disk*` media (slices, APFS
/// containers/volumes) are partition candidates; everything else
/// (nameless media, optical, non-`disk*` names) is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MediaRole {
    /// Whole `disk*` media → a [`PhysicalDisk`] row.
    WholeDisk,
    /// Non-whole `disk*` media → a [`DiskPartition`] candidate.
    Partition,
    /// Not inventory material.
    Skip,
}

/// Classify one media's fields (pure — fixture tested everywhere). A
/// missing `Whole` property is [`MediaRole::Skip`]: unclassified media
/// are dropped, never guessed (E09 §5 rule 1).
pub(super) fn media_role(fields: &MediaFields) -> MediaRole {
    let named_disk = fields
        .bsd_name
        .as_deref()
        .is_some_and(|name| name.starts_with("disk"));
    if !named_disk {
        return MediaRole::Skip;
    }
    match fields.whole {
        Some(true) => MediaRole::WholeDisk,
        Some(false) => MediaRole::Partition,
        None => MediaRole::Skip,
    }
}

/// Whole-disk row: name/size/removable from the media fields; identity,
/// rotational and class degrade per the module docs (bus is passed in
/// from the ancestor walk).
pub(super) fn disk_from_media(fields: &MediaFields, bus: Bus) -> PhysicalDisk {
    PhysicalDisk {
        name: fields.bsd_name.clone().unwrap_or_default(),
        vendor: None,
        model: None,
        serial: None,
        bus,
        disk_class: super::sysfs::class_of(bus, None),
        size_bytes: non_negative(fields.size_bytes),
        rotational: None,
        removable: fields.removable.unwrap_or(false),
        partitions: Vec::new(),
    }
}

/// Partition row: name/size from the media fields; `start_sector` has
/// no public IOMedia source → 0 (unknown geometry, documented above).
pub(super) fn partition_from_media(fields: &MediaFields) -> DiskPartition {
    DiskPartition {
        name: fields.bsd_name.clone().unwrap_or_default(),
        size_bytes: non_negative(fields.size_bytes),
        start_sector: 0,
    }
}

/// Negative/unreadable sizes → 0 (the sysfs scanner's garbage posture).
fn non_negative(size: Option<i64>) -> u64 {
    size.unwrap_or(0).max(0) as u64
}

// --- macOS-only: the live registry walk -----------------------------------

#[cfg(target_os = "macos")]
fn scan_iomedia() -> Vec<PhysicalDisk> {
    use crate::xplat::{io_object_release, ServiceIterator};
    let Some(iterator) = ServiceIterator::new(CLASS_IOMEDIA) else {
        return Vec::new();
    };
    let mut disks: Vec<PhysicalDisk> = Vec::new();
    // Partition candidates keep their +1 entry handles until attach.
    let mut pending: Vec<(u32, MediaFields)> = Vec::new();
    for entry in iterator {
        let fields = media_fields(entry);
        match media_role(&fields) {
            MediaRole::WholeDisk => {
                let bus = bus_of_ancestry(entry);
                disks.push(disk_from_media(&fields, bus));
                io_object_release(entry);
            }
            MediaRole::Partition => pending.push((entry, fields)),
            MediaRole::Skip => io_object_release(entry),
        }
    }
    attach_partitions(&mut disks, pending);
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    for disk in &mut disks {
        disk.partitions
            .sort_by(|a, b| (a.start_sector, &a.name).cmp(&(b.start_sector, &b.name)));
    }
    disks
}

/// Extract the four DD1-relevant IOMedia properties from one entry's
/// CF-property snapshot (the snapshot is released before returning).
#[cfg(target_os = "macos")]
fn media_fields(entry: u32) -> MediaFields {
    use crate::xplat::{
        cf_dict_bool, cf_dict_i64, cf_dict_string, cf_release, io_entry_properties,
    };
    let Some(props) = io_entry_properties(entry) else {
        return MediaFields::default();
    };
    let fields = MediaFields {
        bsd_name: cf_dict_string(props, KEY_BSD_NAME),
        size_bytes: cf_dict_i64(props, KEY_SIZE),
        whole: cf_dict_bool(props, KEY_WHOLE),
        removable: cf_dict_bool(props, KEY_REMOVABLE),
    };
    cf_release(props);
    fields
}

/// Bus from the ancestor chain: an `IONVMeController` ancestor proves
/// [`Bus::Nvme`]; anything else stays [`Bus::Unknown`] (SATA/AHCI +
/// identity refinement waits for the CG3 hardware pass — never guessed).
#[cfg(target_os = "macos")]
fn bus_of_ancestry(entry: u32) -> Bus {
    use crate::xplat::{io_conforms_to, io_object_release, io_parent_of};
    let mut current = entry; // caller-owned handle
    let mut owned: Option<u32> = None; // the +1 handles this walk holds
    for _ in 0..MAX_ANCESTRY_HOPS {
        let Some(parent) = io_parent_of(current) else {
            break;
        };
        let nvme = io_conforms_to(parent, CLASS_NVME_CONTROLLER);
        if let Some(previous) = owned {
            io_object_release(previous);
        }
        if nvme {
            io_object_release(parent);
            return Bus::Nvme;
        }
        owned = Some(parent);
        current = parent;
    }
    if let Some(previous) = owned {
        io_object_release(previous);
    }
    Bus::Unknown
}

/// BSD name of the nearest whole-disk ancestor of `entry` — the
/// partition attach key; `None` when no whole ancestor answers within
/// the hop budget (orphan partitions drop, the Linux scanner's posture).
#[cfg(target_os = "macos")]
fn whole_ancestor_name(entry: u32) -> Option<String> {
    use crate::xplat::{io_object_release, io_parent_of};
    let mut current = entry;
    let mut owned: Option<u32> = None;
    for _ in 0..MAX_ANCESTRY_HOPS {
        let Some(parent) = io_parent_of(current) else {
            break;
        };
        let fields = media_fields(parent);
        let whole_name = (fields.whole == Some(true))
            .then_some(fields.bsd_name)
            .flatten();
        if let Some(previous) = owned {
            io_object_release(previous);
        }
        if whole_name.is_some() {
            io_object_release(parent);
            return whole_name;
        }
        owned = Some(parent);
        current = parent;
    }
    if let Some(previous) = owned {
        io_object_release(previous);
    }
    None
}

/// Attach each partition candidate to its whole-disk ancestor's row;
/// orphans (ancestor not in the inventory) drop. Releases every pending
/// entry handle.
#[cfg(target_os = "macos")]
fn attach_partitions(disks: &mut [PhysicalDisk], pending: Vec<(u32, MediaFields)>) {
    use crate::xplat::io_object_release;
    for (entry, fields) in pending {
        if let Some(name) = whole_ancestor_name(entry) {
            if let Some(disk) = disks.iter_mut().find(|disk| disk.name == name) {
                disk.partitions.push(partition_from_media(&fields));
            }
        }
        io_object_release(entry);
    }
}
