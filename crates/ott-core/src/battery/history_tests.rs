//! BA2 contract tests: the 2 h history ring (window + hard cap), plug/unplug
//! transition detection and the smoothed ETA / EWMA-power estimators.

use super::{
    BatteryHistory, BatteryHistorySample, PlugEvent, ETA_WINDOW_S, HISTORY_WINDOW_S, MIN_ETA_SPAN_S,
};
use crate::battery::{BatteryProvider, BatterySnapshot, BatteryState, MockBatteryProvider};

/// Realistic unix-seconds base so cutoff arithmetic mirrors production.
const T0: u64 = 1_700_000_000;

fn sample(ts_s: u64, soc_pct: u8, power_w: Option<f32>, plugged: bool) -> BatteryHistorySample {
    BatteryHistorySample {
        ts_s,
        soc_pct,
        power_w,
        plugged,
    }
}

/// An empty ring is inert: no samples, no events, no ETAs, no power.
#[test]
fn empty_ring_contract() {
    let h = BatteryHistory::new();
    assert!(h.is_empty());
    assert_eq!(h.len(), 0);
    assert!(h.last().is_none());
    assert_eq!(h.last_plugged(), None);
    assert!(h.plug_events().is_empty());
    assert!(h.smoothed_time_to_empty_s().is_none());
    assert!(h.smoothed_time_to_full_s().is_none());
    assert!(h.smoothed_power_w().is_none());
    assert!(h.samples().is_empty());
}

/// `from_snapshot` maps BA1 states onto `plugged` (E06 §2 semantics) and
/// carries the r2 mock values through byte-stable.
#[test]
fn from_snapshot_plugged_derivation() {
    let charging = MockBatteryProvider::charging()
        .sample_battery()
        .expect("charging");
    let s = BatteryHistorySample::from_snapshot(&charging, T0);
    assert!(s.plugged, "Charging is on AC");
    assert_eq!((s.ts_s, s.soc_pct, s.power_w), (T0, 78, Some(34.0)));

    let discharging = MockBatteryProvider::discharging()
        .sample_battery()
        .expect("discharging");
    let s = BatteryHistorySample::from_snapshot(&discharging, T0);
    assert!(!s.plugged, "Discharging is off AC");
    assert_eq!((s.soc_pct, s.power_w), (46, Some(-14.2)));

    let unknown = |power_w: Option<f32>| BatterySnapshot {
        soc_pct: 50,
        power_w,
        state: BatteryState::Unknown,
        time_to_empty_s: None,
        time_to_full_s: None,
        health_pct: None,
        cycle_count: None,
    };
    assert!(BatteryHistorySample::from_snapshot(&unknown(Some(10.0)), T0).plugged);
    assert!(!BatteryHistorySample::from_snapshot(&unknown(Some(-5.0)), T0).plugged);
    assert!(!BatteryHistorySample::from_snapshot(&unknown(None), T0).plugged);
}

/// The ring retains the full 2 h window at the E06 §3 2 s tick: 3 601
/// samples spanning exactly [`HISTORY_WINDOW_S`] all survive; one sample
/// past the horizon evicts the oldest.
#[test]
fn ring_covers_two_hours_at_two_second_tick() {
    let mut h = BatteryHistory::new();
    for i in 0..3_700u64 {
        h.push(sample(T0 + 2 * i, 50, Some(-14.2), false));
    }
    // cutoff = T0 + 7398 − 7200 = T0 + 198 → samples i ≥ 99 retained.
    assert_eq!(h.len(), 3_601);
    let front = h.samples().front().expect("front");
    let back = h.samples().back().expect("back");
    assert_eq!(front.ts_s, T0 + 198);
    assert_eq!(back.ts_s, T0 + 7_398);
    assert_eq!(back.ts_s - front.ts_s, HISTORY_WINDOW_S);
}

/// The hard sample cap evicts oldest-first even inside the time window.
#[test]
fn hard_cap_evicts_oldest() {
    let mut h = BatteryHistory::with_capacity(4);
    for i in 0..10u64 {
        h.push(sample(T0 + 2 * i, 50, None, false));
    }
    assert_eq!(h.len(), 4);
    assert_eq!(h.samples().front().expect("front").ts_s, T0 + 12);
    assert_eq!(h.samples().back().expect("back").ts_s, T0 + 18);
}

