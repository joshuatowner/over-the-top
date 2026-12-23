//! CG4 Win32 battery contract tests: the `SYSTEM_POWER_STATUS` →
//! `RawPack` mapping and its `aggregate()` integration. The live
//! `GetSystemPowerStatus` smoke only runs on Windows.

use super::sysfs::aggregate;
use super::win32::{pack_from_power_status, SystemPowerStatus};
use super::BatteryState;

/// `0xFFFFFFFF` — the MSDN "unknown" lifetime sentinel.
const UNKNOWN_SECONDS: u32 = u32::MAX;

fn status(ac: u8, flag: u8, percent: u8, life: u32, full_life: u32) -> SystemPowerStatus {
    SystemPowerStatus {
        ac_line_status: ac,
        battery_flag: flag,
        battery_life_percent: percent,
        battery_life_time: life,
        battery_full_life_time: full_life,
    }
}

/// On battery, discharging: 46 % SoC, 3h05m to empty, no time-to-full.
#[test]
fn discharging_maps_to_discharging_pack() {
    let pack = pack_from_power_status(&status(0, 1, 46, 11_100, UNKNOWN_SECONDS)).expect("pack");
    assert_eq!(pack.status, "Discharging");
    assert_eq!(pack.capacity, Some(46));
    assert_eq!(pack.time_to_empty_now, Some(11_100));
    assert_eq!(pack.time_to_full_now, None);
}

/// The charging bit wins over the AC line (charging while on AC).
#[test]
fn charging_bit_wins() {
    let pack = pack_from_power_status(&status(1, 8 | 1, 78, UNKNOWN_SECONDS, 6_120)).expect("pack");
    assert_eq!(pack.status, "Charging");
    assert_eq!(pack.capacity, Some(78));
    assert_eq!(pack.time_to_full_now, Some(6_120));
}

/// On AC, not charging → Full (the `aggregate()` at-rest state).
#[test]
fn ac_not_charging_is_full() {
    let pack = pack_from_power_status(&status(1, 1, 100, 0, 0)).expect("pack");
    assert_eq!(pack.status, "Full");
}

/// Unknown AC line without the charging bit stays Unknown — never
/// guessed as Full/Discharging.
#[test]
fn unknown_ac_line_is_unknown() {
    let pack = pack_from_power_status(&status(255, 1, 50, 0, 0)).expect("pack");
    assert_eq!(pack.status, "Unknown");
}

/// Desktop / battery-less VM: `BatteryFlag` 128 (no system battery) or
/// 255 (unknown) → hard `None` (the E06 §4 auto-hide seam).
#[test]
fn no_system_battery_is_none() {
    assert!(pack_from_power_status(&status(1, 128, 255, 0, 0)).is_none());
    assert!(pack_from_power_status(&status(1, 255, 255, 0, 0)).is_none());
}

/// `BatteryLifePercent` 255 (unknown) → no SoC source → the widget
/// hides instead of rendering a blank (E06 §3).
#[test]
fn unknown_percent_hides() {
    let pack = pack_from_power_status(&status(0, 1, 255, 3_600, 0)).expect("pack read");
    assert_eq!(pack.capacity, None);
    assert!(aggregate(&[pack]).is_none());
}

/// `aggregate()` integration: a discharging Win32 pack yields a
/// consistent snapshot; Win32 has no power/health/cycle source, so
/// those rows stay `None` (per-field degrade).
#[test]
fn aggregate_integration() {
    let pack = pack_from_power_status(&status(0, 2 | 4, 12, 2_280, UNKNOWN_SECONDS)).expect("pack");
    let snap = aggregate(&[pack]).expect("snapshot");
    assert_eq!(snap.soc_pct, 12);
    assert_eq!(snap.state, BatteryState::Discharging);
    assert_eq!(snap.time_to_empty_s, Some(2_280));
    assert!(snap.power_w.is_none());
    assert!(snap.health_pct.is_none());
    assert!(snap.cycle_count.is_none());
}

/// Live smoke (Windows only): sampling never panics; a snapshot is
/// always internally consistent (this dev host is Linux → not run).
#[test]
#[cfg(target_os = "windows")]
fn win32_provider_smoke_never_panics() {
    use super::win32::Win32BatteryProvider;
    use super::BatteryProvider;
    let mut provider = Win32BatteryProvider;
    if let Some(snap) = provider.sample_battery() {
        assert!(snap.soc_pct <= 100);
        // Win32 v1 exposes no power/health/cycle source (CG3 §2).
        assert!(snap.power_w.is_none());
        assert!(snap.health_pct.is_none());
        assert!(snap.cycle_count.is_none());
        if let Some(eta) = snap.time_to_empty_s {
            assert_eq!(snap.state, BatteryState::Discharging);
            assert!(eta > 0);
        }
    }
}
