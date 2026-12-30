//! macOS battery via the public `IOPowerSources` API (CG4,
//! `XPLAT_COLLECTORS.md` §2): snapshot → list → per-source description,
//! each mapped onto a synthesized [`RawPack`] so the existing
//! `aggregate()` path and widget contract stay untouched.
//!
//! Key values and units are pinned **verbatim** against `IOPSKeys.h`
//! (`apple-oss-distributions/IOKitUser`, re-verified 2026-12-30): every
//! description key is a *space* form — `"Transport Type"` / `"Is
//! Present"` / `"Power Source State"` / `"Is Charging"` / `"Current
//! Capacity"` / `"Max Capacity"` / `"Time to Empty"` / `"Time to Full
//! Charge"` — and the state values are `"Battery Power"` / `"AC Power"`.
//! ETAs are **minutes** with `-1` = "still calculating", and internal
//! batteries are the `Transport Type` `"Internal"` sources (UPS/
//! serial/USB/network sources are skipped — the E06 "no false
//! peripheral battery" posture).
//!
//! Ownership (Apple docs, `IOPowerSources.h`): the blob and the list
//! are +1 (released here); the per-source description dictionary is
//! **owned by the blob — never released**.
//!
//! Power W / health have no IOPS v1 source; they come from the
//! `AppleSmartBattery` IORegistry enrichment below (each field degrades
//! honestly to `None`). Cycles stay `None` (a later refinement).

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

/// Pinned `IOPSKeys.h` key values — verbatim, *with spaces*, per
/// `apple-oss-distributions/IOKitUser/ps.subproj/IOPSKeys.h`
/// (`kIOPSTransportTypeKey`, `kIOPSIsPresentKey`,
/// `kIOPSPowerSourceStateKey`, `kIOPSIsChargingKey`,
/// `kIOPSCurrentCapacityKey`, `kIOPSMaxCapacityKey`,
/// `kIOPSTimeToEmptyKey`, `kIOPSTimeToFullChargeKey`). The no-space
/// forms this file used to carry matched nothing in a real
/// `IOPSGetPowerSourceDescription` dictionary, so every source failed
/// the transport gate and the widget never appeared on a MacBook.
/// `pub(super)` so the fixtures in `macos_tests` pin them literally.
pub(super) const KEY_TRANSPORT_TYPE: &str = "Transport Type";
pub(super) const KEY_IS_PRESENT: &str = "Is Present";
pub(super) const KEY_POWER_SOURCE_STATE: &str = "Power Source State";
pub(super) const KEY_IS_CHARGING: &str = "Is Charging";
pub(super) const KEY_CURRENT_CAPACITY: &str = "Current Capacity";
pub(super) const KEY_MAX_CAPACITY: &str = "Max Capacity";
pub(super) const KEY_TIME_TO_EMPTY: &str = "Time to Empty";
pub(super) const KEY_TIME_TO_FULL_CHARGE: &str = "Time to Full Charge";
/// `kIOPSInternalType` — the internal-battery transport value. The one
/// literal that genuinely has no space (verified: a real MacBook's
/// description carries `"Transport Type" = Internal`).
pub(super) const TRANSPORT_INTERNAL: &str = "Internal";
/// `kIOPSBatteryPowerValue` / `kIOPSACPowerValue` — the
/// `kIOPSPowerSourceStateKey` values (both spaced).
pub(super) const STATE_BATTERY_POWER: &str = "Battery Power";
pub(super) const STATE_AC_POWER: &str = "AC Power";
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

/// Snapshot → list → one [`RawPack`] per internal, present source,
/// enriched with the AppleSmartBattery power/health readings. Any FFI
/// failure degrades to fewer/no packs (never a panic, never a stale
/// number).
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
    // One system battery per Mac: attach the registry enrichment only
    // to an unambiguous single pack (two internal packs would
    // double-count the same system reading in `aggregate()`); zero or
    // multi → skip honestly.
    if packs.len() == 1 {
        if let Some(asb) = sample_smart_battery() {
            enrich_pack(&mut packs[0], &asb);
        }
    }
    packs // the snapshot (blob + list) releases itself on drop
}

/// Map one IOPS description into a [`RawPack`] (pure — fixture tested
/// everywhere). `None` for non-internal sources (UPS et al.) and for
/// absent battery bays (`Is Present` false).
///
/// State: the charging bit wins; else `Power Source State` decides
/// (`"Battery Power"` → Discharging, `"AC Power"` → Full); anything
/// else stays Unknown. SoC is the `Current Capacity`/`Max Capacity`
/// ratio (Apple publishes both in percent; the ratio also works for a
/// mAh pair), falling back to a direct 0–100 reading. ETAs convert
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

// --- AppleSmartBattery enrichment (CG4 §2 "richer later") -----------------
//
// IOPS v1 exposes no power/health source; the `AppleSmartBattery`
// IORegistry entry does. Property names are NOT public headers — they
// are verified via ioreg field reports (deallocatedobjects.com +
// tendmac.app, macOS 27) and `XPLAT_COLLECTORS.md` §2, so every field
// degrades honestly to `None` when absent. Key locations: amperage /
// voltage sit at the top level; the capacity keys moved from the top
// level into the `BatteryData` sub-dictionary on macOS 27, so both
// places are probed (top level first). The top-level `MaxCapacity` /
// `CurrentCapacity` are *percentages* on Apple Silicon (a trap) and
// are never read here. The `AppleSmartBatteryPack` child copy is not
// needed (no temperature/cycle reads).

