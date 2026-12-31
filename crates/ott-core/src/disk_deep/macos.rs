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
//!
//! DF3 adds the volume-name resolver below: the disk panel's macOS rows
//! carry the *volume* name (`Macintosh HD`), which no `disk*` name-suffix
//! rule can claim — [`volume_owner`] walks the mount table back to the
//! inventory disk the click should open.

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
        partname: None,
        fs_type: None,
        fs_label: None,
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

// --- DF3: volume-name panel rows → inventory disk --------------------------

/// DF3: one mount-table row — the `statfs` pair the resolver joins on.
pub(super) struct MountRow {
    /// `f_mntfromname` stripped of the `/dev/` prefix (sysinfo's
    /// `get_bsd_name` posture): the mount device's BSD name (`disk3s1s1`).
    pub bsd_name: String,
    /// `f_mntonname` — the mount point (`/`), the getattrlist probe path.
    pub mount_point: String,
}

/// DF3: strip the APFS slice/snapshot suffix chain — the container →
/// volume → snapshot hierarchy hangs every mounted filesystem off its
/// whole-disk `disk<N>` base (`disk3s1s1` → `disk3`, `disk4s1` → `disk4`,
/// `disk0` → `disk0`; the diskutil BSD-name convention). Pure string walk:
/// peel trailing `s<N>` groups (N = one or more digits); a digit run not
/// preceded by `s` (the `disk10` namespace) stops the walk.
pub(super) fn slice_base(bsd: &str) -> &str {
    let mut end = bsd.len();
    while end > 0 {
        let mut digits_start = end;
        while digits_start > 0 && bsd.as_bytes()[digits_start - 1].is_ascii_digit() {
            digits_start -= 1;
        }
        if digits_start == end || digits_start == 0 || bsd.as_bytes()[digits_start - 1] != b's' {
            break;
        }
        end = digits_start - 1;
    }
    &bsd[..end]
}

/// DF3: the pure resolution — a clicked panel label (macOS rows carry the
/// volume name) → the inventory disk backing its mount. `owners` pairs
/// each mount's volume name with its device BSD name; the first mount
/// whose slice base ([`slice_base`]) resolves onto an inventory disk wins
/// — a label whose bases are all unresolvable (or absent) resolves to
/// `None`: the click opens nothing, never a guessed disk.
pub(super) fn resolve_volume_owner(
    label: &str,
    owners: &[(String, String)],
    inventory: &[PhysicalDisk],
) -> Option<String> {
    owners
        .iter()
        .filter(|(name, _)| name == label)
        .filter_map(|(_, bsd)| {
            let base = slice_base(bsd);
            owner_disk_for_base(inventory, base).map(str::to_owned)
        })
        .next()
}

/// F1: the inventory disk a slice base opens — the base's own whole-disk
/// row when the inventory holds it, otherwise the physical disk carrying
/// the base as a partition: a synthesized APFS container can report
/// `Whole = No` in IOKit and attach under its physical store (`disk3` →
/// `disk0`), where the whole-disk-row lookup alone finds nothing. `None`
/// when neither holds — never a guessed disk.
fn owner_disk_for_base<'a>(inventory: &'a [PhysicalDisk], base: &str) -> Option<&'a str> {
    if let Some(disk) = inventory.iter().find(|disk| disk.name == base) {
        return Some(disk.name.as_str());
    }
    inventory
        .iter()
        .find(|disk| disk.partitions.iter().any(|part| part.name == base))
        .map(|disk| disk.name.as_str())
}

/// DF3: parse one `getattrlist` volume-attribute buffer (the pure half of
/// the live probe — fixture-tested on every OS). Pinned against the XNU
/// `getattrlist.2` "ATTRIBUTE BUFFER" section: the buffer leads with a
/// `u32` total length (including itself), then the requested attributes in
/// man-page order, each 4-byte aligned. Requesting `ATTR_VOL_NAME` alone
/// (the man page: `ATTR_VOL_INFO` is required only alongside *other*
/// volume attributes) yields exactly one attribute — an `attrreference_t`
/// (`i32 attr_dataoffset` then `u32 attr_length`, the man page's field
/// order = the libc crate's declaration) whose `attr_dataoffset` points at
/// the UTF-8 NUL-terminated name, measured from the attrreference itself.
/// Garbage postures (short buffer, negative or out-of-bounds offset,
/// empty or non-UTF-8 name) degrade to `None` — never a guessed name.
pub(super) fn parse_volume_name_attr(buf: &[u8]) -> Option<String> {
    // [u32 length][attrreference: i32 dataoffset @4, u32 length @8][name]
    if buf.len() < 12 {
        return None;
    }
    let dataoffset = i32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let attr_len = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize;
    if dataoffset < 0 {
        return None;
    }
    let start = 4usize.checked_add(dataoffset as usize)?;
    let end = start.checked_add(attr_len)?;
    if end > buf.len() {
        return None;
    }
    let raw = &buf[start..end];
    let raw = match raw.iter().position(|&b| b == 0) {
        Some(nul) => &raw[..nul],
        None => raw,
    };
    let name = std::str::from_utf8(raw).ok()?;
    (!name.is_empty()).then(|| name.to_owned())
}

// --- DF3 live probes (macOS only) -------------------------------------------

