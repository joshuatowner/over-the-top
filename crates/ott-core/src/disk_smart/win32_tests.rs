//! T7b Windows SMART contract tests: the pure byte-buffer parsers
//! (512-byte NVMe SMART/Health log page, `STORAGE_PREDICT_FAILURE`
//! flag, descriptor bus type) and the snapshot assembly — fixture
//! tested on every OS, the `disk_deep/win32_tests.rs` posture. The
//! live IOCTL path only runs on Windows.

use super::win32::{
    descriptor_bus_type, drive_number, kelvin_to_celsius, nvme_health, predict_failure_flag,
    snapshot_from_log, snapshot_from_predict, IOCTL_STORAGE_PREDICT_FAILURE,
    IOCTL_STORAGE_QUERY_PROPERTY, NVME_DATA_TYPE_LOG_PAGE, PROPERTY_ADAPTER_PROTOCOL,
    PROPERTY_DEVICE_PROTOCOL, PROTOCOL_NVME, SMART_LOG_PAGE_ID,
};
use super::{HealthSource, SmartHealth, SmartSnapshot};

/// `CTL_CODE` (winioctl.h): `(device << 16) | (access << 14) |
/// (function << 2) | method` — recomputed here so a typo in either
/// module constant cannot pass unnoticed.
const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

/// Both IOCTL codes match the SDK's `CTL_CODE` encoding:
/// `FILE_DEVICE_MASS_STORAGE = 0x2D`, `METHOD_BUFFERED = 0`,
/// `FILE_ANY_ACCESS = 0` (ntddstor.h — the predict-failure lane is
/// explicitly admin-free per smartmontools `os_win32.cpp:1112`).
#[test]
fn ioctl_codes_match_the_sdk_ctl_code_encoding() {
    assert_eq!(
        IOCTL_STORAGE_QUERY_PROPERTY,
        ctl_code(0x2D, 0x0500, 0, 0),
        "IOCTL_STORAGE_QUERY_PROPERTY"
    );
    assert_eq!(
        IOCTL_STORAGE_PREDICT_FAILURE,
        ctl_code(0x2D, 0x0440, 0, 0),
        "IOCTL_STORAGE_PREDICT_FAILURE"
    );
    assert_eq!(IOCTL_STORAGE_PREDICT_FAILURE, 0x002D_1100);
}

/// The protocol constants pin the SDK enum orders (ntddstor.h):
/// `StorageDeviceIoCapabilityProperty = 48` ⇒ adapter 49 / device 50;
/// `ProtocolType` Unknown/Scsi/Ata/Nvme ⇒ NVMe = 3; `NVMeDataType`
/// Unknown/Identify/LogPage/Feature ⇒ LogPage = 2; the SMART/Health
/// log page id is LID `02h` (NVMe spec).
#[test]
fn protocol_constants_match_the_sdk_enums() {
    assert_eq!(PROPERTY_ADAPTER_PROTOCOL, 49);
    assert_eq!(PROPERTY_DEVICE_PROTOCOL, 50);
    assert_eq!(PROTOCOL_NVME, 3);
    assert_eq!(NVME_DATA_TYPE_LOG_PAGE, 2);
    assert_eq!(SMART_LOG_PAGE_ID, 2);
}

/// The join vocabulary: T7a's `PhysicalDrive<N>` names parse; anything
/// else (empty tail, non-digits, signs, spaces, u32 overflow, the
/// Linux-style kernel names) is unknown to the backend.
#[test]
fn drive_number_parses_the_physical_drive_vocabulary() {
    assert_eq!(drive_number("PhysicalDrive0"), Some(0));
    assert_eq!(drive_number("PhysicalDrive31"), Some(31));
    assert_eq!(drive_number("PhysicalDrive007"), Some(7));
    for unknown in [
        "PhysicalDrive",
        "physicaldrive1",
        "PhysicalDrive-1",
        "PhysicalDrive 1",
        "PhysicalDrive1x",
        "PhysicalDrive99999999999999999999",
        "sda",
        "nvme0n1",
        "",
    ] {
        assert_eq!(drive_number(unknown), None, "{unknown}");
    }
}

/// Descriptor bus parse: `BusType` @28 as an i32 enum value; a buffer
/// shorter than the 36-byte fixed header never parses (malformed →
/// `None`, never a guess), and a bare header reads bus 0.
#[test]
fn descriptor_bus_type_reads_the_bus_at_28() {
    let mut nvme = vec![0_u8; 36];
    nvme[28..32].copy_from_slice(&17_i32.to_le_bytes());
    assert_eq!(descriptor_bus_type(&nvme), Some(17));
    let mut sata = vec![0_u8; 36];
    sata[28..32].copy_from_slice(&11_i32.to_le_bytes());
    assert_eq!(descriptor_bus_type(&sata), Some(11));
    assert_eq!(descriptor_bus_type(&[0_u8; 36]), Some(0), "bare header");
    for len in 0..36 {
        assert!(descriptor_bus_type(&vec![0_u8; len]).is_none(), "len {len}");
    }
}

