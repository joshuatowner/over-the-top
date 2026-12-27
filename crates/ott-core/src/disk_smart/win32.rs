//! T7b: Windows unprivileged SMART — the NVMe SMART/Health log page and
//! `IOCTL_STORAGE_PREDICT_FAILURE` (DE1 `DISK_PRIORS_TECH.md` §0/§3).
//!
//! Both lanes are query-only and admin-free on Win10+:
//! `\\.\PhysicalDrive<N>` opens with `CreateFileW(..., access 0, ...)`
//! (zero UAC — the smartmontools `m_admin` fallback T7a proves), then
//!
//! - **NVMe** (`BusTypeNvme` = 17 from the same `StorageDeviceProperty`
//!   descriptor T7a reads): `IOCTL_STORAGE_QUERY_PROPERTY` with
//!   `StorageAdapterProtocolSpecificProperty`(49) or
//!   `StorageDeviceProtocolSpecificProperty`(50), `ProtocolTypeNvme`(3),
//!   `NVMeDataTypeLogPage`(2), request value = log page `0x02`. The
//!   query shape is pinned by smartmontools (`os_win32.cpp`:
//!   `ProtocolDataOffset = sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA)`, the
//!   page follows the 40-byte block) and CrystalDiskInfo
//!   (`AtaSmart.cpp:9010`); a `SubValue = 0xFFFFFFFF` retry round
//!   covers the controller quirk CDI works around.
//! - **Everything else** (SATA/SAS/…): `IOCTL_STORAGE_PREDICT_FAILURE`
//!   (`0x002D_1100`) — smartmontools `os_win32.cpp:1112` verbatim:
//!   *"(This works without admin rights)"*; no input, 516-byte output
//!   (`ULONG PredictFailure` + 512 B vendor-specific, SDK 10.0.18362.0).
//!
//! **Log-page layout** pinned against the kernel UAPI (`nvme/types.h`
//! `struct nvme_smart_log`, exactly 512 B), agreeing field-for-field
//! with smartmontools and CDI's parse: critical warning @0, composite
//! temperature **`u8[2]` LE16 Kelvin @1**, available spare @3, spare
//! threshold @4, percentage used @5; 128-bit LE counters (data units
//! written @48, power cycles @112, power-on hours @128, media errors
//! @160).
//!
//! **Honest degrade** (E10 §5 rule 1): a lane that cannot be queried
//! answers `Unavailable(BusUnsupported)` — the vendor-RAID/USB-bridge
//! posture DE1 §2 demands. The predict lane carries **no** ATA detail
//! (the attribute table is admin-only per DE1 §0 — deferred, exactly
//! what an escalation would unlock). Health ladders mirror the UDisks
//! backend; temperature keeps its 0–200 °C band. Parsers are pure
//! byte-buffer functions, fixture-tested on every OS in
//! `win32_tests.rs`; the provider seam is wired (T7c).

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use super::{HealthSource, SmartHealth, SmartSnapshot};

#[cfg(target_os = "windows")]
use super::{SmartBackend, SmartUnavailableReason};

/// `IOCTL_STORAGE_QUERY_PROPERTY` = `CTL_CODE(FILE_DEVICE_MASS_STORAGE
/// = 0x2D, 0x0500, METHOD_BUFFERED, FILE_ANY_ACCESS)` (ntddstor.h).
pub(super) const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
/// `IOCTL_STORAGE_PREDICT_FAILURE` = `CTL_CODE(0x2D, 0x0440,
/// METHOD_BUFFERED, FILE_ANY_ACCESS)` (ntddstor.h).
pub(super) const IOCTL_STORAGE_PREDICT_FAILURE: u32 = 0x002D_1100;

/// `STORAGE_PROPERTY_ID` (ntddstor.h): `StorageDeviceIoCapabilityProperty
/// = 48` pins the protocol-specific pair at adapter = 49 / device = 50.
const PROPERTY_DEVICE: u32 = 0;
pub(super) const PROPERTY_ADAPTER_PROTOCOL: u32 = 49;
pub(super) const PROPERTY_DEVICE_PROTOCOL: u32 = 50;
/// `STORAGE_QUERY_TYPE::PropertyStandardQuery`.
const QUERY_STANDARD: u32 = 0;
/// `STORAGE_PROTOCOL_TYPE::ProtocolTypeNvme` (enum order: Unknown 0,
/// Scsi 1, Ata 2, Nvme 3) and `STORAGE_PROTOCOL_NVME_DATA_TYPE::
/// NVMeDataTypeLogPage` (Unknown 0, Identify 1, LogPage 2).
pub(super) const PROTOCOL_NVME: u32 = 3;
pub(super) const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;
/// The SMART/Health Information log page id (NVMe spec LID `02h`).
pub(super) const SMART_LOG_PAGE_ID: u32 = 2;
/// `STORAGE_BUS_TYPE::BusTypeNvme` — the descriptor bus value that
/// selects the NVMe lane (T7a maps the same value).
const BUS_NVME: i32 = 17;

