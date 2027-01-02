//! DF1: the DIAG 5-ping burst lane — the honest jitter + loss upgrade over
//! the single-shot ICMP readings (v01310 final polish).
//!
//! One lane (the gateway or the internet target) sends [`BURST_PINGS`]
//! pings spaced [`BURST_SPACING`] apart, each bounded by [`BURST_TIMEOUT`]:
//! a healthy target rides the spacing cadence (~0.33 s), a fully-silent one
//! costs `BURST_PINGS * BURST_TIMEOUT` (0.5 s) — the sweep stays bounded on
//! both sides: never a hang, never a fabricated sample.
//!
//! From the burst: the representative (mean) RTT, the jitter — the mean
//! absolute difference between *consecutive successful* samples
//! ([`compute_jitter_ms`], `None` below two replies) — and the loss
//! percentage ([`compute_loss_pct`]). Iron rule 2 holds: zero replies is
//! [`BurstReading::NoReply`], never `0 ms`; a socket that cannot open is
//! the capability state, never a measurement (UN1).

use std::time::{Duration, Instant};

use crate::probes::{PingProbe, PingResult};

/// Pings per burst lane (the sample base for jitter + loss).
pub const BURST_PINGS: usize = 5;
/// Cadence between consecutive burst pings (~80 ms — the slot bound).
pub const BURST_SPACING: Duration = Duration::from_millis(80);
/// Per-probe reply window: every ping stays inside its slot, so a silent
/// target bounds the lane at `BURST_PINGS * BURST_TIMEOUT` (0.5 s).
pub const BURST_TIMEOUT: Duration = Duration::from_millis(100);

/// One completed burst's honest reading for a single lane.
#[derive(Debug, Clone, PartialEq)]
pub enum BurstReading {
    /// At least one reply: the representative (mean) RTT in ms, the
    /// jitter in ms (`None` when fewer than two replies — a single sample
    /// has no consecutive delta), and the loss percentage (0.0 when every
    /// ping answered).
    Measured {
        /// The mean of the successful samples, in milliseconds.
        rtt_ms: f32,
        /// [`compute_jitter_ms`] of the successful samples.
        jitter_ms: Option<f32>,
        /// [`compute_loss_pct`] of the burst — 0.0..=100.0.
        loss_pct: f32,
    },
    /// Every ping in the burst stayed silent — the honest `NO REPLY`
    /// state, never `0 ms` (NP2 iron rule 2).
    NoReply,
    /// ICMP cannot run on this host at all — a capability state, never a
    /// measurement (UN1; the UI renders the dim `ICMP UNAVAILABLE` chip).
    Unavailable { reason: String },
}

/// The jitter of one sample series: the mean absolute difference between
/// consecutive successful samples, `sum(|r[i] - r[i-1]|) / (n - 1)`.
/// `None` below two samples — a single reading has no consecutive delta
/// (never a fabricated `0.0`).
pub fn compute_jitter_ms(samples: &[f64]) -> Option<f32> {
    if samples.len() < 2 {
        return None;
    }
    let total: f64 = samples.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
    Some((total / (samples.len() - 1) as f64) as f32)
}

/// The loss percentage of one burst: `((sent - received) / sent) * 100.0`.
/// `None` only for a zero-size burst (never divides by zero); a fully
/// silent burst is an honest `100.0`.
pub fn compute_loss_pct(sent: usize, received: usize) -> Option<f32> {
    if sent == 0 {
        return None;
    }
    Some((sent - received.min(sent)) as f32 / sent as f32 * 100.0)
}

/// Fold one burst's raw probe results into the honest lane reading. Pure
/// — the pacing lives in [`ping_burst`], the semantics here.
pub fn burst_from_results(results: &[PingResult]) -> BurstReading {
    let sent = results.len();
    let mut samples: Vec<f64> = Vec::with_capacity(sent);
    let mut unavailable: Option<&str> = None;
    for result in results {
        match result {
            PingResult::Ok { latency_ms } => samples.push(*latency_ms),
            PingResult::Unavailable { reason } => {
                if unavailable.is_none() {
                    unavailable = Some(reason.as_str());
                }
            }
            PingResult::Err(_) => {}
        }
    }
    let received = samples.len();
    if received == 0 {
        // A capability failure dominates: a socket that cannot open is not
        // a loss measurement. Otherwise the target simply never answered.
        return match unavailable {
            Some(reason) => BurstReading::Unavailable {
                reason: reason.to_owned(),
            },
            None => BurstReading::NoReply,
        };
    }
    let rtt_ms = samples.iter().sum::<f64>() / received as f64;
    BurstReading::Measured {
        rtt_ms: rtt_ms as f32,
        jitter_ms: compute_jitter_ms(&samples),
        loss_pct: compute_loss_pct(sent, received).unwrap_or(0.0),
    }
}

/// Run one 5-ping burst against `target` through `probe` and fold the
/// results into the honest lane reading. The sends ride the
/// [`BURST_SPACING`] cadence (each ping bounded by [`BURST_TIMEOUT`]), so
/// the lane stays bounded on both sides: a healthy target finishes in
/// ~0.33 s, a fully silent one in ~0.5 s — never a hang, never a mock.
pub fn ping_burst(probe: &mut dyn PingProbe, target: &str) -> BurstReading {
    let started = Instant::now();
    let mut results = Vec::with_capacity(BURST_PINGS);
    for i in 0..BURST_PINGS {
        // Pace the sends on the slot cadence: a ping that answered early
        // waits out its slot; one that overruns it sends on the next slot.
        let slot = BURST_SPACING.saturating_mul(i as u32);
        if let Some(wait) = slot.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        results.push(probe.ping_with_timeout(target, BURST_TIMEOUT));
    }
    burst_from_results(&results)
}
