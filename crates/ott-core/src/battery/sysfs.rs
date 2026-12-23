//! Linux `/sys/class/power_supply` reader and pack aggregation (BA1).
//!
//! Pure `std::fs` text reads — zero shell, zero new crates (E06 §1
//! Option B). The scan/aggregation logic is platform-agnostic std code
//! (fixture-testable anywhere); only the provider's real-path entry is
//! `cfg(target_os = "linux")` — non-Linux samples `None` cleanly.
//!
//! Field set per E06 §1 Option B: `type`/`status`/`capacity`, the energy
//! family (`energy_now`/`energy_full`/`energy_full_design`, µWh) with the
//! charge family (`charge_now`/`charge_full`/`charge_full_design`, µAh) as
//! fallback, `power_now` (µW) or `current_now`×`voltage_now` for rate,
//! `time_to_empty_now`/`time_to_full_now` (seconds), `cycle_count`.

// The scan/aggregation helpers below are fixture-tested by
// `sysfs_tests`/`tests` on every OS; off-Linux only the `aggregate`/
// `RawPack` seam has production callers (the CG4 `win32`/`macos`
// providers synthesize onto it), while the sysfs readers stay
// Linux-only — the scoped allow keeps `clippy -D warnings` green without
// gating the parsers out of the cross-platform test runs (PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::fs;
use std::path::Path;

use super::{BatterySnapshot, BatteryState};

/// Battery provider backed by direct Linux `/sys/class/power_supply` reads.
///
/// Zero shell, zero new crates. Non-Linux platforms [`sample_battery`]
/// returns `None` cleanly — CG4 landed the native Win/mac collectors as
/// sibling providers (`win32`/`macos`), so this stub is now only the
/// fallback on platforms without a collector.
pub struct SysfsBatteryProvider;

#[cfg(target_os = "linux")]
impl super::BatteryProvider for SysfsBatteryProvider {
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        scan(Path::new("/sys/class/power_supply"))
    }
}

#[cfg(not(target_os = "linux"))]
impl super::BatteryProvider for SysfsBatteryProvider {
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        None
    }
}

/// Raw per-pack sysfs read — every field optional because drivers expose
/// different subsets; a missing/unparsable file is `None`, never a panic.
#[derive(Debug, Default, Clone)]
pub(super) struct RawPack {
    pub status: String,
    /// `capacity` attribute, 0–100 % (some drivers omit or report 0).
    pub capacity: Option<u32>,
    /// Energy family, µWh (voltage-based fuel gauges).
    pub energy_now: Option<i64>,
    pub energy_full: Option<i64>,
    pub energy_full_design: Option<i64>,
    /// Charge family, µAh (current-based fuel gauges).
    pub charge_now: Option<i64>,
    pub charge_full: Option<i64>,
    pub charge_full_design: Option<i64>,
    /// `power_now`, µW — driver sign (normalized by status at aggregate).
    pub power_now: Option<i64>,
    /// `current_now`, µA — sign convention varies across drivers (E06 §1).
    pub current_now: Option<i64>,
    /// `voltage_now`, µV.
    pub voltage_now: Option<i64>,
    /// `time_to_empty_now`, seconds (0 = unknown).
    pub time_to_empty_now: Option<u32>,
    /// `time_to_full_now`, seconds (0 = unknown).
    pub time_to_full_now: Option<u32>,
    pub cycle_count: Option<u32>,
}

/// Scan a `power_supply` root directory and aggregate every internal
/// battery pack into one [`BatterySnapshot`].
///
/// `None` when the root is unreadable (no sysfs), holds no battery-type
/// supply (desktop / UPS-only — the hard auto-hide seam), or no pack
/// exposes a readable SoC (E06 §3 failure posture).
pub(super) fn scan(root: &Path) -> Option<BatterySnapshot> {
    let entries = fs::read_dir(root).ok()?;
    let mut packs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let supply_type = fs::read_to_string(path.join("type"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if !is_internal_battery(&name, &supply_type) {
            continue;
        }
        packs.push(read_pack(&path));
    }
    aggregate(&packs)
}

/// Adapter/UPS/peripheral name prefixes excluded even when a driver
/// mislabels the supply `type: Battery` (second filter layer; the kernel
/// `type` attribute is the primary one).
const ADAPTER_NAME_PREFIXES: &[&str] = &["AC", "ADP", "UPS", "USB", "MAIN", "WIRELESS"];

/// Whether a `power_supply` entry is an internal battery pack.
///
/// Primary filter: kernel `type == Battery` (excludes `Mains`/UPS AC
/// sources, `USB` power-delivery supplies, `Wireless` charging pads).
/// When the `type` file is unreadable, fall back to a battery name prefix
/// (`BAT*`/`CMB*`, E06 §1 Option B). Second layer: adapter-ish name
/// prefixes are dropped regardless. Bluetooth peripheral cells never
/// reach `power_supply` at all (HID/Battery-Service channel) and need no
/// filter here.
fn is_internal_battery(name: &str, supply_type: &str) -> bool {
    let classified = if supply_type.is_empty() {
        battery_name_prefix(name)
    } else {
        supply_type.eq_ignore_ascii_case("Battery")
    };
    classified && !is_adapter_name(name)
}

/// `BAT*`/`CMB*` name-prefix fallback for supplies without a `type` file.
fn battery_name_prefix(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.starts_with("BAT") || upper.starts_with("CMB")
}

/// Adapter/UPS/peripheral name guard (case-insensitive prefix).
fn is_adapter_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ADAPTER_NAME_PREFIXES.iter().any(|p| upper.starts_with(p))
}