/// `STORAGE_DEVICE_DESCRIPTOR` fixed-header length (T7a's pin); bus @28.
const DESCRIPTOR_FIXED_LEN: usize = 36;
const OFF_BUS_TYPE: usize = 28;

/// The SMART/Health log page is 512 bytes (kernel UAPI `nvme_smart_log`
/// asserts exactly 512 B). Field offsets (same UAPI struct): critical
/// warning @0 (u8), composite temperature @1 (**u8[2]**, LE16 Kelvin),
/// available spare @3, spare threshold @4, percentage used @5; the
/// 128-bit LE counters follow at @48/112/128/160.
const SMART_LOG_LEN: usize = 512;
const OFF_CRITICAL_WARNING: usize = 0;
const OFF_TEMPERATURE: usize = 1;
const OFF_AVAIL_SPARE: usize = 3;
const OFF_SPARE_THRESH: usize = 4;
const OFF_PERCENT_USED: usize = 5;
const OFF_DATA_UNITS_WRITTEN: usize = 48; // 0x30
const OFF_POWER_CYCLES: usize = 112; // 0x70
const OFF_POWER_ON_HOURS: usize = 128; // 0x80
const OFF_MEDIA_ERRORS: usize = 160; // 0xA0

/// Query-buffer geometry: `STORAGE_PROPERTY_QUERY` head (PropertyId@0 +
/// QueryType@4), then `STORAGE_PROTOCOL_SPECIFIC_DATA` (40 B — 10 ×
/// ULONG, SDK 10.0.18362.0), then the log page (the requested
/// `ProtocolDataOffset` = the block size, smartmontools/CDI geometry).
const PROTO_SPECIFIC_OFF: usize = 8;
const PROTO_DATA_RELATIVE_OFF: u32 = 40;
const PROTO_DATA_OFF: usize = PROTO_SPECIFIC_OFF + PROTO_DATA_RELATIVE_OFF as usize;
/// `STORAGE_PREDICT_FAILURE`: `ULONG PredictFailure` @0 (+ 512 B
/// vendor tail, undecoded — no cross-vendor contract).
const PREDICT_FLAG_LEN: usize = 4;

