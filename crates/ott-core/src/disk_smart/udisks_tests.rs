//! SA1 tests: the pure conversion/parse/derivation helpers (no bus) and
//! a live-host smoke test over the real UDisks2 bus (graceful degrade
//! where `udisksd` is not running). Fixture values are the live-captured
//! shapes from the 2026-12-27 host survey (DF4 §2 + re-verification).

use std::collections::HashMap;

use zbus::zvariant::OwnedValue;

use super::{
    ata_attribute, ata_health, decode_critical_warning, drive_matches_disk, kelvin_to_celsius,
    log_u64, log_u8, nvme_health, preferred_device_basename, valid_device_name, UdisksSmartBackend,
};
use crate::disk_deep::{DiskInventoryProvider, SystemDiskInventory};
use crate::{SmartBackend, SmartHealth, SmartSnapshot, SmartUnavailableReason};

// ---------------------------------------------------------------------------
// Kelvin → °C (DF4 §4.2: both interfaces report Kelvin, 0 = unknown)
// ---------------------------------------------------------------------------

#[test]
fn kelvin_converts_to_celsius() {
    // Live fixtures: ATA 306 K → 32.85 °C, NVMe 326 K → 52.85 °C.
    assert_eq!(kelvin_to_celsius(306.0), Some(33));
    assert_eq!(kelvin_to_celsius(326.0), Some(53));
    assert_eq!(kelvin_to_celsius(325.0), Some(52));
    assert_eq!(kelvin_to_celsius(273.15), Some(0));
}

#[test]
fn kelvin_rejects_unknown_and_absurd() {
    // 0 = UDisks' "not collected"; absurd firmware values stay `None`
    // (a broken reading must never render as a real temperature).
    assert_eq!(kelvin_to_celsius(0.0), None);
    assert_eq!(kelvin_to_celsius(100.0), None); // −173 °C
    assert_eq!(kelvin_to_celsius(500.0), None); // +227 °C
}

// ---------------------------------------------------------------------------
// Block.PreferredDevice join key (NUL-terminated C string, live-verified)
// ---------------------------------------------------------------------------

#[test]
fn preferred_device_basename_joins_dd1_names() {
    assert_eq!(preferred_device_basename(b"/dev/sda\0"), Some("sda"));
    assert_eq!(
        preferred_device_basename(b"/dev/nvme0n1\0"),
        Some("nvme0n1")
    );
    assert_eq!(preferred_device_basename(b"/dev/dm-0\0"), Some("dm-0"));
}

#[test]
fn preferred_device_basename_rejects_malformed() {
    assert_eq!(preferred_device_basename(b""), None);
    assert_eq!(preferred_device_basename(b"/dev/"), None);
    assert_eq!(preferred_device_basename(b"sda"), None); // no path
    assert_eq!(preferred_device_basename(&[0xff, 0xfe]), None); // not UTF-8
}

// ---------------------------------------------------------------------------
// DD1 join-key resolution (W1): Block.Device is authoritative, PreferredDevice
// is only a fallback — a by-id PreferredDevice symlink must never fail the join
// ---------------------------------------------------------------------------

#[test]
fn block_device_joins_even_when_preferred_is_by_id_symlink() {
    // W1 regression: Block.Device is the authoritative /dev/nvme0n1 node, so
    // the join succeeds even when PreferredDevice is a /dev/disk/by-id/...
    // symlink (which must never trigger a false SMART UNAVAILABLE).
    let device = b"/dev/nvme0n1\0";
    let preferred = b"/dev/disk/by-id/nvme-KXG80ZNV256G_2401004900055\0";
    assert!(drive_matches_disk(Some(device), preferred, "nvme0n1"));
}

#[test]
fn preferred_device_is_only_a_fallback_when_device_absent() {
    // No Block.Device: fall back to PreferredDevice's basename.
    assert!(drive_matches_disk(None, b"/dev/sda\0", "sda"));
    // A by-id symlink still fails honestly when it is the only source
    // (never fabricate a join the host did not confirm).
    let by_id = b"/dev/disk/by-id/nvme-KXG80ZNV256G_2401004900055\0";
    assert!(!drive_matches_disk(None, by_id, "nvme0n1"));
}

// ---------------------------------------------------------------------------
// NVMe critical-warning decode (DF4 §4.3: `as` strings → log bitmask)
// ---------------------------------------------------------------------------