/// A realistic healthy NVMe page (the mock's story: critical warning
/// 0, 318 K composite, spare 100 / threshold 10, 3 % used, 41 233 344
/// data units written, 612 power cycles, 14 203 power-on hours, zero
/// media errors) — the fixture every decode test builds on.
fn realistic_log() -> Vec<u8> {
    let mut buf = vec![0_u8; 512];
    buf[0] = 0; // critical warning
    buf[1..3].copy_from_slice(&318_u16.to_le_bytes()); // composite temp, Kelvin
    buf[3] = 100; // available spare
    buf[4] = 10; // spare threshold
    buf[5] = 3; // percentage used
    buf[48..64].copy_from_slice(&41_233_344_u128.to_le_bytes()); // data units written
    buf[112..128].copy_from_slice(&612_u128.to_le_bytes()); // power cycles
    buf[128..144].copy_from_slice(&14_203_u128.to_le_bytes()); // power-on hours
    buf[160..176].copy_from_slice(&0_u128.to_le_bytes()); // media errors
    buf
}

/// Every pinned offset decodes through the snapshot: `%used` → health,
/// the LE16 Kelvin temperature → °C, the 128-bit counters → their
/// fields (offsets @0/1/3/4/5/48/112/128/160 — kernel UAPI
/// `nvme_smart_log`).
#[test]
fn nvme_log_page_decodes_at_the_pinned_offsets() {
    let snapshot =
        snapshot_from_log("PhysicalDrive1", &realistic_log(), 0).expect("512-byte page decodes");
    assert_eq!(snapshot.health_pct, Some(97), "100 − 3 % used");
    assert_eq!(snapshot.temp_c, Some(45), "318 K − 273");
    assert_eq!(snapshot.power_on_hours, Some(14_203));
    assert_eq!(snapshot.power_cycle_count, Some(612));
    assert_eq!(snapshot.data_units_written, Some(41_233_344));
    assert_eq!(snapshot.available_spare, Some(100));
    assert_eq!(snapshot.critical_warning, Some(0));
    assert_eq!(snapshot.media_errors, Some(0));
    assert_eq!(snapshot.percentage_used, Some(3));
}

/// The page is all-or-nothing: anything shorter than 512 bytes is
/// malformed (a truncated log never yields a partial story), exactly
/// 512 decodes.
#[test]
fn nvme_log_rejects_short_pages() {
    for len in 0..512 {
        assert!(
            snapshot_from_log("PhysicalDrive0", &vec![0_u8; len], 0).is_none(),
            "len {len} must not parse"
        );
    }
    assert!(snapshot_from_log("PhysicalDrive0", &realistic_log(), 0).is_some());
}

/// The 128-bit counters never wrap into the snapshot's narrower fields:
/// the exact boundary decodes exactly, anything beyond saturates to the
/// target type's max ("at least the max", never a wrapped small value).
#[test]
fn nvme_counters_saturate_at_field_widths_not_wrap() {
    let mut buf = realistic_log();
    let max_u32 = u128::from(u32::MAX);
    let max_u64 = u128::from(u64::MAX);
    buf[128..144].copy_from_slice(&max_u32.to_le_bytes());
    let snapshot = snapshot_from_log("PhysicalDrive0", &buf, 0).expect("page decodes");
    assert_eq!(
        snapshot.power_on_hours,
        Some(u32::MAX),
        "boundary decodes exactly"
    );
    buf[128..144].copy_from_slice(&(max_u32 + 1).to_le_bytes());
    let snapshot = snapshot_from_log("PhysicalDrive0", &buf, 0).expect("page decodes");
    assert_eq!(snapshot.power_on_hours, Some(u32::MAX), "beyond saturates");
    buf[48..64].copy_from_slice(&max_u64.to_le_bytes());
    let snapshot = snapshot_from_log("PhysicalDrive0", &buf, 0).expect("page decodes");
    assert_eq!(snapshot.data_units_written, Some(u64::MAX), "u64 boundary");
}

/// Kelvin → °C inside the UDisks backend's 0–200 °C sanity band;
/// outside it (zero Kelvin, sub-freezing, overheating firmware
/// garbage) the temperature stays `None` — never a fake reading.
#[test]
fn kelvin_to_celsius_honors_the_sanity_band() {
    assert_eq!(kelvin_to_celsius(318), Some(45));
    assert_eq!(kelvin_to_celsius(273), Some(0));
    assert_eq!(kelvin_to_celsius(473), Some(200));
    assert_eq!(kelvin_to_celsius(474), None, "201 °C is out of band");
    assert_eq!(kelvin_to_celsius(272), None, "-1 °C is out of band");
    assert_eq!(kelvin_to_celsius(0), None, "zero Kelvin = not reported");
    assert_eq!(kelvin_to_celsius(1000), None, "727 °C is garbage");
}

