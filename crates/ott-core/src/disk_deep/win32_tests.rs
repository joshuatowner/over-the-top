//! T7a Windows inventory contract tests: the pure byte-buffer parsers
//! (`STORAGE_DEVICE_DESCRIPTOR` / seek penalty / length chain) and the
//! row assembly — fixture-tested on every OS, the `macos_tests.rs`
//! posture. The live IOCTL path only runs on Windows.

use super::win32::{
    bus_of_type, descriptor_fields, disk_from_fields, disk_size_from_geometry_ex, drive_name,
    length_from_info, rotational_from_seek_penalty, DescriptorFields,
    IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_DISK_GET_LENGTH_INFO, IOCTL_STORAGE_QUERY_PROPERTY,
};
use super::{Bus, DiskClass};

/// `CTL_CODE` (winioctl.h): `(device << 16) | (access << 14) |
/// (function << 2) | method` — recomputed here so a typo in any of the
/// three module constants cannot pass unnoticed.
const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

/// The three IOCTL codes match the SDK's `CTL_CODE` encoding:
/// `FILE_DEVICE_MASS_STORAGE = 0x2D`, `FILE_DEVICE_DISK = 0x07`,
/// `METHOD_BUFFERED = 0`, `FILE_ANY_ACCESS = 0`, `FILE_READ_ACCESS = 1`
/// (the LENGTH_INFO access bits are part of the dispatched code).
#[test]
fn ioctl_codes_match_the_sdk_ctl_code_encoding() {
    assert_eq!(
        IOCTL_STORAGE_QUERY_PROPERTY,
        ctl_code(0x2D, 0x0500, 0, 0),
        "IOCTL_STORAGE_QUERY_PROPERTY"
    );
    assert_eq!(
        IOCTL_DISK_GET_LENGTH_INFO,
        ctl_code(0x07, 0x0017, 0, 1),
        "IOCTL_DISK_GET_LENGTH_INFO (FILE_READ_ACCESS!)"
    );
    assert_eq!(
        IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
        ctl_code(0x07, 0x0028, 0, 0),
        "IOCTL_DISK_GET_DRIVE_GEOMETRY_EX"
    );
}

/// Append one NUL-terminated ID string at the current tail; the
/// returned structure-relative offset is 0 for `None` (absent).
fn append_string(buf: &mut Vec<u8>, text: Option<&str>) -> u32 {
    let Some(text) = text else {
        return 0;
    };
    let offset = buf.len() as u32;
    buf.extend_from_slice(text.as_bytes());
    buf.push(0);
    offset
}

/// Build a `STORAGE_DEVICE_DESCRIPTOR` fixture: the 36-byte fixed
/// header with the given offsets, then the ID strings appended in
/// descriptor order (vendor, model, revision, serial).
fn descriptor_fixture(
    vendor: Option<&str>,
    model: Option<&str>,
    serial: Option<&str>,
    bus_type: i32,
    removable: bool,
) -> Vec<u8> {
    let mut buf = vec![0u8; 36];
    let vendor_off = append_string(&mut buf, vendor);
    let model_off = append_string(&mut buf, model);
    append_string(&mut buf, None); // ProductRevisionOffset stays absent
    let serial_off = append_string(&mut buf, serial);
    buf[10] = u8::from(removable);
    buf[12..16].copy_from_slice(&vendor_off.to_le_bytes());
    buf[16..20].copy_from_slice(&model_off.to_le_bytes());
    buf[24..28].copy_from_slice(&serial_off.to_le_bytes());
    buf[28..32].copy_from_slice(&(bus_type as u32).to_le_bytes());
    buf
}

/// A realistic NVMe descriptor (vendor absent — NVMe reports the model
/// on `ProductIdOffset` only) parses identity + bus + removable.
#[test]
fn descriptor_parses_a_realistic_nvme_buffer() {
    let buf = descriptor_fixture(
        None,
        Some("Samsung SSD 970 EVO Plus 1TB"),
        Some("S4EVFN0RB12345X"),
        17,
        false,
    );
    let fields = descriptor_fields(&buf).expect("fixed header present");
    assert_eq!(fields.vendor, None);
    assert_eq!(
        fields.model.as_deref(),
        Some("Samsung SSD 970 EVO Plus 1TB")
    );
    assert_eq!(fields.serial.as_deref(), Some("S4EVFN0RB12345X"));
    assert_eq!(fields.bus_type, 17);
    assert!(!fields.removable);
}

