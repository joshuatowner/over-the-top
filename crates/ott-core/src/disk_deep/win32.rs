//! T7a: Windows physical-disk inventory over the unprivileged
//! storage-query lane (DE1 `DISK_PRIORS_TECH.md` §0/§3): enumerate
//! `\\.\PhysicalDrive<N>` with a query-only `CreateFileW` (access mask
//! 0 — zero UAC, the smartmontools `m_admin` fallback pattern) and read
//! identity/bus/rotational/capacity through `IOCTL_STORAGE_QUERY_PROPERTY`
//! and `IOCTL_DISK_GET_LENGTH_INFO` — the lanes DE1 source-verifies as
//! admin-free on Win10+.
//!
//! Struct layouts and IOCTL codes are pinned against the local Windows
//! SDK 10.0.18362.0 (`ntddstor.h` / `um/winioctl.h`), not memory:
//!
//! - `STORAGE_DEVICE_DESCRIPTOR` fixed header (36 B): Version@0
//!   Size@4 DeviceType@8 DeviceTypeModifier@9 RemovableMedia@10
//!   CommandQueueing@11 VendorIdOffset@12 ProductIdOffset@16
//!   ProductRevisionOffset@20 SerialNumberOffset@24 BusType@28
//!   RawPropertiesLength@32, then `RawDeviceProperties` — the ID
//!   strings are NUL-terminated ASCII at structure-relative offsets
//!   (0 = absent). **There is no `VendorOffset` member** (the SDK
//!   field list is authoritative; the vendor ID rides
//!   `VendorIdOffset`).
//! - Bus mapping: `BusTypeNvme`(17) → [`Bus::Nvme`], `BusTypeSata`(11)
//!   → [`Bus::Sata`], `BusTypeMmc`(13) → [`Bus::Mmc`]; USB(7),
//!   SCSI(1), SAS(10), RAID(8), ATA/ATAPI(2/3), Virtual(14) and
//!   everything else stay [`Bus::Unknown`] — the DD1 "dim, never
//!   guessed" posture (the enum carries no USB/SCSI variants; DE1 §2
//!   keeps bridge buses honestly opaque).
//! - Rotational: `StorageDeviceSeekPenaltyProperty`(7) →
//!   `DEVICE_SEEK_PENALTY_DESCRIPTOR.IncursSeekPenalty`@8 (true =
//!   spinning rust); a failed query degrades to `None`, never a guess.
//! - Capacity: `IOCTL_DISK_GET_LENGTH_INFO` (`0x0007_405C` — the
//!   FILE_READ_ACCESS access bits are part of the dispatched code) →
//!   `GET_LENGTH_INFORMATION.Length` (i64); fallback
//!   `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` (`0x0007_00A0`) → `DiskSize`
//!   @24 ("must always be correct", SDK comment); neither answering →
//!   0 (the sysfs scanner's unreadable-capacity posture).
//! - **Partitions stay empty:** the GPT/MBR layout lane
//!   (`IOCTL_DISK_GET_DRIVE_LAYOUT_EX` family) is admin-only per DE1
//!   §3 — deferred, and the ledger degrades per field, never per view.
//! - A drive whose handle opens but whose descriptor query fails still
//!   yields a row (name + capacity; identity `None`, bus `Unknown`) —
//!   the macOS/Linux inventory precedent.
//!
//! The parsers are pure byte-buffer functions, fixture-tested on every
//! OS in `win32_tests.rs`; the live IOCTL path is
//! `#[cfg(target_os = "windows")]`.

// Off-Windows the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `disk_io/win32.rs` pattern).
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use super::sysfs::class_of;
use super::{Bus, PhysicalDisk};

// --- Pure constants + parsers (fixture-tested on every OS) ---------------

/// `STORAGE_PROPERTY_ID` (ntddstor.h): the two property queries this
/// module issues.
const PROPERTY_DEVICE: u32 = 0;
const PROPERTY_SEEK_PENALTY: u32 = 7;
/// `STORAGE_QUERY_TYPE::PropertyStandardQuery` (ntddstor.h).
const QUERY_STANDARD: u32 = 0;

