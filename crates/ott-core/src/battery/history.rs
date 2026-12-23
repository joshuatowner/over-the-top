//! BA2: 2-hour battery history ring, plug/unplug transitions and the
//! smoothed ETA estimator.
//!
//! E06 §3: "keep `RingBuffer` history for SoC & draw; display smoothed
//! values, never raw jittery `time_to_*`". This module is the self-recorded
//! history the BA3 header / BA4 horizon sparkline consume — zero shell,
//! zero new crates, UI-free (pure `ott-core` data).
//!
//! - **Window:** samples are pruned to a 2 h horizon (`HISTORY_WINDOW_S`)
//!   on every push, with a hard sample cap (`HISTORY_MAX_SAMPLES`) sized
//!   for ≥2 h at the E06 §3 2 s tick; faster ticking shrinks the window
//!   slightly but never memory.
//! - **Plug events:** a transition is any `plugged` flip between
//!   consecutive retained samples; [`BatteryHistory::push`] returns the
//!   event it caused and [`BatteryHistory::plug_events`] lists them all
//!   (BA4 draws the ▲/▼ ticks from these).
//! - **Smoothed ETA:** least-squares SoC slope over the recent drain
//!   window (no Wh capacity needed — percent-per-second is enough), so a
//!   jittery driver or a single noisy sample cannot teleport the ETA.

use std::collections::VecDeque;

use super::{BatterySnapshot, BatteryState};

/// Retained history window: 2 hours (BA4's stepped horizon sparkline).
pub const HISTORY_WINDOW_S: u64 = 7_200;

/// Hard sample cap: ≥2 h at the E06 §3 2 s tick (3 600 samples) with
/// headroom for faster cadences without unbounded growth.
pub const HISTORY_MAX_SAMPLES: usize = 4_096;

/// SoC-slope estimation window for the smoothed ETA (10 min of drain).
pub const ETA_WINDOW_S: u64 = 600;

/// Minimum drain span before the smoothed ETA is trusted (2 min — at the
/// 2 s tick that is 60 samples, enough for a stable least-squares slope).
pub const MIN_ETA_SPAN_S: u64 = 120;

/// Time constant (s) of the EWMA-smoothed live power readout (E06 §2:
/// "smooth with EWMA before display").
pub const POWER_EWMA_TAU_S: f32 = 30.0;

/// One aggregated battery reading in the history ring (BA2).
///
/// `power_w` keeps the 03_battery_r2 sign convention (negative =
/// discharging, positive = charging); `plugged` records whether the packs
/// were on AC at `ts_s`, which is what the plug/unplug tick markers and
/// the ETA gating key off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryHistorySample {
    /// Unix timestamp in whole seconds (caller-provided clock).
    pub ts_s: u64,
    /// State of charge at sample time, 0–100 %.
    pub soc_pct: u8,
    /// Signed power flow in watts; `None` when the packs are at rest.
    pub power_w: Option<f32>,
    /// Whether the packs were on AC at sample time.
    pub plugged: bool,
}

impl BatteryHistorySample {
    /// Convert a live BA1 snapshot into a history sample at `ts_s`.
    ///
    /// `plugged` = on AC: `Charging`/`Full` states are AC by definition;
    /// `Discharging` is not; `Unknown` falls back to the sign of the
    /// reported power (positive ⇒ charging ⇒ plugged), else not plugged.
    pub fn from_snapshot(snap: &BatterySnapshot, ts_s: u64) -> Self {
        let plugged = match snap.state {
            BatteryState::Charging | BatteryState::Full => true,
            BatteryState::Discharging => false,
            BatteryState::Unknown => snap.power_w.is_some_and(|w| w > 0.0),
        };
        Self {
            ts_s,
            soc_pct: snap.soc_pct,
            power_w: snap.power_w,
            plugged,
        }
    }
}

/// A plug/unplug transition between consecutive retained samples (BA2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlugEvent {
    /// AC connected: `plugged` flipped false → true at `ts_s`.
    PluggedIn { ts_s: u64 },
    /// AC removed: `plugged` flipped true → false at `ts_s`.
    Unplugged { ts_s: u64 },
}

/// Transition between two consecutive samples, if the `plugged` flag
/// flipped. The event is timestamped at the *newer* sample.
fn transition(prev: &BatteryHistorySample, next: &BatteryHistorySample) -> Option<PlugEvent> {
    match (prev.plugged, next.plugged) {
        (false, true) => Some(PlugEvent::PluggedIn { ts_s: next.ts_s }),
        (true, false) => Some(PlugEvent::Unplugged { ts_s: next.ts_s }),
        _ => None,
    }
}

/// Time-windowed ring of [`BatteryHistorySample`]s covering ≥2 h (BA2).
///
/// Pushed once per battery tick (E06 §3: 2 s) with the current unix
/// seconds; oldest samples are pruned past [`HISTORY_WINDOW_S`] and the
/// hard [`HISTORY_MAX_SAMPLES`] cap on every push.
#[derive(Debug, Clone)]
pub struct BatteryHistory {
    samples: VecDeque<BatteryHistorySample>,
    max_samples: usize,
}

impl BatteryHistory {
    /// New ring with the default [`HISTORY_MAX_SAMPLES`] cap.
    pub fn new() -> Self {
        Self::with_capacity(HISTORY_MAX_SAMPLES)
    }