/// A SATA descriptor: padded vendor ID and serial read trimmed (the
/// sysfs "trim on read" posture; field reports show Win10 serials with
/// leading spaces).
#[test]
fn descriptor_trims_padded_identity_strings() {
    let buf = descriptor_fixture(
        Some("ATA     "),
        Some("ST31000340AS"),
        Some("  5YT1ABCDEF"),
        11,
        false,
    );
    let fields = descriptor_fields(&buf).expect("fixed header present");
    assert_eq!(fields.vendor.as_deref(), Some("ATA"));
    assert_eq!(fields.model.as_deref(), Some("ST31000340AS"));
    assert_eq!(fields.serial.as_deref(), Some("5YT1ABCDEF"));
    assert_eq!(fields.bus_type, 11);
}

/// Per-field degrade: absent offsets (0), out-of-bounds offsets,
/// unterminated strings, empty strings and non-UTF8 bytes each yield
/// `None` for their own field only — the rest still parse.
#[test]
fn descriptor_degrades_per_field() {
    // Offsets pointing past the buffer.
    let mut buf = descriptor_fixture(None, None, None, 0, false);
    buf[12..16].copy_from_slice(&9999u32.to_le_bytes());
    buf[16..20].copy_from_slice(&9999u32.to_le_bytes());
    let fields = descriptor_fields(&buf).expect("fixed header present");
    assert_eq!(fields.vendor, None);
    assert_eq!(fields.model, None);

    // Unterminated string: offset valid, no NUL before the buffer end.
    let mut buf = vec![0u8; 49];
    buf[12..16].copy_from_slice(&36u32.to_le_bytes());
    buf[36..].copy_from_slice(b"NO-TERMINATOR");
    assert_eq!(descriptor_fields(&buf).unwrap().vendor, None);

    // Empty (whitespace-only) string → None, not an empty Some.
    let mut buf = vec![0u8; 40];
    buf[12..16].copy_from_slice(&36u32.to_le_bytes());
    buf[36] = 0;
    assert_eq!(descriptor_fields(&buf).unwrap().vendor, None);

    // Non-UTF8 bytes → None (descriptor strings are ASCII per the SDK).
    let mut buf = vec![0u8; 40];
    buf[12..16].copy_from_slice(&36u32.to_le_bytes());
    buf[36] = 0xFF;
    buf[37] = 0;
    assert_eq!(descriptor_fields(&buf).unwrap().vendor, None);
}

/// Buffers shorter than the 36-byte fixed header never parse; a
/// bare header (all offsets 0) yields the all-`None` row shape — the
/// descriptor-query-failure degrade.
#[test]
fn descriptor_rejects_short_and_bare_buffers() {
    for len in 0..36 {
        assert!(descriptor_fields(&vec![0u8; len]).is_none(), "len {len}");
    }
    let fields = descriptor_fields(&[0u8; 36]).expect("bare header parses");
    assert_eq!(
        fields,
        DescriptorFields::default(),
        "bare header → all-None fields, bus 0, not removable"
    );
}

/// Bus mapping: only NVMe/SATA/MMC prove their variant; the whole rest
/// of the SDK enum (USB, SCSI, SAS, RAID, ATA/ATAPI, virtual, …) and
/// garbage values stay [`Bus::Unknown`] — dim, never guessed.
#[test]
fn bus_mapping_covers_the_sdk_enum() {
    assert_eq!(bus_of_type(17), Bus::Nvme);
    assert_eq!(bus_of_type(11), Bus::Sata);
    assert_eq!(bus_of_type(13), Bus::Mmc);
    for unknown in [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 15, 16, 18, 19, 20, 127, -1, 9999,
    ] {
        assert_eq!(bus_of_type(unknown), Bus::Unknown, "bus type {unknown}");
    }
}