/// DF3: `getfsstat` — the mount table as typed `statfs` rows. Two-pass
/// (size, then fill; the sysinfo 0.40 `get_list` pattern). `statfs` is the
/// `__DARWIN_STRUCT_STATFS64` layout (XNU `bsd/sys/mount.h`: 64-bit ino_t
/// on every supported target — the legacy shadow-copy struct is the
/// `!__DARWIN_64_BIT_INO_T` compatibility path), the declaration the libc
/// crate ships and sysinfo reads in production.
///
/// F1: the fill pass takes the buffer size in **bytes** — XNU derives its
/// entry budget as `maxcount = bufsize / sizeof(statfs)` by integer
/// division (`vfs_syscalls.c` `__mac_getfsstat`), so passing the element
/// count sized the budget below one row and filled 0 entries. The byte
/// size goes through `checked_mul` + `c_int::try_from` (the kernel rejects
/// `bufsize > INT_MAX`), and the filled count is clamped to the allocation
/// (the kernel caps it at `maxcount`; the clamp only guards a hypothetical
/// libc/kernel row-layout drift).
#[cfg(target_os = "macos")]
fn mount_rows() -> Vec<MountRow> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count < 1 {
        return Vec::new();
    }
    let count = count as usize;
    let mut buf: Vec<libc::statfs> = Vec::with_capacity(count);
    buf.resize_with(count, || unsafe { std::mem::zeroed() });
    let Some(byte_size) = count.checked_mul(std::mem::size_of::<libc::statfs>()) else {
        return Vec::new();
    };
    let Ok(byte_size) = libc::c_int::try_from(byte_size) else {
        return Vec::new();
    };
    let filled = unsafe { libc::getfsstat(buf.as_mut_ptr(), byte_size, libc::MNT_NOWAIT) };
    if filled < 1 {
        return Vec::new();
    }
    let filled = (filled as usize).min(count);
    buf[..filled].iter().filter_map(mount_row_of).collect()
}

/// One statfs row → [`MountRow`]: the kernel NUL-terminates both name
/// fields (sysinfo's `CStr::from_ptr` posture); an empty half or a device
/// path outside `/dev/` drops the row (sysinfo's `get_bsd_name` strip).
#[cfg(target_os = "macos")]
fn mount_row_of(entry: &libc::statfs) -> Option<MountRow> {
    let from = unsafe { std::ffi::CStr::from_ptr(entry.f_mntfromname.as_ptr()) }.to_string_lossy();
    let to = unsafe { std::ffi::CStr::from_ptr(entry.f_mntonname.as_ptr()) }.to_string_lossy();
    let bsd = from.strip_prefix("/dev/")?;
    (!bsd.is_empty() && !to.is_empty()).then(|| MountRow {
        bsd_name: bsd.to_owned(),
        mount_point: to.into_owned(),
    })
}

/// DF3: the volume name of one mount point — `getattrlist` with
/// `volattr = ATTR_VOL_NAME` alone (the man page: `ATTR_VOL_INFO` is
/// required only alongside *other* volume attributes, and volume
/// attributes cannot mix with common/dir/file/fork ones — none are
/// requested; the probe `diskarbitrationd` itself runs, unprivileged).
/// The kernel packs the one attribute after the 4-byte length field; the
/// pure [`parse_volume_name_attr`] reads it back. Unreadable paths and
/// filesystems without a volume name degrade to `None`.
#[cfg(target_os = "macos")]
fn volume_name_of(mount_point: &str) -> Option<String> {
    let mut attrlist = unsafe { std::mem::zeroed::<libc::attrlist>() };
    attrlist.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    attrlist.volattr = libc::ATTR_VOL_NAME;
    // 4-byte length field + attrreference (8) + the man page's name cap
    // (NAME_MAX 1024 + its NUL): 12 + 1025 = 1037 is the honest worst
    // case — 1040 carries margin, and truncation degrades to None.
    let mut buf = [0u8; 1040];
    let path = std::ffi::CString::new(mount_point).ok()?;
    let rc = unsafe {
        libc::getattrlist(
            path.as_ptr(),
            std::ptr::addr_of_mut!(attrlist).cast::<libc::c_void>(),
            buf.as_mut_ptr().cast::<libc::c_void>(),
            buf.len(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    parse_volume_name_attr(&buf)
}

/// DF3: resolve a clicked disk-panel label to the inventory disk backing
/// it. Linux/Windows rows key on device names [`super::parent_disk_for`]
/// already claims; macOS rows carry the **volume name** (sysinfo maps
/// `Disk::name()` from `kCFURLVolumeNameKey` — `Macintosh HD`, never
/// `disk3s1s1`), so no name-suffix rule can claim them and the click was
/// a silent dead end. This walks the mount table (`getfsstat`), reads each
/// mount's volume name unprivileged (`getattrlist` `ATTR_VOL_NAME`), joins
/// the label, strips the APFS slice/snapshot suffix chain and hands back
/// the inventory disk that base rides on (its whole-disk row, or the
/// physical parent when a synthesized container attaches as a partition)
/// — the click opens that disk's Deep-Dive. Off macOS (or unresolvable)
/// this is `None`: never a guessed disk.
pub fn volume_owner(label: &str, inventory: &[PhysicalDisk]) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let owners: Vec<(String, String)> = mount_rows()
            .iter()
            .filter_map(|row| {
                volume_name_of(&row.mount_point).map(|name| (name, row.bsd_name.clone()))
            })
            .collect();
        resolve_volume_owner(label, &owners, inventory)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (label, inventory);
        None
    }
}