    /// New ring with a specific hard sample cap (tests use small rings to
    /// pin the wrap-around/eviction contract).
    pub fn with_capacity(max_samples: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(max_samples),
            max_samples,
        }
    }

    /// Record one sample (timestamped `sample.ts_s`).
    ///
    /// Returns the plug/unplug transition this sample caused against the
    /// previously retained sample, if any. Prunes the 2 h window and the
    /// hard cap afterwards, so the ring stays chronological.
    pub fn push(&mut self, sample: BatteryHistorySample) -> Option<PlugEvent> {
        let event = self
            .samples
            .back()
            .and_then(|prev| transition(prev, &sample));
        self.samples.push_back(sample);
        while self.samples.len() > self.max_samples {
            self.samples.pop_front();
        }
        let cutoff = sample.ts_s.saturating_sub(HISTORY_WINDOW_S);
        while self.samples.front().is_some_and(|s| s.ts_s < cutoff) {
            self.samples.pop_front();
        }
        event
    }

    /// Whether nothing has been recorded yet.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Number of retained samples (≤ window and hard cap).
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Retained samples, oldest → newest (BA4 paints from this).
    pub fn samples(&self) -> &VecDeque<BatteryHistorySample> {
        &self.samples
    }

    /// Most recent sample, if any.
    pub fn last(&self) -> Option<&BatteryHistorySample> {
        self.samples.back()
    }

    /// Whether the packs were on AC at the latest sample.
    pub fn last_plugged(&self) -> Option<bool> {
        self.samples.back().map(|s| s.plugged)
    }

    /// All plug/unplug transitions inside the retained window, oldest →
    /// newest (BA4 draws the ▲ plug-in / ▼ unplug ticks from these).
    pub fn plug_events(&self) -> Vec<PlugEvent> {
        let mut events = Vec::new();
        let mut prev = match self.samples.front() {
            Some(first) => first,
            None => return events,
        };
        for sample in self.samples.iter().skip(1) {
            if let Some(event) = transition(prev, sample) {
                events.push(event);
            }
            prev = sample;
        }
        events
    }

    /// Least-squares d(SoC)/dt in %/s over retained samples matching
    /// `want_plugged` inside [`ETA_WINDOW_S`]; negative = draining.
    /// `None` when fewer than 2 samples, the span is below
    /// [`MIN_ETA_SPAN_S`], or the design matrix is degenerate.
    fn soc_slope_pct_per_s(&self, want_plugged: bool) -> Option<f64> {
        let anchor = self.samples.back()?;
        let cutoff = anchor.ts_s.saturating_sub(ETA_WINDOW_S);
        let pts: Vec<(f64, f64)> = self
            .samples
            .iter()
            .filter(|s| s.plugged == want_plugged && s.ts_s >= cutoff)
            .map(|s| (s.ts_s as f64, s.soc_pct as f64))
            .collect();
        if pts.len() < 2 {
            return None;
        }
        let span_s = pts[pts.len() - 1].0 - pts[0].0;
        if span_s < MIN_ETA_SPAN_S as f64 {
            return None;
        }
        // Center x at the first timestamp: raw unix seconds (~1.7e9) would
        // cancel catastrophically against the ~span² design-matrix scale.
        let x0 = pts[0].0;
        let n = pts.len() as f64;
        let (mut sum_x, mut sum_y, mut sum_xy, mut sum_x2) = (0.0, 0.0, 0.0, 0.0);
        for &(t, y) in &pts {
            let x = t - x0;
            sum_x += x;
            sum_y += y;
            sum_xy += x * y;
            sum_x2 += x * x;
        }
        let denom = n * sum_x2 - sum_x * sum_x;
        if denom.abs() < f64::EPSILON {
            return None;
        }
        Some((n * sum_xy - sum_x * sum_y) / denom)
    }

    /// Smoothed seconds until empty from the recent drain slope
    /// (least-squares over unplugged samples in [`ETA_WINDOW_S`]).
    ///
    /// `None` while on AC, without ≥2 samples, below the
    /// [`MIN_ETA_SPAN_S`] trust span, or when the slope is not draining
    /// (flat/rising SoC on battery — the driver ETA is the fallback).
    pub fn smoothed_time_to_empty_s(&self) -> Option<u32> {
        let last = self.samples.back()?;
        if last.plugged {
            return None;
        }
        let slope = self.soc_slope_pct_per_s(false)?;
        if slope >= 0.0 {
            return None;
        }
        let eta_s = -(last.soc_pct as f64 / slope);
        Some(eta_s.max(0.0) as u32)
    }

    /// Smoothed seconds until full from the recent charge slope
    /// (least-squares over plugged samples in [`ETA_WINDOW_S`]); `None`
    /// while off AC or without a rising slope.
    pub fn smoothed_time_to_full_s(&self) -> Option<u32> {
        let last = self.samples.back()?;
        if !last.plugged {
            return None;
        }
        let slope = self.soc_slope_pct_per_s(true)?;
        if slope <= 0.0 {
            return None;
        }
        let eta_s = (100.0 - last.soc_pct as f64) / slope;
        Some(eta_s.max(0.0) as u32)
    }

    /// EWMA-smoothed live power in watts (E06 §2), sign per the r2
    /// convention (negative = discharging). `None` when no retained
    /// sample carries power. Samples without a power reading are skipped
    /// (they neither advance nor reset the estimate).
    pub fn smoothed_power_w(&self) -> Option<f32> {
        let mut ema: Option<f32> = None;
        let mut prev_ts: Option<u64> = None;
        for sample in &self.samples {
            let Some(power) = sample.power_w else {
                continue;
            };
            match (ema, prev_ts) {
                (Some(current), Some(prev_ts)) => {
                    let dt = sample.ts_s.saturating_sub(prev_ts) as f32;
                    if dt > 0.0 {
                        let alpha = dt / (dt + POWER_EWMA_TAU_S);
                        ema = Some(current + alpha * (power - current));
                    }
                }
                _ => ema = Some(power),
            }
            prev_ts = Some(sample.ts_s);
        }
        ema
    }
}

impl Default for BatteryHistory {
    fn default() -> Self {
        Self::new()
    }
}