/// `PhysicalDrive<N>` → N (the DD1/DD2 join vocabulary T7a names
/// Windows disks with); anything else is unknown to this backend.
pub(super) fn drive_number(disk: &str) -> Option<u32> {
    let rest = disk.strip_prefix("PhysicalDrive")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

/// `STORAGE_DEVICE_DESCRIPTOR` bus type (@28, i32 enum); `None` when
/// the buffer is too short for the fixed header (never a guess).
pub(super) fn descriptor_bus_type(buf: &[u8]) -> Option<i32> {
    if buf.len() < DESCRIPTOR_FIXED_LEN {
        return None;
    }
    Some(u32_at(buf, OFF_BUS_TYPE) as i32)
}

/// Decode a raw 512-byte SMART/Health log page and assemble the NVMe
/// snapshot (status-first, E10 §2). `None` only for a short/malformed
/// page (a truncated log never yields a partial story). The log always
/// carries percentage used → `health = 100 − %used` (`NvmePctUsed`);
/// the 128-bit counters saturate into the snapshot's `u32`/`u64` fields
/// (beyond the target type = "at least the max", never wrapped).
/// `now_s` stamps the fetch (no drive-reported `SmartUpdated` analogue).
pub(super) fn snapshot_from_log(disk: &str, page: &[u8], now_s: u64) -> Option<SmartSnapshot> {
    if page.len() < SMART_LOG_LEN {
        return None;
    }
    let critical_warning = page[OFF_CRITICAL_WARNING];
    // Length-checked above; the temperature is the UAPI's `u8[2]`.
    let temperature_k = u16::from_le_bytes([page[OFF_TEMPERATURE], page[OFF_TEMPERATURE + 1]]);
    let available_spare = page[OFF_AVAIL_SPARE];
    let spare_threshold = page[OFF_SPARE_THRESH];
    let percentage_used = page[OFF_PERCENT_USED];
    let data_units_written = u128_at(page, OFF_DATA_UNITS_WRITTEN);
    let power_cycles = u128_at(page, OFF_POWER_CYCLES);
    let power_on_hours = u128_at(page, OFF_POWER_ON_HOURS);
    let media_errors = u128_at(page, OFF_MEDIA_ERRORS);
    Some(SmartSnapshot {
        disk: disk.to_owned(),
        status: nvme_health(critical_warning, available_spare, spare_threshold),
        health_pct: Some(100_u8.saturating_sub(percentage_used)),
        health_source: HealthSource::NvmePctUsed,
        temp_c: kelvin_to_celsius(temperature_k),
        power_on_hours: u32::try_from(power_on_hours).ok().or(Some(u32::MAX)),
        power_cycle_count: u32::try_from(power_cycles).ok().or(Some(u32::MAX)),
        data_units_written: u64::try_from(data_units_written).ok().or(Some(u64::MAX)),
        percentage_used: Some(percentage_used),
        available_spare: Some(available_spare),
        critical_warning: Some(critical_warning),
        media_errors: u64::try_from(media_errors).ok().or(Some(u64::MAX)),
        reallocated_sectors: None,
        pending_sectors: None,
        attributes: Vec::new(),
        updated_epoch_s: now_s,
    })
}

/// Little-endian u32 at `off`; zero when out of bounds (defensive).
fn u32_at(buf: &[u8], off: usize) -> u32 {
    if off + 4 > buf.len() {
        return 0;
    }
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Little-endian u128 at `off` (the log's counters are 128-bit per the
/// NVMe spec); zero when out of bounds.
fn u128_at(buf: &[u8], off: usize) -> u128 {
    if off + 16 > buf.len() {
        return 0;
    }
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&buf[off..off + 16]);
    u128::from_le_bytes(bytes)
}

/// Kelvin → whole °C inside the 0–200 °C sanity band (the UDisks
/// backend's band; integer truncation of `K − 273`). Outside it — zero
/// Kelvin or firmware garbage — `None`: never a fake reading.
pub(super) fn kelvin_to_celsius(kelvin: u16) -> Option<u16> {
    let celsius = i32::from(kelvin) - 273;
    (0..=200).contains(&celsius).then_some(celsius as u16)
}

/// NVMe health ladder (E10 §2, mirroring `udisks::nvme_health`): any
/// critical-warning bit → `Failing`; spare below the device's own
/// threshold → `Caution`; else `Good`.
pub(super) fn nvme_health(
    critical_warning: u8,
    available_spare: u8,
    spare_threshold: u8,
) -> SmartHealth {
    if critical_warning != 0 {
        return SmartHealth::Failing;
    }
    if available_spare < spare_threshold {
        return SmartHealth::Caution;
    }
    SmartHealth::Good
}

/// Decode a raw `IOCTL_STORAGE_PREDICT_FAILURE` output: the `ULONG`
/// flag @0 (non-zero = failure predicted, ntddstor.h); `None` for a
/// buffer too short for the flag. The vendor tail stays undecoded (no
/// cross-vendor contract).
pub(super) fn predict_failure_flag(buf: &[u8]) -> Option<bool> {
    if buf.len() < PREDICT_FLAG_LEN {
        return None;
    }
    Some(u32_at(buf, 0) != 0)
}

/// Assemble the predict-failure snapshot: status-only honesty
/// (`Good` = Healthy, `Failing` = PredictFailure), every ATA detail
/// field `None` — the admin-only attribute table is deferred per DE1
/// §0 (per-field, never per-view).
pub(super) fn snapshot_from_predict(disk: &str, predicted: bool, now_s: u64) -> SmartSnapshot {
    SmartSnapshot {
        disk: disk.to_owned(),
        status: if predicted {
            SmartHealth::Failing
        } else {
            SmartHealth::Good
        },
        health_pct: None,
        health_source: HealthSource::NoneOnHdd,
        temp_c: None,
        power_on_hours: None,
        power_cycle_count: None,
        data_units_written: None,
        percentage_used: None,
        available_spare: None,
        critical_warning: None,
        media_errors: None,
        reallocated_sectors: None,
        pending_sectors: None,
        attributes: Vec::new(),
        updated_epoch_s: now_s,
    }
}

#[cfg(target_os = "windows")]
use std::ffi::c_void;

#[cfg(target_os = "windows")]
type Handle = *mut c_void;

/// Descriptor output buffer (T7a's size — the buffered dispatch always
/// tolerates a larger out buffer).
#[cfg(target_os = "windows")]
const DESCRIPTOR_BUF_LEN: usize = 4096;
/// Protocol-query buffer: head + protocol block + the 512-byte page.
#[cfg(target_os = "windows")]
const PROTO_QUERY_BUF_LEN: usize = PROTO_DATA_OFF + SMART_LOG_LEN;
/// `STORAGE_PREDICT_FAILURE` output (4 + 512, ntddstor.h).
#[cfg(target_os = "windows")]
const PREDICT_BUF_LEN: usize = PREDICT_FLAG_LEN + 512;

#[cfg(target_os = "windows")]
const OPEN_EXISTING: u32 = 3;
#[cfg(target_os = "windows")]
const FILE_SHARE_READ: u32 = 1;
#[cfg(target_os = "windows")]
const FILE_SHARE_WRITE: u32 = 2;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    /// Query-only open (`dwDesiredAccess = 0`); NULL/`-1` on failure.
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

/// `CreateFileW`'s failure sentinel: NULL or `(HANDLE)-1`.
#[cfg(target_os = "windows")]
fn is_invalid_handle(handle: Handle) -> bool {
    handle.is_null() || handle as usize == usize::MAX
}

/// `STORAGE_PROPERTY_QUERY` input block (ntddstor.h), standard query.
#[cfg(target_os = "windows")]
#[repr(C)]
struct PropertyQuery {
    property_id: u32,
    query_type: u32,
    additional_parameters: [u8; 1],
}

/// One `DeviceIoControl`; `Some(bytes_returned)` on success (the out
/// buffer's length is the out-size — five arguments keep the workspace
/// `too_many_arguments` lint).
#[cfg(target_os = "windows")]
unsafe fn device_io_control(
    handle: Handle,
    code: u32,
    in_buf: *mut u8,
    in_len: u32,
    out_buf: &mut [u8],
) -> Option<u32> {
    let mut returned = 0_u32;
    let ok = DeviceIoControl(
        handle,
        code,
        in_buf.cast::<c_void>(),
        in_len,
        out_buf.as_mut_ptr().cast::<c_void>(),
        out_buf.len() as u32,
        &mut returned,
        std::ptr::null_mut(),
    ) != 0;
    ok.then_some(returned)
}

/// The NVMe SMART/Health log page, or `None` when no lane answers.
/// Both protocol property ids are tried (smartmontools uses the device
/// id for log pages, CDI the adapter id), each with `SubValue = 0`
/// first and CDI's `0xFFFFFFFF` broadcast-NSID retry second; the query
/// buffer (head + protocol block + page, one buffer in/out) is only
/// accepted when the driver reported writing it in full — a short write
/// is malformed, never a partial story.
#[cfg(target_os = "windows")]
unsafe fn query_nvme_smart_log(handle: Handle) -> Option<[u8; SMART_LOG_LEN]> {
    for sub_value in [0_u32, 0xFFFF_FFFF] {
        for property_id in [PROPERTY_ADAPTER_PROTOCOL, PROPERTY_DEVICE_PROTOCOL] {
            let mut buf = [0_u8; PROTO_QUERY_BUF_LEN];
            buf[0..4].copy_from_slice(&property_id.to_le_bytes());
            buf[4..8].copy_from_slice(&QUERY_STANDARD.to_le_bytes());
            buf[8..12].copy_from_slice(&PROTOCOL_NVME.to_le_bytes());
            buf[12..16].copy_from_slice(&NVME_DATA_TYPE_LOG_PAGE.to_le_bytes());
            buf[16..20].copy_from_slice(&SMART_LOG_PAGE_ID.to_le_bytes());
            buf[20..24].copy_from_slice(&sub_value.to_le_bytes());
            buf[24..28].copy_from_slice(&PROTO_DATA_RELATIVE_OFF.to_le_bytes());
            buf[28..32].copy_from_slice(&(SMART_LOG_LEN as u32).to_le_bytes());
            let Some(returned) = device_io_control(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut buf,
            ) else {
                continue;
            };
            if (returned as usize) < PROTO_DATA_OFF + SMART_LOG_LEN {
                continue;
            }
            let mut page = [0_u8; SMART_LOG_LEN];
            page.copy_from_slice(&buf[PROTO_DATA_OFF..PROTO_DATA_OFF + SMART_LOG_LEN]);
            return Some(page);
        }
    }
    None
}

/// The descriptor's `BusType` (@28) via the standard device query —
/// the same unprivileged lane T7a's inventory runs.
#[cfg(target_os = "windows")]
unsafe fn bus_type_of(handle: Handle) -> Option<i32> {
    let mut query = PropertyQuery {
        property_id: PROPERTY_DEVICE,
        query_type: QUERY_STANDARD,
        additional_parameters: [0],
    };
    let mut buf = [0_u8; DESCRIPTOR_BUF_LEN];
    let returned = device_io_control(
        handle,
        IOCTL_STORAGE_QUERY_PROPERTY,
        std::ptr::addr_of_mut!(query).cast::<u8>(),
        std::mem::size_of::<PropertyQuery>() as u32,
        &mut buf,
    )?;
    if (returned as usize) < DESCRIPTOR_FIXED_LEN {
        return None;
    }
    descriptor_bus_type(&buf)
}

/// `IOCTL_STORAGE_PREDICT_FAILURE` (no input — ntddstor.h).
#[cfg(target_os = "windows")]
unsafe fn query_predict_failure(handle: Handle) -> Option<bool> {
    let mut buf = [0_u8; PREDICT_BUF_LEN];
    let returned = device_io_control(
        handle,
        IOCTL_STORAGE_PREDICT_FAILURE,
        std::ptr::null_mut(),
        0,
        &mut buf,
    )?;
    if (returned as usize) < PREDICT_FLAG_LEN {
        return None;
    }
    predict_failure_flag(&buf)
}

/// Query-only open of `\\.\PhysicalDrive<N>` (zero UAC — DE1 §0).
#[cfg(target_os = "windows")]
fn probe_drive(number: u32) -> Option<Handle> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = std::ffi::OsStr::new(&format!(r"\\.\PhysicalDrive{number}"))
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
        (!is_invalid_handle(handle)).then_some(handle)
    }
}

