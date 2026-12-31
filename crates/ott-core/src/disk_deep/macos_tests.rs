//! CG4 macOS IOMedia walk contract tests: the `MediaFields` →
//! role/row mapping (the DD1 allow-list posture ported to the media
//! tree). DF3 adds the volume-name resolver contracts (the pure halves —
//! `slice_base`, `resolve_volume_owner`, `parse_volume_name_attr` — run
//! on every OS). The live IOKit smoke only runs on macOS.

use super::macos::{
    disk_from_media, media_role, parse_volume_name_attr, partition_from_media,
    resolve_volume_owner, slice_base, MediaFields, MediaRole,
};
use super::{Bus, DiskClass, PhysicalDisk};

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

// --- DF3: volume-name resolver contracts ------------------------------------

/// One inventory row (identity/geometry degrade — the resolver reads
/// nothing but the name).
fn disk(name: &str) -> PhysicalDisk {
    PhysicalDisk {
        name: name.to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: Bus::Unknown,
        disk_class: DiskClass::Unknown,
        size_bytes: 0,
        rotational: None,
        removable: false,
        partitions: Vec::new(),
    }
}

/// DF3: the APFS slice/snapshot suffix chain peels down to the whole-disk
/// base (`disk3s1s1` → `disk3`); a trailing digit that is not an `s<N>`
/// slice (the `disk10` namespace) and digit-less names stay untouched.
#[test]
fn slice_base_strips_apfs_slice_and_snapshot_chains() {
    assert_eq!(slice_base("disk3s1s1"), "disk3"); // snapshot → container
    assert_eq!(slice_base("disk3s5"), "disk3"); // volume → container
    assert_eq!(slice_base("disk4s1"), "disk4"); // external slice → whole disk
    assert_eq!(slice_base("disk0"), "disk0"); // whole disk unchanged
    assert_eq!(slice_base("disk10"), "disk10"); // namespace digit ≠ slice
    assert_eq!(slice_base("disks"), "disks"); // no digit tail
    assert_eq!(slice_base("disk1s"), "disk1s"); // `s` without digits
    assert_eq!(slice_base(""), "");
}

/// DF3: the pure resolution — label → first mount whose slice base is an
/// inventory row; unknown labels, empty owners and out-of-inventory bases
/// all degrade to `None` (the click opens nothing, never a guessed disk).
#[test]
fn resolve_volume_owner_joins_the_label_to_its_backing_disk() {
    let owners = vec![
        ("Macintosh HD".to_owned(), "disk3s1s1".to_owned()),
        ("Macintosh HD - Data".to_owned(), "disk3s5".to_owned()),
        ("MyBook".to_owned(), "disk4s1".to_owned()),
    ];
    let inventory = vec![disk("disk0"), disk("disk3"), disk("disk4")];
    // The sealed-system snapshot and its sibling volume ride container disk3.
    assert_eq!(
        resolve_volume_owner("Macintosh HD", &owners, &inventory).as_deref(),
        Some("disk3")
    );
    assert_eq!(
        resolve_volume_owner("Macintosh HD - Data", &owners, &inventory).as_deref(),
        Some("disk3")
    );
    // An external slice resolves onto its whole-disk row.
    assert_eq!(
        resolve_volume_owner("MyBook", &owners, &inventory).as_deref(),
        Some("disk4")
    );
    // Unknown label / empty owners → None.
    assert_eq!(resolve_volume_owner("Nope", &owners, &inventory), None);
    assert_eq!(resolve_volume_owner("Macintosh HD", &[], &inventory), None);
    // A base outside the inventory never resolves.
    let ghost = vec![("Ghost".to_owned(), "disk9s1".to_owned())];
    assert_eq!(resolve_volume_owner("Ghost", &ghost, &inventory), None);
    // Duplicate volume names: the first mount whose base resolves wins.
    let dupes = vec![
        ("Data".to_owned(), "disk9s1".to_owned()),
        ("Data".to_owned(), "disk4s1".to_owned()),
    ];
    assert_eq!(
        resolve_volume_owner("Data", &dupes, &inventory).as_deref(),
        Some("disk4")
    );
}

