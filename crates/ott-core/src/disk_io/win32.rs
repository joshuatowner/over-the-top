//! Windows per-disk I/O counters via `IOCTL_DISK_PERFORMANCE` (CG5,
//! `XPLAT_COLLECTORS.md` §4 path (a) — the recommendation CG3 pre-
//! approved for CG5): probe `\\.\PhysicalDrive<N>` handles and read the
//! driver's cumulative `DISK_PERFORMANCE` block. Zero shell, zero new
//! crates (raw kernel32 FFI), per-drive graceful skip.
//!
//! Facts pinned against `winioctl.h` (wine mirror) + MSDN/WDK:
//!
//! - `IOCTL_DISK_PERFORMANCE` = `CTL_CODE(IOCTL_DISK_BASE=7, 0x0008,
//!   METHOD_BUFFERED, FILE_ANY_ACCESS)` = `0x0007_0020`; the out block
//!   is `DISK_PERFORMANCE` (bytes, 100-ns times, u32 op counts).
//! - Row names are `PhysicalDrive<N>` (the `\\.\` prefix dropped) —
//!   stable probe-index keys. The DD1 Windows inventory is still the
//!   CG4-deferred empty stub, so no deep-dive joins consume these yet;
//!   the names are the future join vocabulary (documented in
//!   `XPLAT_COLLECTORS.md` §10).
//! - **Elevation caveat (CG3 §3/§4):** physical-drive handles are
//!   commonly admin-only; a denied `CreateFileW` skips that drive, so
//!   a non-elevated run can legitimately yield an empty list (honest
//!   degradation — the PDH fallback is the queued plan-b if hardware
//!   testing confirms elevation is required; cross-check `\PhysicalDisk`
//!   in PerfMon, XPLAT §7).
//!
//! Negative counters clamp to zero (the sysfs scanner's garbage
//! posture); u32 op-count wraps contribute a zero delta via the
//! tracker's saturating math, never a wrap.

// Off-Windows the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use super::DiskIoCounters;
#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// `DiskIoCounters` byte counters are 512-B sectors (the DD2 contract);
/// `DISK_PERFORMANCE` reports raw bytes.
const SECTOR_BYTES: u64 = 512;
/// `DISK_PERFORMANCE` times are 100-ns units (WDK); 10 000 per ms.
const HUNDRED_NS_PER_MS: u64 = 10_000;
/// Probe budget for `PhysicalDrive<N>` — numbering can leave gaps after
/// removals, so every slot is probed and failures skip individually.
const MAX_DRIVE_PROBES: u32 = 32;

/// `DISK_PERFORMANCE` (winioctl.h, stable since Win2000) — the
/// `IOCTL_DISK_PERFORMANCE` out block. Declared in full so the
/// `DeviceIoControl` buffer size matches the driver's record exactly;
/// the idle/queue/split/query fields are ABI padding for us (never
/// read) — hence the field-level dead-code allow.
#[allow(dead_code)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct DiskPerformance {
    pub bytes_read: i64,
    pub bytes_written: i64,
    pub read_time: i64,
    pub write_time: i64,
    pub idle_time: i64,
    pub read_count: u32,
    pub write_count: u32,
    pub queue_depth: u32,
    pub split_count: u32,
    pub query_time: i64,
    pub storage_device_number: u32,
    pub storage_manager_name: [u16; 8],
}

/// Map one `DISK_PERFORMANCE` block onto a [`DiskIoCounters`] (pure —
/// fixture tested everywhere). Bytes → 512-B sectors; the busy-time
/// proxy is `ReadTime + WriteTime` (100 ns → ms): cumulative per-
/// request service time, the closest honest analogue of diskstats'
/// `ms_doing_io` (overlapping requests can over-count — `rates()`
/// clamps the busy % to 0–100).
pub(super) fn counters_from_perf(name: String, perf: &DiskPerformance) -> DiskIoCounters {
    DiskIoCounters {
        name,
        reads_completed: u64::from(perf.read_count),
        writes_completed: u64::from(perf.write_count),
        sectors_read: non_negative(perf.bytes_read) / SECTOR_BYTES,
        sectors_written: non_negative(perf.bytes_written) / SECTOR_BYTES,
        ms_doing_io: (non_negative(perf.read_time) + non_negative(perf.write_time))
            / HUNDRED_NS_PER_MS,
    }
}