#[test]
fn critical_warning_decodes_udisks_strings() {
    let s = |v: &str| vec![v.to_owned()];
    assert_eq!(decode_critical_warning(&[]), 0x00); // empty = healthy
    assert_eq!(decode_critical_warning(&s("spare")), 0x01);
    assert_eq!(decode_critical_warning(&s("temperature")), 0x02);
    assert_eq!(decode_critical_warning(&s("degraded")), 0x04);
    assert_eq!(decode_critical_warning(&s("readonly")), 0x08);
    assert_eq!(decode_critical_warning(&s("volatile_mem")), 0x10);
    assert_eq!(decode_critical_warning(&s("pmr_readonly")), 0x20);
    // Combined + unknown future strings keep the mask honest (the
    // `!warnings.is_empty()` Failing trigger still fires).
    let mut two = s("spare");
    two.push("temperature".to_owned());
    assert_eq!(decode_critical_warning(&two), 0x03);
    assert_eq!(decode_critical_warning(&s("brand_new_warning")), 0x00);
}

// ---------------------------------------------------------------------------
// ATA ledger tuple parsing (`a(ysqiiixia{sv})`, live-verified shape)
// ---------------------------------------------------------------------------

#[test]
fn ata_tuple_maps_to_ledger_attribute() {
    // Live fixture: attr 9 power-on-hours, raw = POH milliseconds.
    let tuple = (
        9_u8,
        "power-on-hours".to_owned(),
        18_u16,
        100_i32,
        0_i32,
        0_i32,
        43_034_400_000_i64,
        2_i32,
        HashMap::new(),
    );
    let attr = ata_attribute(&tuple);
    assert_eq!(attr.id, 0x09);
    assert_eq!(attr.name, "power-on-hours");
    assert_eq!(attr.value, 18);
    assert_eq!(attr.worst, 100);
    assert_eq!(attr.threshold, 0);
    assert_eq!(attr.raw, 43_034_400_000);
}

#[test]
fn ata_tuple_clamps_contract_range() {
    // Negative raw counters saturate to 0; normalized values clamp into
    // the 0–255 `SmartAttribute` range.
    let tuple = (
        0x05_u8,
        "Reallocated_Sector_Ct".to_owned(),
        300_u16,
        -1_i32,
        999_i32,
        0_i32,
        -42_i64,
        0_i32,
        HashMap::new(),
    );
    let attr = ata_attribute(&tuple);
    assert_eq!(attr.value, 255);
    assert_eq!(attr.worst, 0);
    assert_eq!(attr.threshold, 255);
    assert_eq!(attr.raw, 0);
}

// ---------------------------------------------------------------------------
// NVMe health-log `a{sv}` reads
// ---------------------------------------------------------------------------

#[test]
fn nvme_log_reads_typed_values() {
    // Live fixture: INTEL SSDPEKNW010T8 health log.
    let mut log: HashMap<String, OwnedValue> = HashMap::new();
    log.insert("percent_used".to_owned(), OwnedValue::from(7_u8));
    log.insert(
        "total_data_written".to_owned(),
        OwnedValue::from(48_989_616_640_000_u64),
    );
    log.insert("media_errors".to_owned(), OwnedValue::from(true));
    assert_eq!(log_u8(&log, "percent_used"), Some(7));
    assert_eq!(
        log_u64(&log, "total_data_written"),
        Some(48_989_616_640_000)
    );
    // Wrong type and missing key both degrade to `None` (per-field).
    assert_eq!(log_u64(&log, "media_errors"), None);
    assert_eq!(log_u8(&log, "avail_spare"), None);
}

// ---------------------------------------------------------------------------
// Device-name joinability (D-Bus object-path charset; zvariant rejects
// `dm-0`-style hyphens — live-verified — so those answer `None`)
// ---------------------------------------------------------------------------

#[test]
fn device_name_charset() {
    assert!(valid_device_name("sda"));
    assert!(valid_device_name("nvme0n1"));
    assert!(valid_device_name("mmcblk0"));
    assert!(!valid_device_name(""));
    assert!(!valid_device_name("dm-0")); // hyphen: unjoinable object path
    assert!(!valid_device_name("a b"));
    assert!(!valid_device_name("a/b"));
}

// ---------------------------------------------------------------------------
// Health ladders + unavailable-reason mapping (E10 §2)
// ---------------------------------------------------------------------------

#[test]
fn ata_health_ladder() {
    // Clean drive → Good.
    assert_eq!(ata_health(true, true, false, 0, 0), SmartHealth::Good);
    // Unsupported/disabled SMART → honest Unavailable(NoSmartSupport).
    assert_eq!(
        ata_health(false, true, false, 0, 0),
        SmartHealth::Unavailable(SmartUnavailableReason::NoSmartSupport)
    );
    assert_eq!(
        ata_health(true, false, false, 0, 0),
        SmartHealth::Unavailable(SmartUnavailableReason::NoSmartSupport)
    );
    // Failing attribute or UDisks' own failing verdict → Failing.
    assert_eq!(ata_health(true, true, true, 0, 0), SmartHealth::Failing);
    assert_eq!(ata_health(true, true, false, 3, 0), SmartHealth::Failing);
    // Bad sectors (pending + reallocated aggregate) → Caution.
    assert_eq!(ata_health(true, true, false, 0, 12), SmartHealth::Caution);
}