/// Seek-penalty parse: the BOOLEAN at offset 8 is the rotational flag
/// (`true` = spinning rust); short buffers degrade to `None`, and the
/// Version/Size header fields are not gated on.
#[test]
fn seek_penalty_parses_the_rotational_flag() {
    let mut hdd = vec![0u8; 12];
    hdd[8] = 1;
    assert_eq!(rotational_from_seek_penalty(&hdd), Some(true));
    let mut ssd = vec![0u8; 12];
    ssd[0..8].copy_from_slice(&[7u8; 8]); // Version/Size garbage is ignored
    assert_eq!(rotational_from_seek_penalty(&ssd), Some(false));
    assert_eq!(rotational_from_seek_penalty(&[0u8; 8]), None);
    assert_eq!(rotational_from_seek_penalty(&[]), None);
}

/// Length-chain parsers: `GET_LENGTH_INFORMATION.Length` @0 and
/// `DISK_GEOMETRY_EX.DiskSize` @24, little-endian i64; negative or
/// short buffers → `None` (garbage, never capacity).
#[test]
fn length_chain_parsers() {
    let mut info = [0u8; 16];
    info[0..8].copy_from_slice(&500_107_862_016i64.to_le_bytes());
    assert_eq!(length_from_info(&info), Some(500_107_862_016));
    info[0..8].copy_from_slice(&(-1i64).to_le_bytes());
    assert_eq!(length_from_info(&info), None);
    assert_eq!(length_from_info(&[0u8; 4]), None);

    let mut geometry = [0u8; 40];
    geometry[24..32].copy_from_slice(&1_000_204_886_016i64.to_le_bytes());
    assert_eq!(
        disk_size_from_geometry_ex(&geometry),
        Some(1_000_204_886_016)
    );
    geometry[24..32].copy_from_slice(&(-5i64).to_le_bytes());
    assert_eq!(disk_size_from_geometry_ex(&geometry), None);
    assert_eq!(disk_size_from_geometry_ex(&[0u8; 24]), None);
}

/// Row assembly: the DD2 probe-name vocabulary, the shared class
/// derivation (NVMe → always SSD; else rotational), removable
/// pass-through, capacity pass-through and the deferred (empty)
/// partition list.
#[test]
fn disk_from_fields_assembles_the_row() {
    let nvme = descriptor_fixture(
        None,
        Some("WD_BLACK SN770 1TB"),
        Some("2301008080808000"),
        17,
        false,
    );
    let nvme_fields = descriptor_fields(&nvme).unwrap();
    let disk = disk_from_fields(3, &nvme_fields, None, 1_000_204_886_016);
    assert_eq!(disk.name, "PhysicalDrive3");
    assert_eq!(disk.model.as_deref(), Some("WD_BLACK SN770 1TB"));
    assert_eq!(disk.bus, Bus::Nvme);
    assert_eq!(
        disk.disk_class,
        DiskClass::NvmeSsd,
        "NVMe is SSD by construction"
    );
    assert_eq!(disk.size_bytes, 1_000_204_886_016);
    assert!(disk.partitions.is_empty(), "GPT/MBR lane deferred (DE1 §3)");

    let rotational = descriptor_fixture(Some("ATA"), Some("ST31000340AS"), None, 11, false);
    let fields = descriptor_fields(&rotational).unwrap();
    assert_eq!(
        disk_from_fields(0, &fields, Some(true), 500_107_862_016).disk_class,
        DiskClass::Hdd
    );
    assert_eq!(
        disk_from_fields(0, &fields, Some(false), 500_107_862_016).disk_class,
        DiskClass::Ssd
    );
    assert_eq!(
        disk_from_fields(0, &fields, None, 0).disk_class,
        DiskClass::Unknown
    );

    let mut usb = descriptor_fixture(None, Some("MassStorage Device"), None, 7, true);
    usb[10] = 1;
    let fields = descriptor_fields(&usb).unwrap();
    let disk = disk_from_fields(1, &fields, None, 0);
    assert_eq!(disk.bus, Bus::Unknown, "USB stays honestly opaque");
    assert!(disk.removable);
}

/// The row name is the DD2 `disk_io/win32.rs` join vocabulary.
#[test]
fn drive_name_is_the_dd2_probe_vocabulary() {
    assert_eq!(drive_name(0), "PhysicalDrive0");
    assert_eq!(drive_name(31), "PhysicalDrive31");
}