/// Negative/garbage counters → 0 (defensive; the API never emits them).
fn non_negative(value: i64) -> u64 {
    value.max(0) as u64
}

// --- Windows-only: the live IOCTL path ------------------------------------

#[cfg(target_os = "windows")]
type Handle = *mut c_void;

#[cfg(target_os = "windows")]
const IOCTL_DISK_BASE: u32 = 7;
/// `CTL_CODE(7, 0x0008, METHOD_BUFFERED=0, FILE_ANY_ACCESS=0)`.
#[cfg(target_os = "windows")]
const IOCTL_DISK_PERFORMANCE: u32 = (IOCTL_DISK_BASE << 16) | (0x0008 << 2);
#[cfg(target_os = "windows")]
const OPEN_EXISTING: u32 = 3;
#[cfg(target_os = "windows")]
const FILE_SHARE_READ: u32 = 1;
#[cfg(target_os = "windows")]
const FILE_SHARE_WRITE: u32 = 2;

/// `CreateFileW`'s failure sentinel: NULL or `(HANDLE)-1` — checked as
/// a function (an int-to-pointer cast is not a valid const expression).
#[cfg(target_os = "windows")]
fn is_invalid_handle(handle: Handle) -> bool {
    handle.is_null() || handle as usize == usize::MAX
}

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

/// Probe every `PhysicalDrive<N>` slot; open/IOCTL failures skip that
/// drive individually (the graceful-degradation contract above).
#[cfg(target_os = "windows")]
fn sample_physical_drives() -> Vec<DiskIoCounters> {
    let mut rows: Vec<DiskIoCounters> = Vec::new();
    for number in 0..MAX_DRIVE_PROBES {
        if let Some(counters) = probe_drive(number) {
            rows.push(counters);
        }
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// One drive's counters, or `None` when the handle or the IOCTL fails
/// (missing/elevated-locked drive — skipped, never guessed).
#[cfg(target_os = "windows")]
fn probe_drive(number: u32) -> Option<DiskIoCounters> {
    use std::os::windows::ffi::OsStrExt;
    let name = format!("PhysicalDrive{number}");
    let wide: Vec<u16> = std::ffi::OsStr::new(&format!(r"\\.\{name}"))
        .encode_wide()
        .chain([0])
        .collect();
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if is_invalid_handle(handle) {
            return None;
        }
        let mut perf = DiskPerformance::default();
        let mut returned: u32 = 0;
        let ok = DeviceIoControl(
            handle,
            IOCTL_DISK_PERFORMANCE,
            std::ptr::null_mut(),
            0,
            std::ptr::addr_of_mut!(perf).cast::<c_void>(),
            std::mem::size_of::<DiskPerformance>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        );
        CloseHandle(handle);
        (ok != 0).then(|| counters_from_perf(name, &perf))
    }
}

#[cfg(target_os = "windows")]
impl super::DiskIoProvider for Win32DiskIo {
    fn sample_counters(&mut self) -> Vec<DiskIoCounters> {
        sample_physical_drives()
    }
}

/// Physical-disk I/O counters backed by `IOCTL_DISK_PERFORMANCE` (CG5).
///
/// Zero shell, zero new crates. A machine where no drive handle opens
/// (elevation-gated, per the caveat above) samples an empty counter
/// list cleanly — the DD2 seam renders its `UNAVAILABLE` I/O rows.
pub struct Win32DiskIo;
