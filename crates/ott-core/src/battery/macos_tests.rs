//! CG4 macOS IOPowerSources contract tests: the `IopsFields` →
//! `RawPack` mapping and its `aggregate()` integration. The live
//! `IOPowerSources` smoke only runs on macOS.

use super::macos::{pack_from_iops, IopsFields};
use super::sysfs::aggregate;
use super::BatteryState;

/// The internal-battery baseline every mapping test starts from.
fn internal() -> IopsFields {
    IopsFields {
        transport: Some("Internal".to_owned()),
        ..IopsFields::default()
    }
}

/// UPS / serial / USB / network sources are skipped — the E06 "no false
/// peripheral battery" posture (only `TransportType` "Internal" counts).
#[test]
fn non_internal_transport_skipped() {
    for transport in ["USB", "Serial", "Network", "Ethernet", "Internal "] {
        let mut fields = internal();
        fields.transport = Some(transport.to_owned());
        assert!(pack_from_iops(&fields).is_none(), "{transport} must skip");
    }
    let mut fields = internal();
    fields.transport = None;
    assert!(pack_from_iops(&fields).is_none());
}

/// An absent battery bay (`IsPresent` false) drops; a present one stays.
#[test]
fn absent_bay_skipped() {
    let mut fields = internal();
    fields.is_present = Some(false);
    assert!(pack_from_iops(&fields).is_none());
    fields.is_present = Some(true);
    assert!(pack_from_iops(&fields).is_some());
}

/// Discharging: `BatteryPower` state, percent SoC, minutes → seconds ETA.
#[test]
fn discharging_state_and_eta() {
    let mut fields = internal();
    fields.power_state = Some("BatteryPower".to_owned());
    fields.current_capacity = Some(46);
    fields.max_capacity = Some(100);
    fields.time_to_empty_min = Some(185);
    let pack = pack_from_iops(&fields).expect("pack");
    assert_eq!(pack.status, "Discharging");
    assert_eq!(pack.capacity, Some(46));
    assert_eq!(pack.time_to_empty_now, Some(185 * 60));
    assert_eq!(pack.time_to_full_now, None);
}

/// The charging bit wins over `PowerSourceState` (charging while on AC);
/// time-to-full converts minutes → seconds.
#[test]
fn charging_state_and_eta() {
    let mut fields = internal();
    fields.is_charging = Some(true);
    fields.power_state = Some("ACPower".to_owned());
    fields.current_capacity = Some(78);
    fields.time_to_full_min = Some(102);
    let pack = pack_from_iops(&fields).expect("pack");
    assert_eq!(pack.status, "Charging");
    assert_eq!(pack.time_to_full_now, Some(102 * 60));
}

/// `-1` = "Still Calculating the Time" (IOPSKeys.h) → `None`, never 0.
#[test]
fn still_calculating_eta_is_none() {
    let mut fields = internal();
    fields.power_state = Some("BatteryPower".to_owned());
    fields.current_capacity = Some(50);
    fields.time_to_empty_min = Some(-1);
    let pack = pack_from_iops(&fields).expect("pack");
    assert_eq!(pack.time_to_empty_now, None);
}

/// The SoC ratio is unit-agnostic: a mAh pair (3000/5000) still yields
/// 60 % (Apple publishes percent; third-party gauges may not).
#[test]
fn capacity_ratio_is_unit_agnostic() {
    let mut fields = internal();
    fields.current_capacity = Some(3_000);
    fields.max_capacity = Some(5_000);
    let pack = pack_from_iops(&fields).expect("pack");
    assert_eq!(pack.capacity, Some(60));
}

/// Direct 0–100 reading fallback (no `MaxCapacity`); out-of-range
/// direct readings degrade to no SoC source (the widget hides).
#[test]
fn direct_percent_fallback() {
    let mut fields = internal();
    fields.current_capacity = Some(87);
    assert_eq!(pack_from_iops(&fields).expect("pack").capacity, Some(87));
    fields.current_capacity = Some(101);
    assert_eq!(pack_from_iops(&fields).expect("pack").capacity, None);
    fields.current_capacity = None;
    assert_eq!(pack_from_iops(&fields).expect("pack").capacity, None);
}

/// `aggregate()` integration: a discharging internal battery yields a
/// consistent snapshot; IOPS v1 has no power/health/cycle source.
#[test]
fn aggregate_integration() {
    let mut fields = internal();
    fields.is_present = Some(true);
    fields.power_state = Some("BatteryPower".to_owned());
    fields.current_capacity = Some(46);
    fields.max_capacity = Some(100);
    fields.time_to_empty_min = Some(185);
    let pack = pack_from_iops(&fields).expect("pack");
    let snap = aggregate(&[pack]).expect("snapshot");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.state, BatteryState::Discharging);
    assert_eq!(snap.time_to_empty_s, Some(185 * 60));
    assert!(snap.power_w.is_none());
    assert!(snap.health_pct.is_none());
    assert!(snap.cycle_count.is_none());
}

/// Mac desktop (no internal battery): no `Internal` source anywhere →
/// hard `None` (the E06 §4 auto-hide seam).
#[test]
fn desktop_mac_has_no_snapshot() {
    assert!(aggregate(&[]).is_none());
}

/// Live smoke (macOS only): sampling never panics and is always honest
/// (this dev host is Linux → not run).
#[test]
#[cfg(target_os = "macos")]
fn macos_provider_smoke_never_panics() {
    use super::macos::MacOsBatteryProvider;
    use super::BatteryProvider;
    let mut provider = MacOsBatteryProvider;
    if let Some(snap) = provider.sample_battery() {
        assert!(snap.soc_pct <= 100);
        // IOPS v1 exposes no power/health/cycle source (CG3 §2).
        assert!(snap.power_w.is_none());
        assert!(snap.health_pct.is_none());
        assert!(snap.cycle_count.is_none());
    }
}