/// Lane dispatch over one open handle: the descriptor's bus type picks
/// the lane (NVMe → log page; known non-NVMe → predict failure); an
/// unknown bus tries both. A lane that cannot be queried degrades to
/// `Unavailable(BusUnsupported)` — the vendor-RAID/bridge posture DE1
/// §2 demands, never a fabricated story.
#[cfg(target_os = "windows")]
unsafe fn smart_snapshot_for(handle: Handle, disk: &str, now_s: u64) -> SmartSnapshot {
    let unavailable = || SmartSnapshot::unavailable(disk, SmartUnavailableReason::BusUnsupported);
    let nvme =
        || query_nvme_smart_log(handle).and_then(|page| snapshot_from_log(disk, &page, now_s));
    let predict = || {
        query_predict_failure(handle).map(|predicted| snapshot_from_predict(disk, predicted, now_s))
    };
    match bus_type_of(handle) {
        Some(BUS_NVME) => nvme().unwrap_or_else(unavailable),
        Some(_) => predict().unwrap_or_else(unavailable),
        None => nvme().or_else(predict).unwrap_or_else(unavailable),
    }
}

/// Fetch epoch (s) for the snapshot stamp (the cache wrapper gates
/// freshness itself).
#[cfg(target_os = "windows")]
fn now_epoch_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Unprivileged Windows SMART backend (T7b): query-only physical-drive
/// opens + the NVMe SMART/Health log page /
/// `IOCTL_STORAGE_PREDICT_FAILURE` lanes — zero UAC, per-field honest
/// degrades, the ATA attribute table deferred to the admin-only lane
/// (DE1 §0/§3). Wrap in
/// [`CachedSmartBackend`](super::CachedSmartBackend) for the ≥60 s
/// sleeping-drive guard (the provider seam does exactly that — T7c).
#[derive(Debug, Clone, Copy, Default)]
pub struct Win32SmartBackend;

#[cfg(target_os = "windows")]
impl SmartBackend for Win32SmartBackend {
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        // The DD1 join key: T7a's inventory names Windows disks
        // `PhysicalDrive<N>`; anything else is unknown to this backend.
        let number = drive_number(disk)?;
        let handle = probe_drive(number)?;
        let now_s = now_epoch_s();
        let snapshot = unsafe { smart_snapshot_for(handle, disk, now_s) };
        unsafe {
            CloseHandle(handle);
        }
        Some(snapshot)
    }
}