/// Plug/unplug transitions: `push` returns the event it caused; the first
/// sample of a ring is a baseline (no event); same-state pushes are silent.
#[test]
fn plug_transitions_returned_on_push() {
    let mut h = BatteryHistory::new();
    assert_eq!(
        h.push(sample(T0, 80, None, false)),
        None,
        "baseline, no event"
    );
    assert_eq!(h.push(sample(T0 + 2, 79, None, false)), None);
    assert_eq!(
        h.push(sample(T0 + 4, 79, Some(34.0), true)),
        Some(PlugEvent::PluggedIn { ts_s: T0 + 4 })
    );
    assert_eq!(
        h.push(sample(T0 + 6, 79, None, false)),
        Some(PlugEvent::Unplugged { ts_s: T0 + 6 })
    );
    assert_eq!(
        h.plug_events(),
        vec![
            PlugEvent::PluggedIn { ts_s: T0 + 4 },
            PlugEvent::Unplugged { ts_s: T0 + 6 },
        ]
    );
    assert_eq!(h.last_plugged(), Some(false));
}

/// Transitions older than the 2 h window fall out of `plug_events()` —
/// the BA4 tick list is scoped to the retained horizon.
#[test]
fn plug_events_scoped_to_retained_window() {
    let mut h = BatteryHistory::new();
    let mut plug_in_event = None;
    for i in 0..81u64 {
        let ts = T0 + 100 * i;
        let plugged = matches!(i, 1..=74);
        let event = h.push(sample(ts, 50, None, plugged));
        if i == 1 {
            plug_in_event = event;
        }
        if i == 75 {
            assert_eq!(event, Some(PlugEvent::Unplugged { ts_s: T0 + 7_500 }));
        }
        assert!(event.is_none() || i == 1 || i == 75);
    }
    // The plug-in at T0+100 was reported live but is now outside the
    // window (cutoff T0+800) — only the unplug at T0+7500 remains.
    assert_eq!(plug_in_event, Some(PlugEvent::PluggedIn { ts_s: T0 + 100 }));
    assert_eq!(
        h.plug_events(),
        vec![PlugEvent::Unplugged { ts_s: T0 + 7_500 }]
    );
    assert_eq!(h.last_plugged(), Some(false));
}

/// No ETA without a trusted drain span: empty ring, a single sample, or a
/// sub-[`MIN_ETA_SPAN_S`] history all yield `None`.
#[test]
fn smoothed_eta_requires_trusted_span() {
    let h = BatteryHistory::new();
    assert!(h.smoothed_time_to_empty_s().is_none());

    let mut single = BatteryHistory::new();
    single.push(sample(T0, 46, Some(-14.2), false));
    assert!(single.smoothed_time_to_empty_s().is_none());

    let mut short = BatteryHistory::new();
    for i in 0..31u64 {
        // 60 s span < the 120 s trust threshold.
        short.push(sample(T0 + 2 * i, 46, Some(-14.2), false));
    }
    assert!(short.smoothed_time_to_empty_s().is_none());
    assert!(short.smoothed_time_to_full_s().is_none());
}

/// Linear 1 %/min drain from 56 % → 46 % over 10 min: the least-squares
/// slope recovers ETA ≈ 46 % / (1 %/min) = 2 760 s despite u8 quantization.
#[test]
fn smoothed_time_to_empty_linear_drain() {
    let mut h = BatteryHistory::new();
    for i in 0..=300u64 {
        let soc = (56.0 - 10.0 * i as f64 / 300.0).round() as u8;
        h.push(sample(T0 + 2 * i, soc, Some(-14.2), false));
    }
    let eta = h.smoothed_time_to_empty_s().expect("draining");
    assert!(
        (eta as i64 - 2_760).abs() <= 120,
        "eta {eta}s ≈ 3h05m-class 46m"
    );
    // Charge-side estimator stays gated while off AC.
    assert!(h.smoothed_time_to_full_s().is_none());
}

