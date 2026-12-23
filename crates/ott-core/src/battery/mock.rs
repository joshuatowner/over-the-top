//! BA1 deterministic mock battery states (E06 §6 + the `03_battery_r2`
//! chip values): charging 78 % / `+34.0 W`, discharging 46 % / `−14.2 W`
//! with `ETA 3h 05m`, low 12 % / `−18.5 W`, plus the desktop auto-hide
//! `None` seam. Byte-stable — reading never advances any frame counter.

use super::{BatteryProvider, BatterySnapshot, BatteryState};

/// Mock health/cycle constants shared by every state (E06 §6 / r2 chip
/// row: `HEALTH 94%`, 212 cycles).
const MOCK_HEALTH_PCT: u8 = 94;
const MOCK_CYCLE_COUNT: u32 = 212;

/// Deterministic [`BatteryProvider`] handing out one fixed snapshot —
/// tests, `--demo` and the BA3–BA5 widget work all render the same three
/// reference states.
#[derive(Debug, Clone)]
pub struct MockBatteryProvider {
    snapshot: Option<BatterySnapshot>,
}

impl MockBatteryProvider {
    /// Charging seam: 78 % SoC, `+34.0 W` (r2 chip), 1h 42m to full
    /// (E06 §6), health 94 %, 212 cycles.
    pub fn charging() -> Self {
        Self::fixed(BatterySnapshot {
            soc_pct: 78,
            power_w: Some(34.0),
            state: BatteryState::Charging,
            time_to_empty_s: None,
            time_to_full_s: Some(6_120), // 1h 42m (E06 §6)
            health_pct: Some(MOCK_HEALTH_PCT),
            cycle_count: Some(MOCK_CYCLE_COUNT),
        })
    }

    /// Discharging seam: 46 % SoC, `−14.2 W` + `ETA 3h 05m` (r2 header),
    /// health 94 %, 212 cycles.
    pub fn discharging() -> Self {
        Self::fixed(BatterySnapshot {
            soc_pct: 46,
            power_w: Some(-14.2),
            state: BatteryState::Discharging,
            time_to_empty_s: Some(11_100), // 3h 05m (r2)
            time_to_full_s: None,
            health_pct: Some(MOCK_HEALTH_PCT),
            cycle_count: Some(MOCK_CYCLE_COUNT),
        })
    }

    /// Low-battery seam: 12 % SoC, `−18.5 W` (r2 red chip), 38m remaining
    /// (E06 §6); BA3/BA4 fire the `#c40606` LOW annunciator below
    /// [`super::LOW_SOC_PCT`].
    pub fn low() -> Self {
        Self::fixed(BatterySnapshot {
            soc_pct: 12,
            power_w: Some(-18.5),
            state: BatteryState::Discharging,
            time_to_empty_s: Some(2_280), // 38m (E06 §6)
            time_to_full_s: None,
            health_pct: Some(MOCK_HEALTH_PCT),
            cycle_count: Some(MOCK_CYCLE_COUNT),
        })
    }

    /// Desktop seam: no battery → hard `None` (E06 §4 auto-hide; BA5
    /// collapses the panel with a 0px reserved gap).
    pub fn desktop() -> Self {
        Self { snapshot: None }
    }

    /// Escape hatch for arbitrary fixed states (BA2 history / BA4 painter
    /// tests build their own edge cases).
    pub fn fixed(snapshot: BatterySnapshot) -> Self {
        Self {
            snapshot: Some(snapshot),
        }
    }
}

impl BatteryProvider for MockBatteryProvider {
    fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        self.snapshot.clone()
    }
}
