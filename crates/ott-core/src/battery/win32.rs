//! Windows battery via `GetSystemPowerStatus` (CG4, `XPLAT_COLLECTORS.md`
//! §2): one unprivileged kernel32 call, mapped onto a synthesized
//! [`RawPack`] so the existing `aggregate()` path and the whole widget
//! contract stay untouched.
//!
//! The struct/mapping below are pure std code and compile on every OS
//! (fixture-tested by `win32_tests` everywhere); only the FFI declaration
//! and the provider impl are `cfg(target_os = "windows")`.
//!
//! Fields Win32 does not expose degrade per the per-field contract:
//! power W, health and cycle count have no `SYSTEM_POWER_STATUS` source
//! and stay `None` (richer `IOCTL_BATTERY_QUERY_*` / WMI paths are
//! future work, CG3 §2).

// Off-Windows the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

#[cfg(target_os = "windows")]
use super::sysfs::aggregate;
use super::sysfs::RawPack;
#[cfg(target_os = "windows")]
use super::{BatteryProvider, BatterySnapshot};

/// `SYSTEM_POWER_STATUS` (winnt.h) — the `GetSystemPowerStatus` out
/// param. Field semantics pinned against MSDN (stable since Win2000):
///
/// - `ACLineStatus`: 0 = battery, 1 = AC, 255 = unknown.
/// - `BatteryFlag`: bit 1 = high, 2 = low, 4 = critical, 8 = charging,
///   128 = no system battery, 255 = unknown.
/// - `BatteryLifePercent`: 0–100, 255 = unknown.
/// - `BatteryLifeTime` / `BatteryFullLifeTime`: seconds, `0xFFFFFFFF`
///   (−1) = unknown.
#[repr(C)]
pub(super) struct SystemPowerStatus {
    pub ac_line_status: u8,
    pub battery_flag: u8,
    pub battery_life_percent: u8,
    pub battery_life_time: u32,
    pub battery_full_life_time: u32,
}

/// Battery provider backed by `GetSystemPowerStatus` (CG4).
///
/// Zero shell, zero new crates. Desktops / VMs without a battery report
/// `BatteryFlag` 128/255 → hard `None` (the E06 §4 auto-hide seam).
pub struct Win32BatteryProvider;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    /// Nonzero on success; the out param holds the status.
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
}

#[cfg(target_os = "windows")]
impl BatteryProvider for Win32BatteryProvider {
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        let mut status = SystemPowerStatus {
            ac_line_status: 0,
            battery_flag: 0,
            battery_life_percent: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        let ok = unsafe { GetSystemPowerStatus(&mut status) != 0 };
        // API failure or no system battery → hard `None` (auto-hide).
        let pack = ok.then(|| pack_from_power_status(&status)).flatten()?;
        aggregate(&[pack])
    }
}

/// Map one `SYSTEM_POWER_STATUS` into a [`RawPack`] (pure — fixture
/// tested everywhere). `None` when the machine has no system battery or
/// the flag is unknown (desktop / VM auto-hide).
///
/// Status priority: the charging bit wins; else the AC line decides
/// (battery → Discharging, AC → Full); an unknown AC line without the
/// charging bit stays [`BatteryState::Unknown`](super::BatteryState::Unknown).
/// ETAs are seconds straight from the two lifetime fields (`0xFFFFFFFF`
/// = unknown → `None`); `aggregate()` gates them on the state.
pub(super) fn pack_from_power_status(status: &SystemPowerStatus) -> Option<RawPack> {
    const NO_SYSTEM_BATTERY: u8 = 128;
    const FLAG_UNKNOWN: u8 = 255;
    const CHARGING_BIT: u8 = 8;

    if status.battery_flag & NO_SYSTEM_BATTERY != 0 || status.battery_flag == FLAG_UNKNOWN {
        return None;
    }
    let status_text = if status.battery_flag & CHARGING_BIT != 0 {
        "Charging"
    } else {
        match status.ac_line_status {
            0 => "Discharging",
            1 => "Full",
            _ => "Unknown",
        }
    };
    Some(RawPack {
        status: status_text.to_owned(),
        capacity: (status.battery_life_percent <= 100)
            .then_some(status.battery_life_percent as u32),
        time_to_empty_now: positive_seconds(status.battery_life_time),
        time_to_full_now: positive_seconds(status.battery_full_life_time),
        ..RawPack::default()
    })
}

/// Win32 lifetime seconds → sysfs-style positive-seconds option
/// (`0xFFFFFFFF` = "still calculating" → `None`; 0 is dropped later by
/// `aggregate()`'s positive-ETA filter).
fn positive_seconds(value: u32) -> Option<u32> {
    (value != u32::MAX).then_some(value)
}