/// The health ladder mirrors `udisks::nvme_health` (E10 §2): any
/// critical-warning bit → `Failing`; spare below the device's own
/// threshold → `Caution`; `spare == threshold` is still `Good`; else
/// `Good`.
#[test]
fn nvme_health_ladder_mirrors_the_udisks_derivation() {
    assert_eq!(nvme_health(1, 100, 10), SmartHealth::Failing);
    assert_eq!(nvme_health(0xFF, 100, 10), SmartHealth::Failing);
    assert_eq!(nvme_health(0, 5, 10), SmartHealth::Caution);
    assert_eq!(nvme_health(0, 0, 0), SmartHealth::Good, "0 < 0 is false");
    assert_eq!(nvme_health(0, 10, 10), SmartHealth::Good, "boundary");
    assert_eq!(nvme_health(0, 100, 10), SmartHealth::Good);
}

/// Whole-snapshot pin (the tests.rs discipline): the realistic page
/// assembles the status-first NVMe contract — Good / 97 %
/// (`NvmePctUsed`), 45 °C, 14 203 h, 612 cycles, 41 233 344 written
/// units, spare 100, critical warning 0, media errors 0, no ATA ledger,
/// the caller's epoch stamp; the ATA-only fields stay `None`.
#[test]
fn snapshot_from_log_assembles_the_status_first_contract() {
    let snapshot =
        snapshot_from_log("PhysicalDrive1", &realistic_log(), 1_735_689_600).expect("page decodes");
    assert_eq!(
        snapshot,
        SmartSnapshot {
            disk: "PhysicalDrive1".to_owned(),
            status: SmartHealth::Good,
            health_pct: Some(97),
            health_source: HealthSource::NvmePctUsed,
            temp_c: Some(45),
            power_on_hours: Some(14_203),
            power_cycle_count: Some(612),
            data_units_written: Some(41_233_344),
            percentage_used: Some(3),
            available_spare: Some(100),
            critical_warning: Some(0),
            media_errors: Some(0),
            reallocated_sectors: None,
            pending_sectors: None,
            attributes: Vec::new(),
            updated_epoch_s: 1_735_689_600,
        }
    );
}

/// Endurance-exhausted and warning pages decode through the same
/// contract: `%used` ≥ 100 saturates health to 0 %, a critical warning
/// bit forces `Failing`, and the out-of-range counters saturate into
/// the snapshot's fields (never wrap).
#[test]
fn snapshot_from_log_saturates_and_fails_honestly() {
    let mut buf = realistic_log();
    buf[0] = 0x01; // critical warning: spare area below threshold
    buf[5] = 255; // percentage used exhausted
    buf[128..144].copy_from_slice(&(u128::from(u32::MAX) + 1).to_le_bytes());
    buf[48..64].copy_from_slice(&(u128::from(u64::MAX) + 1).to_le_bytes());
    let snapshot = snapshot_from_log("PhysicalDrive0", &buf, 7).expect("page decodes");
    assert_eq!(snapshot.status, SmartHealth::Failing);
    assert_eq!(snapshot.health_pct, Some(0));
    assert_eq!(snapshot.critical_warning, Some(1));
    assert_eq!(snapshot.power_on_hours, Some(u32::MAX));
    assert_eq!(snapshot.data_units_written, Some(u64::MAX));
}

/// `STORAGE_PREDICT_FAILURE` decode: the `ULONG` flag @0 (non-zero =
/// failure predicted, ntddstor.h); a buffer too short for the flag
/// never parses; the 512-byte vendor tail is irrelevant to the flag.
#[test]
fn predict_failure_flag_decodes_the_sdk_struct() {
    let mut healthy = vec![0_u8; 516];
    healthy[0..4].copy_from_slice(&0_u32.to_le_bytes());
    assert_eq!(predict_failure_flag(&healthy), Some(false));
    let mut failing = vec![0_u8; 516];
    failing[0..4].copy_from_slice(&1_u32.to_le_bytes());
    failing[4..].fill(0xAB); // vendor tail, undecoded
    assert_eq!(predict_failure_flag(&failing), Some(true));
    let mut any_nonzero = vec![0_u8; 4];
    any_nonzero[3] = 0x80;
    assert_eq!(predict_failure_flag(&any_nonzero), Some(true));
    for len in 0..4 {
        assert!(
            predict_failure_flag(&vec![0_u8; len]).is_none(),
            "len {len}"
        );
    }
}

/// The predict lane is status-only honesty: `Good` (Healthy) /
/// `Failing` (PredictFailure) with every ATA detail field `None` —
/// the admin-only attribute table is deferred per DE1 §0, and the view
/// degrades per-field, never per-view.
#[test]
fn snapshot_from_predict_is_status_only_honest_degrade() {
    assert_eq!(
        snapshot_from_predict("PhysicalDrive2", false, 42),
        SmartSnapshot {
            disk: "PhysicalDrive2".to_owned(),
            status: SmartHealth::Good,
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
            updated_epoch_s: 42,
        }
    );
    let failing = snapshot_from_predict("PhysicalDrive2", true, 42);
    assert_eq!(failing.status, SmartHealth::Failing);
    assert!(failing.attributes.is_empty());
    assert_eq!(failing.health_pct, None);
}
