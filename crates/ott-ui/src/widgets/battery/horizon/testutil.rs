//! Shared BA4 horizon test helpers (the `widgets::testutil` split-out
//! pattern: keeps the painter test modules lean and the fixtures in one
//! place).

use eframe::egui::{self, Pos2, Rect, Vec2};
use ott_core::{
    BatteryHistory, BatteryHistorySample, BatteryProvider, BatterySnapshot, BatteryState,
    MockBatteryProvider,
};

use super::HORIZON_BAND_H;

/// Realistic unix clock base: the window math never saturates here (the
/// small-timestamp edge belongs to `saturating_sub` itself, not the horizon).
pub const T0: u64 = 1_700_000_000;

/// One of the three deterministic r2 mock states (BA1).
pub fn mock(provider: MockBatteryProvider) -> BatterySnapshot {
    let mut provider = provider;
    provider.sample_battery().expect("mock seam")
}

pub fn discharging() -> BatterySnapshot {
    mock(MockBatteryProvider::discharging())
}
pub fn charging() -> BatterySnapshot {
    mock(MockBatteryProvider::charging())
}
pub fn low() -> BatterySnapshot {
    mock(MockBatteryProvider::low())
}

/// Full-at-rest snapshot (QW2b): 100% SoC on AC with **no power source**
/// (the r2 `Full` convention — `power_w: None`), the blank-void state.
pub fn full() -> BatterySnapshot {
    mock(MockBatteryProvider::fixed(BatterySnapshot {
        soc_pct: 100,
        power_w: None,
        state: BatteryState::Full,
        time_to_empty_s: None,
        time_to_full_s: None,
        health_pct: Some(94),
        cycle_count: Some(212),
    }))
}

/// A context with the HUD fonts installed (the galley-measure contract).
pub fn test_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

pub fn band_rect(width: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(width, HORIZON_BAND_H))
}

pub fn sample(
    ts_off: u64,
    soc_pct: u8,
    power_w: Option<f32>,
    plugged: bool,
) -> BatteryHistorySample {
    BatteryHistorySample {
        ts_s: T0 + ts_off,
        soc_pct,
        power_w,
        plugged,
    }
}

/// Dense discharge series (24s tick over the full window, constant 46% SoC:
/// the flat SoC keeps the smoothed ETA untrusted so the marker falls back to
/// the raw driver value — the r2 `EMPTY IN 3h 05m` contract).
pub fn discharging_history() -> BatteryHistory {
    let mut history = BatteryHistory::new();
    for i in 0..300 {
        history.push(sample(i * 24, 46, Some(-14.0), false));
    }
    history
}

/// Dense charge series (the unified ink ramp's charge episode — the plug
/// tick carries the direction story).
pub fn charging_history() -> BatteryHistory {
    let mut history = BatteryHistory::new();
    for i in 0..300 {
        history.push(sample(i * 24, 78, Some(30.0), true));
    }
    history
}

/// Dense low series: every sample below 15% SoC — the history stays
/// monochrome; the marker carries the red (BAT-1).
pub fn low_history() -> BatteryHistory {
    let mut history = BatteryHistory::new();
    for i in 0..300 {
        history.push(sample(i * 24, 12, Some(-18.5), false));
    }
    history
}

/// Dense at-rest series over the full 2h window (QW2b): 301 samples at 24s
/// ticks, every one `power_w: None` (a `Full` pack at rest) — the coverage
/// spans exactly [`ott_core::HISTORY_WINDOW_S`], so the rest caption carries
/// no coverage suffix.
pub fn rest_history() -> BatteryHistory {
    let mut history = BatteryHistory::new();
    for i in 0..301 {
        history.push(sample(i * 24, 100, None, true));
    }
    history
}

/// One plug/unplug episode: discharge → plug in → charge → unplug.
pub fn mixed_history() -> BatteryHistory {
    let mut history = BatteryHistory::new();
    for i in 0..10 {
        history.push(sample(i * 30, 50, Some(-14.0), false));
    }
    for i in 0..10 {
        history.push(sample(300 + i * 30, 55, Some(30.0), true));
    }
    for i in 0..10 {
        history.push(sample(600 + i * 30, 45, Some(-14.0), false));
    }
    history
}