/// `IOCTL_STORAGE_QUERY_PROPERTY` = `CTL_CODE(FILE_DEVICE_MASS_STORAGE
/// = 0x2D, 0x0500, METHOD_BUFFERED, FILE_ANY_ACCESS)`.
pub(super) const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
/// `IOCTL_DISK_GET_LENGTH_INFO` = `CTL_CODE(FILE_DEVICE_DISK = 0x07,
/// 0x0017, METHOD_BUFFERED, FILE_READ_ACCESS)`.
pub(super) const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;
/// `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` = `CTL_CODE(0x07, 0x0028,
/// METHOD_BUFFERED, FILE_ANY_ACCESS)`.
pub(super) const IOCTL_DISK_GET_DRIVE_GEOMETRY_EX: u32 = 0x0007_00A0;

/// `STORAGE_DEVICE_DESCRIPTOR` fixed-header length (through
/// `RawPropertiesLength`); `RawDeviceProperties` starts right after.
const DESCRIPTOR_FIXED_LEN: usize = 36;
/// Structure-relative offsets of the DD1-relevant descriptor fields.
const OFF_REMOVABLE: usize = 10;
const OFF_VENDOR_ID: usize = 12;
const OFF_PRODUCT_ID: usize = 16;
const OFF_SERIAL: usize = 24;
const OFF_BUS_TYPE: usize = 28;
/// `DEVICE_SEEK_PENALTY_DESCRIPTOR` minimum viable buffer
/// (Version@0 Size@4 BOOLEAN@8).
const SEEK_PENALTY_MIN_LEN: usize = 9;
/// `DiskSize` byte offset inside `DISK_GEOMETRY_EX` (24 = sizeof
/// `DISK_GEOMETRY`: i64 + i32 + 3×u32, 8-aligned).
const GEOMETRY_EX_DISK_SIZE_OFF: usize = 24;

/// `STORAGE_BUS_TYPE` values with a [`Bus`] counterpart (ntddstor.h
/// enum; every other value maps to [`Bus::Unknown`]).
const BUS_SATA: i32 = 11;
const BUS_MMC: i32 = 13;
const BUS_NVME: i32 = 17;

/// One `STORAGE_DEVICE_DESCRIPTOR`'s DD1-relevant fields — plain
/// values so the assembly stays pure and fixture-testable on every OS.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct DescriptorFields {
    /// `VendorIdOffset` string (the vendor ID, e.g. `"ATA"`); `None`
    /// when the device reports none.
    pub vendor: Option<String>,
    /// `ProductIdOffset` string (the model/product name).
    pub model: Option<String>,
    /// `SerialNumberOffset` string.
    pub serial: Option<String>,
    /// Raw `BusType` enum value (mapped by [`bus_of_type`]).
    pub bus_type: i32,
    /// `RemovableMedia` flag (USB sticks, card readers, hot-swap bays).
    pub removable: bool,
}

/// Parse a raw `StorageDeviceProperty` output buffer into
/// [`DescriptorFields`]. `None` only when the buffer is too short for
/// the fixed header (malformed → never a panic); every ID string
/// degrades independently (offset 0 / out of bounds / unterminated /
/// empty → `None`).
pub(super) fn descriptor_fields(buf: &[u8]) -> Option<DescriptorFields> {
    if buf.len() < DESCRIPTOR_FIXED_LEN {
        return None;
    }
    Some(DescriptorFields {
        vendor: string_at(buf, u32_at(buf, OFF_VENDOR_ID)),
        model: string_at(buf, u32_at(buf, OFF_PRODUCT_ID)),
        serial: string_at(buf, u32_at(buf, OFF_SERIAL)),
        bus_type: u32_at(buf, OFF_BUS_TYPE) as i32,
        removable: buf[OFF_REMOVABLE] != 0,
    })
}