/// Read one battery supply directory into a [`RawPack`] (defensive: every
/// missing/unparsable file degrades to `None`).
pub(super) fn read_pack(path: &Path) -> RawPack {
    let read_i64 = |file: &str| read_sysfs_i64(&path.join(file));
    let read_u32 = |file: &str| read_sysfs_u32(&path.join(file));
    RawPack {
        status: fs::read_to_string(path.join("status"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default(),
        capacity: read_u32("capacity"),
        energy_now: read_i64("energy_now"),
        energy_full: read_i64("energy_full"),
        energy_full_design: read_i64("energy_full_design"),
        charge_now: read_i64("charge_now"),
        charge_full: read_i64("charge_full"),
        charge_full_design: read_i64("charge_full_design"),
        power_now: read_i64("power_now"),
        current_now: read_i64("current_now"),
        voltage_now: read_i64("voltage_now"),
        time_to_empty_now: read_u32("time_to_empty_now"),
        time_to_full_now: read_u32("time_to_full_now"),
        cycle_count: read_u32("cycle_count"),
    }
}

/// Read a signed sysfs integer (µ-unit text file); blank/unparsable →
/// `None`. Negative values stay meaningful (`current_now`/`power_now`
/// sign conventions vary per driver).
fn read_sysfs_i64(path: &Path) -> Option<i64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

/// Read an unsigned sysfs integer; negative values (some drivers report
/// `-1` on error) and unparsable text → `None`.
fn read_sysfs_u32(path: &Path) -> Option<u32> {
    let value: i64 = read_sysfs_i64(path)?;
    (value >= 0).then_some(value as u32)
}

/// Aggregate raw packs into one [`BatterySnapshot`] (E06 §2):
///
/// - **SoC** = Σnow/Σfull across packs in whichever capacity family the
///   drivers expose (energy µWh preferred, charge µAh fallback); packs
///   without a readable pair are skipped in the ratio, and a root with no
///   pair anywhere falls back to the mean `capacity` attribute. No SoC
///   source at all → `None` (unreadable battery hides).
/// - **State** priority: any Charging > any Discharging > all at rest →
///   Full > Unknown.
/// - **Power**: magnitude summed across packs (`power_now` µW preferred,
///   else |current_now| × voltage_now / 1e12 — driver sign conventions
///   vary, so the sign comes from the state: discharging negative,
///   charging positive, at rest `None`).
/// - **ETAs**: time-to-empty = min positive `time_to_empty_now` (the pack
///   that empties first) gated on Discharging; time-to-full = max
///   positive `time_to_full_now` gated on Charging. BA2 smooths these
///   instantaneous driver values.
/// - **Health** = Σfull/Σdesign over packs exposing a design capacity;
///   **cycles** = max reported.
pub(super) fn aggregate(packs: &[RawPack]) -> Option<BatterySnapshot> {
    if packs.is_empty() {
        return None; // desktop / no battery → hard None (auto-hide)
    }
    let state = aggregate_state(packs);
    let soc_pct = aggregate_soc(packs)?;
    Some(BatterySnapshot {
        soc_pct,
        power_w: aggregate_power(packs, state),
        state,
        time_to_empty_s: time_to_empty(packs, state),
        time_to_full_s: time_to_full(packs, state),
        health_pct: aggregate_health(packs),
        cycle_count: packs.iter().filter_map(|p| p.cycle_count).max(),
    })
}

/// Map one raw sysfs `status` string to a [`BatteryState`].
pub(super) fn pack_state(status: &str) -> BatteryState {
    match status.trim().to_ascii_lowercase().as_str() {
        "charging" => BatteryState::Charging,
        "discharging" => BatteryState::Discharging,
        "full" | "not charging" | "not discharging" => BatteryState::Full,
        _ => BatteryState::Unknown,
    }
}

/// State priority across packs: any Charging wins, else any Discharging,
/// else every pack at rest/full → Full, else Unknown.
fn aggregate_state(packs: &[RawPack]) -> BatteryState {
    let states: Vec<BatteryState> = packs.iter().map(|p| pack_state(&p.status)).collect();
    if states.contains(&BatteryState::Charging) {
        BatteryState::Charging
    } else if states.contains(&BatteryState::Discharging) {
        BatteryState::Discharging
    } else if states.iter().all(|&s| s == BatteryState::Full) {
        BatteryState::Full
    } else {
        BatteryState::Unknown
    }
}

/// SoC aggregation: Σnow/Σfull over packs with a readable capacity pair,
/// falling back to the mean `capacity` attribute, else `None`.
fn aggregate_soc(packs: &[RawPack]) -> Option<u8> {
    let pairs: Vec<(f64, f64)> = packs.iter().filter_map(pack_capacity_pair).collect();
    let full: f64 = pairs.iter().map(|p| p.1).sum();
    if !pairs.is_empty() && full > 0.0 {
        let now: f64 = pairs.iter().map(|p| p.0).sum();
        return Some(pct_of(now, full));
    }
    let caps: Vec<f64> = packs
        .iter()
        .filter_map(|p| p.capacity.map(|c| c as f64))
        .collect();
    if caps.is_empty() {
        return None;
    }
    let mean = caps.iter().sum::<f64>() / caps.len() as f64;
    Some(mean.round().clamp(0.0, 100.0) as u8)
}

/// One pack's (now, full) capacity pair in its driver's family: energy µWh
/// preferred, charge µAh fallback. Both must be present, `full > 0` and
/// `now >= 0` (some drivers report `-1` on error).
fn pack_capacity_pair(pack: &RawPack) -> Option<(f64, f64)> {
    let energy = capacity_pair(pack.energy_now, pack.energy_full);
    let charge = capacity_pair(pack.charge_now, pack.charge_full);
    energy.or(charge)
}

/// Validate and widen a (now, full) sysfs pair.
fn capacity_pair(now: Option<i64>, full: Option<i64>) -> Option<(f64, f64)> {
    let (now, full) = (now?, full?);
    (full > 0 && now >= 0).then_some((now as f64, full as f64))
}

/// Percentage with round-half-up and a 0–100 clamp (gauge errors above
/// full clamp to 100; a fresh pack rounding over design clamps too).
fn pct_of(now: f64, full: f64) -> u8 {
    (now / full * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Signed power aggregation (03_battery_r2 convention: negative =
/// discharging, positive = charging); `None` at rest or with no magnitude
/// source anywhere.
fn aggregate_power(packs: &[RawPack], state: BatteryState) -> Option<f32> {
    let sign = match state {
        BatteryState::Discharging => -1.0,
        BatteryState::Charging => 1.0,
        BatteryState::Full | BatteryState::Unknown => return None,
    };
    let watts: Vec<f64> = packs.iter().filter_map(pack_watts).collect();
    if watts.is_empty() {
        return None;
    }
    Some((sign * watts.iter().sum::<f64>()) as f32)
}

/// One pack's magnitude in watts: `power_now` µW first, else
/// |current_now µA × voltage_now µV| / 1e12 (driver sign conventions vary,
/// E06 §1 — magnitude only; the snapshot sign comes from the state).
/// Note: E06 §1 quotes `/1e6` for a mA×mV reading; sysfs reports µ-units,
/// so the watt conversion is 1e-6 A × 1e-6 V = 1e-12.
fn pack_watts(pack: &RawPack) -> Option<f64> {
    if let Some(power_uw) = pack.power_now {
        return Some((power_uw as f64).abs() / 1_000_000.0);
    }
    let (current_ua, voltage_uv) = (pack.current_now?, pack.voltage_now?);
    Some((current_ua as f64).abs() * (voltage_uv as f64).abs() / 1_000_000_000_000.0)
}

/// Time-to-empty: min positive `time_to_empty_now` (the pack that empties
/// first), gated on Discharging.
fn time_to_empty(packs: &[RawPack], state: BatteryState) -> Option<u32> {
    (state == BatteryState::Discharging)
        .then(|| {
            packs
                .iter()
                .filter_map(|p| p.time_to_empty_now)
                .filter(|&s| s > 0)
                .min()
        })
        .flatten()
}

/// Time-to-full: max positive `time_to_full_now` (the pack that fills
/// last), gated on Charging.
fn time_to_full(packs: &[RawPack], state: BatteryState) -> Option<u32> {
    (state == BatteryState::Charging)
        .then(|| {
            packs
                .iter()
                .filter_map(|p| p.time_to_full_now)
                .filter(|&s| s > 0)
                .max()
        })
        .flatten()
}

/// Health = Σfull/Σdesign over packs exposing a design capacity (energy
/// family preferred, charge fallback); `None` with no design source.
fn aggregate_health(packs: &[RawPack]) -> Option<u8> {
    let pairs: Vec<(f64, f64)> = packs.iter().filter_map(pack_health_pair).collect();
    let design: f64 = pairs.iter().map(|p| p.1).sum();
    if design <= 0.0 {
        return None;
    }
    let full: f64 = pairs.iter().map(|p| p.0).sum();
    Some(pct_of(full, design))
}

/// One pack's (full, design) health pair: energy family preferred, charge
/// fallback; both validated by [`capacity_pair`].
fn pack_health_pair(pack: &RawPack) -> Option<(f64, f64)> {
    let energy = capacity_pair(pack.energy_full, pack.energy_full_design);
    let charge = capacity_pair(pack.charge_full, pack.charge_full_design);
    energy.or(charge)
}