/// Charging 46 % → 56 % over 10 min: time-to-full ≈ 44 % / (1 %/min) =
/// 2 640 s, and time-to-empty stays `None` while on AC.
#[test]
fn smoothed_time_to_full_linear_charge() {
    let mut h = BatteryHistory::new();
    for i in 0..=300u64 {
        let soc = (46.0 + 10.0 * i as f64 / 300.0).round() as u8;
        h.push(sample(T0 + 2 * i, soc, Some(34.0), true));
    }
    let eta = h.smoothed_time_to_full_s().expect("charging");
    assert!((eta as i64 - 2_640).abs() <= 120, "eta_full {eta}s ≈ 44m");
    assert!(h.smoothed_time_to_empty_s().is_none());
}

/// A flat (or rising) SoC on battery yields no empty-ETA — the driver's
/// instantaneous value is the fallback, never a divide-by-zero fiction.
#[test]
fn smoothed_eta_gated_without_drain_slope() {
    let mut flat = BatteryHistory::new();
    for i in 0..=300u64 {
        flat.push(sample(T0 + 2 * i, 46, None, false));
    }
    assert!(flat.smoothed_time_to_empty_s().is_none());

    let mut rising = BatteryHistory::new();
    for i in 0..=300u64 {
        // Gauge correction upward while off AC: slope > 0 → gated.
        let soc = 46 + (i / 60) as u8;
        rising.push(sample(T0 + 2 * i, soc, None, false));
    }
    assert!(rising.smoothed_time_to_empty_s().is_none());
}

/// Jittery gauge readings (±0.9 % square wave) still land within a few
/// percent of the clean-drain ETA — the estimator smooths, it does not
/// track the raw sample (E06 §3).
#[test]
fn smoothed_eta_robust_to_gauge_jitter() {
    let mut h = BatteryHistory::new();
    for i in 0..=300u64 {
        let jitter = match i % 3 {
            0 => 0.9,
            1 => -0.9,
            _ => 0.0,
        };
        let soc = (56.0 - 10.0 * i as f64 / 300.0 + jitter)
            .round()
            .clamp(0.0, 100.0) as u8;
        h.push(sample(T0 + 2 * i, soc, Some(-14.2), false));
    }
    let eta = h.smoothed_time_to_empty_s().expect("draining");
    assert!(
        (eta as i64 - 2_760).abs() <= 250,
        "noisy eta {eta}s must stay near the clean 2 760 s"
    );
}

/// EWMA power: constant input is exact, `None` samples neither seed nor
/// reset the estimate, and a step converges within ~10 time constants.
#[test]
fn smoothed_power_ewma_contract() {
    let mut constant = BatteryHistory::new();
    for i in 0..100u64 {
        constant.push(sample(T0 + 2 * i, 46, Some(-14.2), false));
    }
    assert_eq!(constant.smoothed_power_w(), Some(-14.2));

    let mut seeded_late = BatteryHistory::new();
    for i in 0..10u64 {
        seeded_late.push(sample(T0 + 2 * i, 46, None, false));
    }
    for i in 10..110u64 {
        seeded_late.push(sample(T0 + 2 * i, 46, Some(-14.2), false));
    }
    assert_eq!(seeded_late.smoothed_power_w(), Some(-14.2));

    let mut step = BatteryHistory::new();
    for i in 0..300u64 {
        step.push(sample(T0 + 2 * i, 46, Some(0.0), false));
    }
    for i in 300..600u64 {
        step.push(sample(T0 + 2 * i, 46, Some(-14.2), false));
    }
    let smoothed = step.smoothed_power_w().expect("power");
    assert!(
        (smoothed + 14.2).abs() < 0.01,
        "step converges to −14.2 W, got {smoothed}"
    );

    let mut charging = BatteryHistory::new();
    for i in 0..50u64 {
        charging.push(sample(T0 + 2 * i, 78, Some(34.0), true));
    }
    assert_eq!(charging.smoothed_power_w(), Some(34.0), "sign preserved");

    let mut no_power = BatteryHistory::new();
    for i in 0..50u64 {
        no_power.push(sample(T0 + 2 * i, 46, None, false));
    }
    assert!(no_power.smoothed_power_w().is_none());
}

/// Sanity: the ETA window never reaches past the ring's own anchor and
/// the trust span constant stays inside the window (guard rail for the
/// estimator contract).
#[test]
fn eta_constants_are_consistent() {
    const {
        assert!(MIN_ETA_SPAN_S < ETA_WINDOW_S);
        assert!(ETA_WINDOW_S <= HISTORY_WINDOW_S);
    }
}