/// Little-endian u32 at `off`; zero when out of bounds (defensive —
/// the fixed-header callers are already length-checked).
fn u32_at(buf: &[u8], off: usize) -> u32 {
    if off + 4 > buf.len() {
        return 0;
    }
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// NUL-terminated ASCII string at a descriptor-relative `offset`;
/// `None` for offset 0 (absent), out of bounds, unterminated, or empty
/// after trim. Padded vendor IDs (`"ATA     "`) and padded serials
/// (`" SERIAL-1"`, a field-report on Win10) read clean — the sysfs
/// "trim on read" posture.
fn string_at(buf: &[u8], offset: u32) -> Option<String> {
    if offset == 0 {
        return None;
    }
    let start = offset as usize;
    if start >= buf.len() {
        return None;
    }
    let rest = &buf[start..];
    let nul = rest.iter().position(|&b| b == 0)?;
    let text = std::str::from_utf8(&rest[..nul]).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// `STORAGE_BUS_TYPE` → [`Bus`] (pure): NVMe/SATA/MMC prove their
/// variant; USB, SCSI, SAS, RAID, ATA/ATAPI, virtual and everything
/// else stay [`Bus::Unknown`] — dim, never guessed.
pub(super) fn bus_of_type(bus_type: i32) -> Bus {
    match bus_type {
        BUS_NVME => Bus::Nvme,
        BUS_SATA => Bus::Sata,
        BUS_MMC => Bus::Mmc,
        _ => Bus::Unknown,
    }
}

/// Parse a raw `StorageDeviceSeekPenaltyProperty` output buffer
/// (`DEVICE_SEEK_PENALTY_DESCRIPTOR`: Version@0 Size@4
/// IncursSeekPenalty@8) into the rotational flag: `Some(true)` =
/// spinning rust, `Some(false)` = solid state. `None` when the buffer
/// is too short (the query failed or degraded — never guessed).
pub(super) fn rotational_from_seek_penalty(buf: &[u8]) -> Option<bool> {
    if buf.len() < SEEK_PENALTY_MIN_LEN {
        return None;
    }
    Some(buf[8] != 0)
}

/// Parse a raw `IOCTL_DISK_GET_LENGTH_INFO` output buffer
/// (`GET_LENGTH_INFORMATION`: `Length` i64 @0); negative or short
/// buffers → `None` (garbage posture).
pub(super) fn length_from_info(buf: &[u8]) -> Option<u64> {
    i64_at(buf, 0).and_then(non_negative)
}

/// Parse a raw `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` output buffer's
/// `DiskSize` (i64 @24 — "must always be correct" per the SDK
/// comment); the fallback when `LENGTH_INFO` fails.
pub(super) fn disk_size_from_geometry_ex(buf: &[u8]) -> Option<u64> {
    i64_at(buf, GEOMETRY_EX_DISK_SIZE_OFF).and_then(non_negative)
}

/// Little-endian i64 at `off`; `None` when out of bounds.
fn i64_at(buf: &[u8], off: usize) -> Option<i64> {
    if off + 8 > buf.len() {
        return None;
    }
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&buf[off..off + 8]);
    Some(i64::from_le_bytes(bytes))
}

/// Negative sizes are garbage, never capacity.
fn non_negative(value: i64) -> Option<u64> {
    (value >= 0).then_some(value as u64)
}

/// Row name: `PhysicalDrive<N>` — the same probe-index vocabulary the
/// DD2 `disk_io/win32.rs` counters join on.
pub(super) fn drive_name(number: u32) -> String {
    format!("PhysicalDrive{number}")
}

/// Assemble one [`PhysicalDisk`] row from the parsed query results
/// (pure): identity/bus/removable from the descriptor, rotational from
/// the seek penalty, capacity from the length chain, class via the
/// shared [`class_of`] derivation. Partitions stay empty — the GPT/MBR
/// layout lane is admin-only per DE1 §3 (deferred, never guessed).
pub(super) fn disk_from_fields(
    number: u32,
    descriptor: &DescriptorFields,
    rotational: Option<bool>,
    size_bytes: u64,
) -> PhysicalDisk {
    let bus = bus_of_type(descriptor.bus_type);
    PhysicalDisk {
        name: drive_name(number),
        vendor: descriptor.vendor.clone(),
        model: descriptor.model.clone(),
        serial: descriptor.serial.clone(),
        bus,
        disk_class: class_of(bus, rotational),
        size_bytes,
        rotational,
        removable: descriptor.removable,
        partitions: Vec::new(),
    }
}

// --- Windows-only: the live query-only IOCTL path -------------------------

#[cfg(target_os = "windows")]
use std::ffi::c_void;

#[cfg(target_os = "windows")]
use super::DiskInventoryProvider;

#[cfg(target_os = "windows")]
type Handle = *mut c_void;

/// Probe budget for `PhysicalDrive<N>` — numbering can leave gaps
/// after removals, so every slot is probed and failures skip
/// individually (the `disk_io/win32.rs` budget).
#[cfg(target_os = "windows")]
const MAX_DRIVE_PROBES: u32 = 32;

/// Descriptor output buffer — `RawPropertiesLength` + the ID strings
/// fit comfortably; a larger out buffer is always tolerated by the
/// buffered dispatch (drivers never write past `Size`).
#[cfg(target_os = "windows")]
const DESCRIPTOR_BUF_LEN: usize = 4096;
/// Seek-penalty output buffer (the driver writes 12; headroom only).
#[cfg(target_os = "windows")]
const SEEK_PENALTY_BUF_LEN: usize = 16;
/// `GET_LENGTH_INFORMATION` output buffer (8 B + headroom).
#[cfg(target_os = "windows")]
const LENGTH_BUF_LEN: usize = 16;
/// `DISK_GEOMETRY_EX` output buffer (40 B + headroom).
#[cfg(target_os = "windows")]
const GEOMETRY_BUF_LEN: usize = 40;

#[cfg(target_os = "windows")]
const OPEN_EXISTING: u32 = 3;
#[cfg(target_os = "windows")]
const FILE_SHARE_READ: u32 = 1;
#[cfg(target_os = "windows")]
const FILE_SHARE_WRITE: u32 = 2;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    /// Query-only open (`dwDesiredAccess = 0`); NULL/`-1` on failure
    /// (the elevation-denied case skips the drive).
    fn CreateFileW(
        name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *mut c_void,
        creation_disposition: u32,
        flags_and_attributes: u32,
        template_file: Handle,
    ) -> Handle;
    fn DeviceIoControl(
        handle: Handle,
        io_control_code: u32,
        in_buffer: *mut c_void,
        in_buffer_size: u32,
        out_buffer: *mut c_void,
        out_buffer_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

/// `CreateFileW`'s failure sentinel: NULL or `(HANDLE)-1` — checked as
/// a function (an int-to-pointer cast is not a valid const expression).
#[cfg(target_os = "windows")]
fn is_invalid_handle(handle: Handle) -> bool {
    handle.is_null() || handle as usize == usize::MAX
}

/// `STORAGE_PROPERTY_QUERY` input block (ntddstor.h): PropertyId@0,
/// QueryType@4, `AdditionalParameters[1]`@8 — the standard query
/// carries no parameters, so the tail stays zero.
#[cfg(target_os = "windows")]
#[repr(C)]
struct PropertyQuery {
    property_id: u32,
    query_type: u32,
    additional_parameters: [u8; 1],
}

/// Issue one `IOCTL_STORAGE_QUERY_PROPERTY` standard query on an open
/// drive handle into `out`.
#[cfg(target_os = "windows")]
unsafe fn query_property(handle: Handle, property_id: u32, out: *mut u8, out_len: u32) -> bool {
    let mut query = PropertyQuery {
        property_id,
        query_type: QUERY_STANDARD,
        additional_parameters: [0],
    };
    let mut returned: u32 = 0;
    DeviceIoControl(
        handle,
        IOCTL_STORAGE_QUERY_PROPERTY,
        std::ptr::addr_of_mut!(query).cast::<c_void>(),
        std::mem::size_of::<PropertyQuery>() as u32,
        out.cast::<c_void>(),
        out_len,
        &mut returned,
        std::ptr::null_mut(),
    ) != 0
}

/// `DeviceIoControl` with no input block (the disk IOCTLs take none).
#[cfg(target_os = "windows")]
unsafe fn ioctl_no_input(handle: Handle, code: u32, out: *mut u8, out_len: u32) -> bool {
    let mut returned: u32 = 0;
    DeviceIoControl(
        handle,
        code,
        std::ptr::null_mut(),
        0,
        out.cast::<c_void>(),
        out_len,
        &mut returned,
        std::ptr::null_mut(),
    ) != 0
}

/// Capacity chain: `IOCTL_DISK_GET_LENGTH_INFO` first, then
/// `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX.DiskSize`; a zero read is garbage,
/// not capacity, so it falls through — neither answering yields 0.
#[cfg(target_os = "windows")]
unsafe fn capacity_of(handle: Handle) -> u64 {
    let mut buf = [0u8; LENGTH_BUF_LEN];
    if ioctl_no_input(
        handle,
        IOCTL_DISK_GET_LENGTH_INFO,
        buf.as_mut_ptr(),
        buf.len() as u32,
    ) {
        if let Some(bytes) = length_from_info(&buf).filter(|bytes| *bytes > 0) {
            return bytes;
        }
    }
    let mut geometry = [0u8; GEOMETRY_BUF_LEN];
    if ioctl_no_input(
        handle,
        IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
        geometry.as_mut_ptr(),
        geometry.len() as u32,
    ) {
        if let Some(bytes) = disk_size_from_geometry_ex(&geometry).filter(|bytes| *bytes > 0) {
            return bytes;
        }
    }
    0
}

/// The three unprivileged queries over one open handle: the device
/// descriptor (identity + bus; a failed query degrades to the
/// all-`None` row shape, never per-view), the seek penalty
/// (rotational) and the capacity chain. Always yields a row — the
/// handle opened, so a disk exists here whatever the queries answer.
#[cfg(target_os = "windows")]
unsafe fn probe_drive_handle(number: u32, handle: Handle) -> PhysicalDisk {
    let mut descriptor_buf = [0u8; DESCRIPTOR_BUF_LEN];
    let queried = query_property(
        handle,
        PROPERTY_DEVICE,
        descriptor_buf.as_mut_ptr(),
        DESCRIPTOR_BUF_LEN as u32,
    );
    let descriptor = queried
        .then(|| descriptor_fields(&descriptor_buf))
        .flatten()
        .unwrap_or_default();
    let mut penalty_buf = [0u8; SEEK_PENALTY_BUF_LEN];
    let queried = query_property(
        handle,
        PROPERTY_SEEK_PENALTY,
        penalty_buf.as_mut_ptr(),
        SEEK_PENALTY_BUF_LEN as u32,
    );
    let rotational = queried
        .then(|| rotational_from_seek_penalty(&penalty_buf))
        .flatten();
    disk_from_fields(number, &descriptor, rotational, capacity_of(handle))
}

/// One drive's inventory row, or `None` when the query-only open
/// fails (missing slot, or the elevation-denied case — skipped, never
/// guessed; DE1 §0: access-mask-0 opens survive without admin).
#[cfg(target_os = "windows")]
fn probe_drive(number: u32) -> Option<PhysicalDisk> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = std::ffi::OsStr::new(&format!(r"\\.\{}", drive_name(number)))
        .encode_wide()
        .chain([0])
        .collect();
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            0, // query-only: zero UAC (DE1 §0 — the smartmontools fallback)
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if is_invalid_handle(handle) {
            return None;
        }
        let disk = probe_drive_handle(number, handle);
        CloseHandle(handle);
        Some(disk)
    }
}

/// Probe every `PhysicalDrive<N>` slot; open/IOCTL failures skip that
/// drive individually (the graceful-degradation contract above).
#[cfg(target_os = "windows")]
fn scan_physical_drives() -> Vec<PhysicalDisk> {
    let mut disks: Vec<PhysicalDisk> = Vec::new();
    for number in 0..MAX_DRIVE_PROBES {
        if let Some(disk) = probe_drive(number) {
            disks.push(disk);
        }
    }
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    disks
}

/// Physical-disk inventory backed by the unprivileged storage-query
/// lane (T7a/DE1): query-only opens + `IOCTL_STORAGE_QUERY_PROPERTY` —
/// zero UAC, per-field honest degrades, partitions deferred (the
/// GPT/MBR layout lane is admin-only per DE1 §3).
pub struct Win32DiskInventory;

#[cfg(target_os = "windows")]
impl DiskInventoryProvider for Win32DiskInventory {
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        scan_physical_drives()
    }
}