#[test]
fn nvme_health_ladder() {
    let clean = || nvme_health(&[], "success", Some(100), Some(10));
    assert_eq!(clean(), SmartHealth::Good);
    // Any critical-warning string → Failing (mask carries the bits).
    assert_eq!(
        nvme_health(&["spare".to_owned()], "success", Some(1), Some(10)),
        SmartHealth::Failing
    );
    // A failed self-test predicts failure too.
    assert_eq!(
        nvme_health(&[], "failed: self-test log", Some(100), Some(10)),
        SmartHealth::Failing
    );
    // Spare below the device's own threshold → Caution.
    assert_eq!(
        nvme_health(&[], "success", Some(5), Some(10)),
        SmartHealth::Caution
    );
    // Missing log fields never guess a verdict.
    assert_eq!(
        nvme_health(&[], "in progress", None, None),
        SmartHealth::Good
    );
}

// ---------------------------------------------------------------------------
// Backend-level honest degrade (no real bus needed)
// ---------------------------------------------------------------------------

#[test]
fn bus_down_answers_no_udisks() {
    // The DF2 §3.1 true middle state: client built, bus down.
    let mut backend = UdisksSmartBackend::with_bus_down();
    let snapshot = backend.smart_for("sda").expect("honest answer");
    assert_eq!(
        snapshot.status,
        SmartHealth::Unavailable(SmartUnavailableReason::NoUdisks)
    );
    assert_eq!(snapshot.updated_epoch_s, 0);
}

#[test]
fn unjoinable_names_answer_none() {
    // Trait contract: `None` = the backend has no story for the device.
    let mut backend = UdisksSmartBackend::new();
    assert!(backend.smart_for("dm-0").is_none());
    assert!(backend.smart_for("").is_none());
}

// ---------------------------------------------------------------------------
// Live-host smoke test (SA1): the real UDisks2 bus end to end. Where
// `udisksd` is not running (containers/chroots/CI) every drive honestly
// answers `Unavailable(NoUdisks)` and the invariants still hold — the
// test never demands a specific host story, only the contract.
// ---------------------------------------------------------------------------

#[test]
fn live_host_smoke() {
    let mut backend = UdisksSmartBackend::new();
    let mut inventory = SystemDiskInventory;
    let disks = inventory.scan_disks();
    if disks.is_empty() {
        eprintln!("smoke: no sysfs block inventory — nothing to smoke");
        return;
    }
    let mut available = 0;
    for disk in &disks {
        let snapshot = backend
            .smart_for(&disk.name)
            .unwrap_or_else(|| panic!("{} must always answer", disk.name));
        check_invariants(&disk.name, &snapshot);
        if snapshot.status.is_available() {
            available += 1;
        }
        eprintln!(
            "smoke {}: {:?} temp={:?} poh={:?} attrs={}",
            disk.name,
            snapshot.status,
            snapshot.temp_c,
            snapshot.power_on_hours,
            snapshot.attributes.len()
        );
    }
    // On a SMART-capable desktop at least one drive carries a real
    // story; hosts with only virtual disks may legitimately have zero.
    eprintln!(
        "smoke: {}/{} drives with a real SMART story",
        available,
        disks.len()
    );
}

/// Per-snapshot contract invariants (E10 §2/§5): percentages in range,
/// the NVMe health derivation consistent, temperatures sane.
fn check_invariants(disk: &str, snapshot: &SmartSnapshot) {
    assert_eq!(snapshot.disk, disk);
    if let Some(pct) = snapshot.health_pct {
        assert!(pct <= 100, "{disk}: health_pct {pct} > 100");
    }
    if let (Some(used), Some(pct)) = (snapshot.percentage_used, snapshot.health_pct) {
        assert_eq!(
            pct,
            100_u8.saturating_sub(used),
            "{disk}: NVMe LIFE must be 100 − %USED"
        );
    }
    if let Some(temp) = snapshot.temp_c {
        assert!(
            temp <= 150,
            "{disk}: {temp} °C is not a plausible drive temp"
        );
    }
    if let Some(spare) = snapshot.available_spare {
        assert!(spare <= 100, "{disk}: available_spare {spare} > 100");
    }
}
