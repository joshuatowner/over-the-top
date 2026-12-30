//! CG4 macOS IOPowerSources contract tests: the `IopsFields` →
//! `RawPack` mapping, the AppleSmartBattery enrichment mapping, and
//! their `aggregate()` integration — including the M2 regression pin
//! that every dictionary key matches Apple's `IOPSKeys.h` verbatim.
//! The live `IOPowerSources` / `AppleSmartBattery` smoke only runs on
//! macOS.

use super::macos::{
    enrich_pack, pack_from_iops, IopsFields, SmartBatteryFields, KEY_CURRENT_CAPACITY,
    KEY_IS_CHARGING, KEY_IS_PRESENT, KEY_MAX_CAPACITY, KEY_POWER_SOURCE_STATE, KEY_TIME_TO_EMPTY,
    KEY_TIME_TO_FULL_CHARGE, KEY_TRANSPORT_TYPE, STATE_AC_POWER, STATE_BATTERY_POWER,
    TRANSPORT_INTERNAL,
};
use super::sysfs::aggregate;
use super::BatteryState;

/// The internal-battery baseline every mapping test starts from.
fn internal() -> IopsFields {
    IopsFields {
        transport: Some("Internal".to_owned()),
        ..IopsFields::default()
    }
}

/// M2 regression pin: every IOPS dictionary key/value must match
/// Apple's `IOPSKeys.h` verbatim (`apple-oss-distributions/IOKitUser`,
/// re-verified 2026-12-30). The earlier *no-space* literals never
/// matched a real description dictionary → the transport gate rejected
/// every source → the battery widget stayed hidden on every MacBook.
/// Trailing comments name the header constant each literal pins.
#[test]
fn iops_constants_match_apple_iopskeys_h() {
    assert_eq!(KEY_TRANSPORT_TYPE, "Transport Type");
    assert_eq!(KEY_IS_PRESENT, "Is Present");
    assert_eq!(KEY_POWER_SOURCE_STATE, "Power Source State");
    assert_eq!(KEY_IS_CHARGING, "Is Charging");
    assert_eq!(KEY_CURRENT_CAPACITY, "Current Capacity");
    assert_eq!(KEY_MAX_CAPACITY, "Max Capacity");
    assert_eq!(KEY_TIME_TO_EMPTY, "Time to Empty");
    assert_eq!(KEY_TIME_TO_FULL_CHARGE, "Time to Full Charge");
    // kIOPSTransportTypeKey, kIOPSIsPresentKey, kIOPSPowerSourceStateKey,
    // kIOPSIsChargingKey, kIOPSCurrentCapacityKey, kIOPSMaxCapacityKey,
    // kIOPSTimeToEmptyKey, kIOPSTimeToFullChargeKey (in order above).
    //
    // The value literals: `"Internal"` is the one genuine no-space form
    // (kIOPSInternalType); the `Power Source State` values are spaced
    // (kIOPSBatteryPowerValue / kIOPSACPowerValue).
    assert_eq!(TRANSPORT_INTERNAL, "Internal");
    assert_eq!(STATE_BATTERY_POWER, "Battery Power");
    assert_eq!(STATE_AC_POWER, "AC Power");
}