/// F1 audit: a synthesized APFS container can report `Whole = No` in IOKit
/// and attach as a partition of its physical store instead of becoming a
/// top-level inventory row. The resolver must then open the physical parent
/// (`disk3` rides `disk0`), not dead-end on the missing whole-disk row.
#[test]
fn resolve_volume_owner_falls_back_to_the_physical_parent() {
    let mut physical = disk("disk0");
    physical
        .partitions
        .push(partition_from_media(&media("disk3", 0, Some(false))));
    physical
        .partitions
        .push(partition_from_media(&media("disk3s1", 0, Some(false))));
    let inventory = vec![physical];
    let owners = vec![("Macintosh HD".to_owned(), "disk3s1s1".to_owned())];
    // base = disk3: no whole-disk row, but disk0 carries it as a partition.
    assert_eq!(
        resolve_volume_owner("Macintosh HD", &owners, &inventory).as_deref(),
        Some("disk0")
    );
}

/// F1 audit: the base's own whole-disk row still wins over any partition
/// carry — a top-level `disk3` resolves to `disk3`, never a physical parent
/// that happens to carry a `disk3` partition too.
#[test]
fn resolve_volume_owner_prefers_the_whole_disk_row() {
    let mut carrier = disk("disk0");
    carrier
        .partitions
        .push(partition_from_media(&media("disk3", 0, Some(false))));
    let inventory = vec![disk("disk3"), carrier];
    let owners = vec![("Macintosh HD".to_owned(), "disk3s1s1".to_owned())];
    assert_eq!(
        resolve_volume_owner("Macintosh HD", &owners, &inventory).as_deref(),
        Some("disk3")
    );
}

/// One well-formed `getattrlist` buffer: `[u32 length][i32
/// attr_dataoffset = 8][u32 attr_length][name + NUL]` — the man page's
/// layout for a lone `ATTR_VOL_NAME` attribute (the name lands at buffer
/// offset 12 = 4 + dataoffset).
fn attr_buf(name: &[u8]) -> Vec<u8> {
    let attr_len = name.len() + 1;
    let total = 4 + 8 + attr_len;
    let mut buf = Vec::new();
    buf.extend_from_slice(&(total as u32).to_le_bytes());
    buf.extend_from_slice(&8i32.to_le_bytes());
    buf.extend_from_slice(&(attr_len as u32).to_le_bytes());
    buf.extend_from_slice(name);
    buf.push(0);
    buf
}

/// DF3: the attrbuffer parser reads the kernel's volume name and degrades
/// every garbage posture (short buffer, negative/out-of-bounds offset or
/// length, empty or non-UTF-8 name) to `None`.
#[test]
fn parse_volume_name_attr_reads_the_kernel_buffer() {
    assert_eq!(
        parse_volume_name_attr(&attr_buf(b"Macintosh HD")).as_deref(),
        Some("Macintosh HD")
    );
    // Short buffer: the length field + attrreference must fit.
    assert_eq!(parse_volume_name_attr(&attr_buf(b"x")[..10]), None);
    // Negative dataoffset.
    let mut neg = attr_buf(b"x");
    neg[4..8].copy_from_slice(&(-8i32).to_le_bytes());
    assert_eq!(parse_volume_name_attr(&neg), None);
    // dataoffset past the buffer.
    let mut far = attr_buf(b"x");
    far[4..8].copy_from_slice(&5000i32.to_le_bytes());
    assert_eq!(parse_volume_name_attr(&far), None);
    // attr_length past the buffer (a truncated copy).
    let mut long = attr_buf(b"x");
    long[8..12].copy_from_slice(&5000u32.to_le_bytes());
    assert_eq!(parse_volume_name_attr(&long), None);
    // Empty name (NUL only) and non-UTF-8 name → None.
    assert_eq!(parse_volume_name_attr(&attr_buf(b"")), None);
    assert_eq!(parse_volume_name_attr(&attr_buf(&[0xFF, 0xFE])), None);
    // Missing NUL: the bounded attribute bytes are the name.
    let mut nonul = Vec::new();
    nonul.extend_from_slice(&15u32.to_le_bytes());
    nonul.extend_from_slice(&8i32.to_le_bytes());
    nonul.extend_from_slice(&3u32.to_le_bytes());
    nonul.extend_from_slice(b"abc");
    assert_eq!(parse_volume_name_attr(&nonul).as_deref(), Some("abc"));
}

/// DF3: the public resolver never guesses — an unmatchable label with an
/// empty inventory is `None` on every OS (off macOS the live probe never
/// runs; on macOS no mount can carry the gibberish name).
#[test]
fn volume_owner_never_guesses() {
    assert_eq!(
        super::macos::volume_owner("zz-no-such-volume-zz", &[disk("disk3")]),
        None
    );
    assert_eq!(super::macos::volume_owner("Macintosh HD", &[]), None);
}