/// The IORegistry class of the system-battery service (the `ioreg -rn`
/// name; `IOServiceMatching` field-verified via the Stats app + the
/// macOS 27 reports above).
const ASB_CLASS: &str = "AppleSmartBattery";
/// ioreg property names (no-space forms — registry keys, not
/// `IOPSKeys.h` constants). `InstantAmperage` is the older macOS name;
/// macOS 27 renamed it to `Amperage` (both probed, top level only).
const ASB_AMPERAGE: &str = "InstantAmperage";
const ASB_AMPERAGE_ALT: &str = "Amperage";
const ASB_VOLTAGE: &str = "Voltage";
const ASB_DESIGN_CAPACITY: &str = "DesignCapacity";
const ASB_RAW_MAX_CAPACITY: &str = "AppleRawMaxCapacity";
/// The macOS 27+ sub-dictionary the capacity keys moved into.
const ASB_BATTERY_DATA: &str = "BatteryData";

/// AppleSmartBattery fields for the power/health enrichment; every one
/// optional (absent registry key → `None` → the widget row hides — the
/// honest degrade, never a fabricated number).
#[derive(Debug, Default)]
pub(super) struct SmartBatteryFields {
    /// `InstantAmperage` / `Amperage`, mA, signed — negative while
    /// discharging (`aggregate()` uses the magnitude; the sign comes
    /// from the state, the E06 sign-convention posture).
    pub amperage_ma: Option<i64>,
    /// `Voltage`, mV.
    pub voltage_mv: Option<i64>,
    /// `DesignCapacity`, mAh — what the battery held new.
    pub design_capacity_mah: Option<i64>,
    /// `AppleRawMaxCapacity`, mAh — the full-charge capacity now.
    pub raw_max_capacity_mah: Option<i64>,
}

/// Attach the AppleSmartBattery power/health sources to one IOPS pack
/// (pure — fixture tested everywhere). The mA/mV readings widen into
/// the RawPack µA/µV family so `aggregate()`'s verified power path
/// (|I × V| / 1e12, sign from state) applies unchanged, and the mAh
/// pair feeds its health ratio (Σfull/Σdesign). A partial pair stays
/// `None` (aggregate hides that row); garbage values ride through and
/// `aggregate()`'s `capacity_pair` validation rejects them.
pub(super) fn enrich_pack(pack: &mut RawPack, fields: &SmartBatteryFields) {
    if let (Some(ma), Some(mv)) = (fields.amperage_ma, fields.voltage_mv) {
        pack.current_now = Some(ma.saturating_mul(1_000)); // mA → µA
        pack.voltage_now = Some(mv.saturating_mul(1_000)); // mV → µV
    }
    if let (Some(full), Some(design)) = (fields.raw_max_capacity_mah, fields.design_capacity_mah) {
        pack.charge_full = Some(full);
        pack.charge_full_design = Some(design);
    }
}

/// First `AppleSmartBattery` entry's fields; `None` on desktops (no
/// such service) or any FFI failure — the enrichment degrades.
#[cfg(target_os = "macos")]
fn sample_smart_battery() -> Option<SmartBatteryFields> {
    use crate::xplat::{io_object_release, ServiceIterator};
    let iterator = ServiceIterator::new(ASB_CLASS)?;
    let mut fields = None;
    for entry in iterator {
        fields = smart_battery_fields(entry);
        io_object_release(entry);
        if fields.is_some() {
            break;
        }
    }
    fields
}

/// One entry's property snapshot → [`SmartBatteryFields`] (the +1
/// properties dictionary is released here; the `BatteryData`
/// sub-dictionary is owned by it — never released).
#[cfg(target_os = "macos")]
fn smart_battery_fields(entry: u32) -> Option<SmartBatteryFields> {
    use crate::xplat::{
        cf_dict_i64, cf_dict_value, cf_release, io_entry_properties, CFDictionaryRef,
    };
    let props = io_entry_properties(entry)?;
    let battery_data = cf_dict_value(props, ASB_BATTERY_DATA).map(|v| v as CFDictionaryRef);
    let in_battery_data = |key: &str| battery_data.and_then(|d| cf_dict_i64(d, key));
    let fields = SmartBatteryFields {
        amperage_ma: cf_dict_i64(props, ASB_AMPERAGE)
            .or_else(|| cf_dict_i64(props, ASB_AMPERAGE_ALT)),
        voltage_mv: cf_dict_i64(props, ASB_VOLTAGE),
        design_capacity_mah: cf_dict_i64(props, ASB_DESIGN_CAPACITY)
            .or_else(|| in_battery_data(ASB_DESIGN_CAPACITY)),
        raw_max_capacity_mah: cf_dict_i64(props, ASB_RAW_MAX_CAPACITY)
            .or_else(|| in_battery_data(ASB_RAW_MAX_CAPACITY)),
    };
    cf_release(props);
    Some(fields)
}