/// UPS / serial / USB / network sources are skipped — the E06 "no false
/// peripheral battery" posture (only the `Transport Type` "Internal"
/// counts). The skip list is the header's non-internal transport values
/// (`kIOPSSerialTransportType` / `kIOPSUSBTransportType` /
/// `kIOPSNetworkTransportType` / `kIOPSUPSType`) plus a trailing-space
/// edge case; `"InternalBattery"` is the separate `Type` key's value
/// (`kIOPSInternalBatteryType`), never a transport.
#[test]
fn non_internal_transport_skipped() {
    for transport in [
        "USB",
        "Serial",
        "Ethernet",
        "UPS",
        "Internal ",
        "InternalBattery",
    ] {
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

/// Discharging: `"Battery Power"` state, percent SoC, minutes → seconds ETA.
#[test]
fn discharging_state_and_eta() {
    let mut fields = internal();
    fields.power_state = Some("Battery Power".to_owned());
    fields.current_capacity = Some(46);
    fields.max_capacity = Some(100);
    fields.time_to_empty_min = Some(185);
    let pack = pack_from_iops(&fields).expect("pack");
    assert_eq!(pack.status, "Discharging");
    assert_eq!(pack.capacity, Some(46));
    assert_eq!(pack.time_to_empty_now, Some(185 * 60));
    assert_eq!(pack.time_to_full_now, None);
}

/// The charging bit wins over `Power Source State` (charging while on
/// AC); time-to-full converts minutes → seconds.
#[test]
fn charging_state_and_eta() {
    let mut fields = internal();
    fields.is_charging = Some(true);
    fields.power_state = Some("AC Power".to_owned());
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
    fields.power_state = Some("Battery Power".to_owned());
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
    fields.power_state = Some("Battery Power".to_owned());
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

/// The AppleSmartBattery enrichment baseline: a plausible MacBook
/// reading (mA signed / mV / mAh per the ioreg field reports).
fn smart_battery() -> SmartBatteryFields {
    SmartBatteryFields {
        amperage_ma: Some(-1_875), // negative = discharging (magnitude used)
        voltage_mv: Some(8_204),
        design_capacity_mah: Some(6_075),
        raw_max_capacity_mah: Some(4_701),
    }
}

/// mA/mV widen into the RawPack µA/µV family so `aggregate()`'s
/// verified power path (|I × V| / 1e12) applies unchanged.
#[test]
fn enrich_power_units() {
    let mut pack = pack_from_iops(&internal()).expect("pack");
    enrich_pack(&mut pack, &smart_battery());
    assert_eq!(pack.current_now, Some(-1_875_000));
    assert_eq!(pack.voltage_now, Some(8_204_000));
}

/// A partial reading (amperage without voltage) sets neither power
/// field — `aggregate()` needs both; honest `None`, never a half.
#[test]
fn enrich_partial_power_degrades() {
    let mut pack = pack_from_iops(&internal()).expect("pack");
    let fields = SmartBatteryFields {
        amperage_ma: Some(-1_875),
        ..SmartBatteryFields::default()
    };
    enrich_pack(&mut pack, &fields);
    assert!(pack.current_now.is_none());
    assert!(pack.voltage_now.is_none());
}

/// The mAh pair feeds the health ratio; a gauge error value (negative
/// `AppleRawMaxCapacity`) or zero design rides through and
/// `aggregate()`'s `capacity_pair` validation rejects it → health
/// `None` (never a fabricated 0 %).
#[test]
fn enrich_health_pair_and_garbage() {
    let mut pack = pack_from_iops(&internal()).expect("pack");
    enrich_pack(&mut pack, &smart_battery());
    assert_eq!(pack.charge_full, Some(4_701));
    assert_eq!(pack.charge_full_design, Some(6_075));

    let mut soc_fields = internal();
    soc_fields.current_capacity = Some(50); // keep an SoC source for aggregate
    let mut bad = pack_from_iops(&soc_fields).expect("pack");
    let garbage = SmartBatteryFields {
        raw_max_capacity_mah: Some(-1),
        design_capacity_mah: Some(0),
        ..SmartBatteryFields::default()
    };
    enrich_pack(&mut bad, &garbage);
    assert_eq!(bad.charge_full, Some(-1));
    let snap = aggregate(&[bad]).expect("snapshot");
    assert!(snap.health_pct.is_none());
}

/// Full integration: IOPS SoC/ETA + AppleSmartBattery power/health in
/// one snapshot — discharging sign, ~15.4 W magnitude (|-1875 mA ×
/// 8204 mV|), 77 % health (4701/6075). The enrichment must not
/// disturb the IOPS SoC (no `charge_now`, so the charge family stays
/// out of the SoC ratio).
#[test]
fn enriched_aggregate_power_and_health() {
    let mut fields = internal();
    fields.power_state = Some("Battery Power".to_owned());
    fields.current_capacity = Some(46);
    fields.max_capacity = Some(100);
    fields.time_to_empty_min = Some(185);
    let mut pack = pack_from_iops(&fields).expect("pack");
    enrich_pack(&mut pack, &smart_battery());
    let snap = aggregate(&[pack]).expect("snapshot");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.state, BatteryState::Discharging);
    let power = snap.power_w.expect("power while discharging");
    assert!((power + 15.4).abs() < 0.1, "power {power}");
    assert_eq!(snap.health_pct, Some(77));
    assert_eq!(snap.time_to_empty_s, Some(185 * 60));
    assert!(snap.cycle_count.is_none()); // cycles stay unread (scope)
}

/// Charging flips the power sign (the magnitude path is shared).
#[test]
fn enriched_aggregate_charging_sign() {
    let mut fields = internal();
    fields.is_charging = Some(true);
    fields.current_capacity = Some(78);
    let mut pack = pack_from_iops(&fields).expect("pack");
    let charging = SmartBatteryFields {
        amperage_ma: Some(1_500),
        voltage_mv: Some(8_100),
        ..SmartBatteryFields::default()
    };
    enrich_pack(&mut pack, &charging);
    let snap = aggregate(&[pack]).expect("snapshot");
    assert_eq!(snap.state, BatteryState::Charging);
    let power = snap.power_w.expect("power while charging");
    assert!((power - 12.15).abs() < 0.1, "power {power}"); // 1.5 A × 8.1 V
}

/// Live smoke (macOS only): sampling never panics and is always honest
/// (this dev host is Linux → not run). With the AppleSmartBattery
/// enrichment, power/health may now be `Some` on a real MacBook; the
/// invariants are the SoC range, finite power, and the still-unread
/// cycle count.
#[test]
#[cfg(target_os = "macos")]
fn macos_provider_smoke_never_panics() {
    use super::macos::MacOsBatteryProvider;
    use super::BatteryProvider;
    let mut provider = MacOsBatteryProvider;
    if let Some(snap) = provider.sample_battery() {
        assert!(snap.soc_pct <= 100);
        assert!(snap.power_w.is_none_or(|w| w.is_finite()));
        assert!(snap.health_pct.is_none_or(|h| h <= 100));
        // Cycle count stays unread on macOS (enrichment scope: power +
        // health only — CG4 §2 lists cycles as a later refinement).
        assert!(snap.cycle_count.is_none());
    }
}
