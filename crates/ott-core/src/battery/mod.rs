//! BA1: zero-dep system battery telemetry via Linux `/sys/class/power_supply`.
//!
//! Contract per `03_battery/FEASIBILITY.md` (E06) and the `03_battery_r2`
//! reference renders:
//!
//! - **Zero shell, zero new crates:** plain `std::fs` reads of sysfs text
//!   files — no `battery` crate (unmaintained), no upower/D-Bus, no
//!   subprocess.
//! - **System power only:** supplies whose kernel `type` is `Mains`/`USB`/
//!   `Wireless` (UPS/adapters/charging pads) are excluded, plus
//!   adapter-ish name prefixes as a second layer; Bluetooth peripheral
//!   cells ride the HID/Battery-Service channel and never appear under
//!   `power_supply`, so they are excluded by construction (no false "your
//!   mouse is at 12%" next to the laptop battery).
//! - **Hard `None` on desktops:** no internal battery supply → no snapshot
//!   → the widget occupies zero space (E06 §4 auto-hide; BA5 wires this
//!   into the var_c layout with a 0px reserved gap).
//! - **Non-Linux:** CG4 added the native collectors —
//!   [`win32::Win32BatteryProvider`] (`GetSystemPowerStatus`) and
//!   [`macos::MacOsBatteryProvider`] (`IOPowerSources`), both
//!   synthesized onto the same `RawPack`/`aggregate()` path.
//!   [`SysfsBatteryProvider`] itself stays a hard `None` off-Linux (and
//!   is the fallback on platforms without a collector).
//! - **Sign convention (03_battery_r2):** [`BatterySnapshot::power_w`] is
//!   negative while discharging, positive while charging (`46% DIS
//!   -14.2 W`, `78% CHG +34.0 W`).
//! - **Multi-battery aggregation (E06 §2):** SoC = Σnow/Σfull across
//!   packs (ThinkPad slice batteries, hybrids); ETAs take the pack that
//!   empties first / fills last.

mod history;
// CG4 collectors: compiled everywhere (the pure mappings are
// fixture-tested on every OS, the `sysfs.rs` PK4 pattern); their FFI +
// provider impls are target-gated inside the files.
mod macos;
mod mock;
mod sysfs;
mod win32;

pub use history::{
    BatteryHistory, BatteryHistorySample, PlugEvent, ETA_WINDOW_S, HISTORY_MAX_SAMPLES,
    HISTORY_WINDOW_S, MIN_ETA_SPAN_S, POWER_EWMA_TAU_S,
};
pub use mock::MockBatteryProvider;
pub use sysfs::SysfsBatteryProvider;

// CG4: the platform's system battery source. Every collector synthesizes
// onto the shared `RawPack`/`aggregate()` path, so swapping the provider
// changes nothing downstream (zero UI changes). Platforms without a
// collector keep the sysfs stub's hard `None` (desktop auto-hide).
#[cfg(target_os = "macos")]
pub(crate) use macos::MacOsBatteryProvider as SystemBatteryProvider;
#[cfg(target_os = "linux")]
pub(crate) use sysfs::SysfsBatteryProvider as SystemBatteryProvider;
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(crate) use sysfs::SysfsBatteryProvider as SystemBatteryProvider;
#[cfg(target_os = "windows")]
pub(crate) use win32::Win32BatteryProvider as SystemBatteryProvider;

/// SoC below which the `#c40606` LOW annunciator fires (BA3/BA4; the
/// 03_battery_r2 low-state contract — `12% LOW -18.5W` renders red).
pub const LOW_SOC_PCT: u8 = 15;

/// Aggregated charge state of the system battery across packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryState {
    /// On AC with packs accepting charge (sysfs `status: Charging`).
    Charging,
    /// On battery with packs supplying power (`status: Discharging`).
    Discharging,
    /// On AC at rest (`Full` / `Not charging` / `Not discharging`).
    Full,
    /// The driver reports no usable status.
    Unknown,
}

/// One aggregated system-battery reading (BA1) for the battery widget.
///
/// Multi-battery packs collapse into this single view (E06 §2). Every
/// field degrades to `None` when the driver exposes no source — the
/// widget hides the row rather than rendering a blank — and a supply
/// with no readable SoC anywhere yields no snapshot at all (E06 §3
/// failure posture: read error → `None` → widget hides, never a crash).
#[derive(Debug, Clone, PartialEq)]
pub struct BatterySnapshot {
    /// State of charge, 0–100 %, aggregated across packs.
    pub soc_pct: u8,
    /// Instantaneous power flow in watts, signed per the 03_battery_r2
    /// convention: **negative = discharging, positive = charging**;
    /// `None` when the packs are at rest (Full/Unknown) or the driver
    /// exposes no current/voltage/power source.
    pub power_w: Option<f32>,
    /// Aggregated charge state across packs.
    pub state: BatteryState,
    /// Seconds until empty (the pack that empties first); `None` unless
    /// [`BatteryState::Discharging`] and the driver reports a positive
    /// `time_to_empty_now`. BA2 smooths the instantaneous value.
    pub time_to_empty_s: Option<u32>,
    /// Seconds until full (the pack that fills last); `None` unless
    /// [`BatteryState::Charging`] and the driver reports a positive
    /// `time_to_full_now`.
    pub time_to_full_s: Option<u32>,
    /// Health = full-charge / design capacity, 0–100 %; `None` when no
    /// pack exposes a design capacity (row hidden).
    pub health_pct: Option<u8>,
    /// Cycle count (max reported across packs); `None` when no pack
    /// exposes `cycle_count`.
    pub cycle_count: Option<u32>,
}

/// Source of system-battery telemetry.
///
/// Implementations must be cheap enough for the 2 s snapshot tick (a
/// `/sys/class/power_supply` readdir plus a handful of small text reads);
/// blocking work belongs on the caller's thread. The default is no
/// battery — the desktop auto-hide seam (E06 §4).
pub trait BatteryProvider: Send {
    /// Fresh aggregated battery snapshot; `None` = no internal battery
    /// detected (desktop / UPS-only / non-Linux / unreadable) → the
    /// battery widget collapses with zero reserved space.
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        None
    }
}

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod macos_tests;
#[cfg(test)]
mod sysfs_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod win32_tests;
