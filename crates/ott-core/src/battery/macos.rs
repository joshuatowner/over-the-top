//! macOS battery via the public `IOPowerSources` API (CG4,
//! `XPLAT_COLLECTORS.md` §2): snapshot → list → per-source description,
//! each mapped onto a synthesized [`RawPack`] so the existing
//! `aggregate()` path and widget contract stay untouched.
//!
//! Key values and units are pinned against `IOPSKeys.h`
//! (`apple-oss-distributions/IOKitUser`): they are the *no-space*
//! `"CurrentCapacity"` / `"IsCharging"` / `"TimetoEmpty"` /
//! `"TimetoFullCharge"` forms, ETAs are **minutes** with `-1` =
//! "still calculating", and internal batteries are the `TransportType`
//! `"Internal"` sources (UPS/serial/USB/network sources are skipped —
//! the E06 "no false peripheral battery" posture).
//!
//! Ownership (Apple docs): the blob and the list are +1 (released
//! here); the per-source description dictionary is **owned by the
//! blob — never released**.
//!
//! Power W / health / cycles have no IOPS v1 source and stay `None`
//! (the `AppleSmartBattery` IORegistry enrichment is CG3 §2 follow-up).

// Off-macOS the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
use super::sysfs::aggregate;
use super::sysfs::RawPack;
#[cfg(target_os = "macos")]
use super::{BatteryProvider, BatterySnapshot};

/// Pinned `IOPSKeys.h` key values (no-space forms — verified against
/// `apple-oss-distributions/IOKitUser/ps.subproj/IOPSKeys.h`).
const KEY_TRANSPORT_TYPE: &str = "TransportType";
const KEY_IS_PRESENT: &str = "IsPresent";
const KEY_POWER_SOURCE_STATE: &str = "PowerSourceState";
const KEY_IS_CHARGING: &str = "IsCharging";
const KEY_CURRENT_CAPACITY: &str = "CurrentCapacity";
const KEY_MAX_CAPACITY: &str = "MaxCapacity";
const KEY_TIME_TO_EMPTY: &str = "TimetoEmpty";
const KEY_TIME_TO_FULL_CHARGE: &str = "TimetoFullCharge";
/// `kIOPSInternalType` — the internal-battery transport value.
const TRANSPORT_INTERNAL: &str = "Internal";
/// `kIOPSBatteryPowerValue` / `kIOPSACPowerValue` state values.
const STATE_BATTERY_POWER: &str = "BatteryPower";
const STATE_AC_POWER: &str = "ACPower";
/// IOPS ETAs are minutes; the snapshot contract is seconds.
const MINUTES_TO_SECONDS: u32 = 60;

/// One power source's description fields, extracted as plain values so
/// the mapping below stays pure and fixture-testable on every OS.
#[derive(Debug, Default)]
pub(super) struct IopsFields {
    pub transport: Option<String>,
    pub is_present: Option<bool>,
    pub power_state: Option<String>,
    pub is_charging: Option<bool>,
    pub current_capacity: Option<i64>,
    pub max_capacity: Option<i64>,
    pub time_to_empty_min: Option<i64>,
    pub time_to_full_min: Option<i64>,
}

/// Battery provider backed by the public `IOPowerSources` API (CG4).
///
/// Zero shell, zero new crates. Mac desktops expose no internal battery
/// → no `Internal` source → hard `None` (the E06 §4 auto-hide seam).
pub struct MacOsBatteryProvider;

#[cfg(target_os = "macos")]
impl BatteryProvider for MacOsBatteryProvider {
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        aggregate(&sample_internal_packs())
    }
}

/// Snapshot → list → one [`RawPack`] per internal, present source.
/// Any FFI failure degrades to fewer/no packs (never a panic, never a
/// stale number).
#[cfg(target_os = "macos")]
fn sample_internal_packs() -> Vec<RawPack> {
    use crate::xplat::{cf_dict_bool, cf_dict_i64, cf_dict_string, IopsSnapshot};
    let Some(snapshot) = IopsSnapshot::acquire() else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for description in snapshot.descriptions() {
        let fields = IopsFields {
            transport: cf_dict_string(description, KEY_TRANSPORT_TYPE),
            is_present: cf_dict_bool(description, KEY_IS_PRESENT),
            power_state: cf_dict_string(description, KEY_POWER_SOURCE_STATE),
            is_charging: cf_dict_bool(description, KEY_IS_CHARGING),
            current_capacity: cf_dict_i64(description, KEY_CURRENT_CAPACITY),
            max_capacity: cf_dict_i64(description, KEY_MAX_CAPACITY),
            time_to_empty_min: cf_dict_i64(description, KEY_TIME_TO_EMPTY),
            time_to_full_min: cf_dict_i64(description, KEY_TIME_TO_FULL_CHARGE),
        };
        if let Some(pack) = pack_from_iops(&fields) {
            packs.push(pack);
        }
    }
    packs // the snapshot (blob + list) releases itself on drop
}

/// Map one IOPS description into a [`RawPack`] (pure — fixture tested
/// everywhere). `None` for non-internal sources (UPS et al.) and for
/// absent battery bays (`IsPresent` false).
///
/// State: the charging bit wins; else `PowerSourceState` decides
/// (`BatteryPower` → Discharging, `ACPower` → Full); anything else
/// stays Unknown. SoC is the `CurrentCapacity`/`MaxCapacity` ratio
/// (Apple publishes both in percent; the ratio also works for a mAh
/// pair), falling back to a direct 0–100 reading. ETAs convert
/// minutes → seconds (`-1` "still calculating" → `None`).
pub(super) fn pack_from_iops(fields: &IopsFields) -> Option<RawPack> {
    if fields.transport.as_deref() != Some(TRANSPORT_INTERNAL) {
        return None;
    }
    if fields.is_present == Some(false) {
        return None;
    }
    let status = if fields.is_charging == Some(true) {
        "Charging"
    } else {
        match fields.power_state.as_deref() {
            Some(STATE_BATTERY_POWER) => "Discharging",
            Some(STATE_AC_POWER) => "Full",
            _ => "Unknown",
        }
    };
    Some(RawPack {
        status: status.to_owned(),
        capacity: soc_percent(fields.current_capacity, fields.max_capacity),
        time_to_empty_now: minutes_to_seconds(fields.time_to_empty_min),
        time_to_full_now: minutes_to_seconds(fields.time_to_full_min),
        ..RawPack::default()
    })
}

/// SoC percent from the (current, max) capacity pair: the ratio when
/// `max > 0`, else a direct 0–100 reading; `None` when no usable
/// source exists (`aggregate()` then hides the widget).
fn soc_percent(current: Option<i64>, max: Option<i64>) -> Option<u32> {
    let current = current?;
    if let Some(max) = max {
        if max > 0 {
            let percent = (current as f64 / max as f64 * 100.0).round();
            return Some(percent.clamp(0.0, 100.0) as u32);
        }
    }
    u8::try_from(current)
        .ok()
        .filter(|&p| p <= 100)
        .map(u32::from)
}

/// IOPS minutes → snapshot seconds; `-1` ("still calculating"), other
/// negatives and absent values → `None`.
fn minutes_to_seconds(minutes: Option<i64>) -> Option<u32> {
    let minutes = minutes?;
    (minutes > 0).then(|| (minutes as u32).saturating_mul(MINUTES_TO_SECONDS))
}
