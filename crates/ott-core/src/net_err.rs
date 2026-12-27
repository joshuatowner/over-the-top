//! SA4: `/proc/net/dev` errors + drops per second — the network prior
//! art of Glances' `errors_in_*`/`errors_out_*` ladder (1/5/20 per sec),
//! re-expressed as OTT's single global metric.
//!
//! sysinfo's `NetworkData` exposes per-refresh error deltas but **no
//! drops accessor**, so drops need this direct table read (the same
//! zero-shell, zero-new-crate discipline as `disk_io/procfs.rs`). The
//! table is world-readable; parsing is pure `&str` code (fixture-tested
//! anywhere), only the live reader is `cfg(target_os = "linux")`.
//!
//! **Global sum, per-interface deltas:** the metric sums every
//! interface's `rx_errs + rx_drop + tx_errs + tx_drop` deltas over the
//! window — an interface that appears baselines at zero delta (no spike
//! from its history) and one that vanishes drops out (unplug hygiene,
//! the [`DiskIoTracker`](crate::DiskIoTracker) contract); counter resets
//! contribute zero delta, never a wrap.

// Off-Linux the stub reader below is the only production consumer, so
// the portable parser has no production caller there — the scoped allow
// keeps `clippy -D warnings` green on Windows/macOS without gating the
// parser out of the cross-platform test runs (PK4, same as `procfs`).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::HashMap;
use std::time::Instant;

/// The kernel's per-interface network statistics table.
const PROC_NET_DEV: &str = "/proc/net/dev";

/// Minimum observation window for a rate computation (the
/// [`NetworkRateTracker`](crate::NetworkRateTracker) contract).
const MIN_WINDOW_SECS: f64 = 0.001;

/// One `/proc/net/dev` row's error + drop counters (the four fields the
/// rate math consumes; the byte/packet/fifo columns stay unparsed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetDevCounters {
    /// Interface name (`lo`, `eth0`, …) — the delta key.
    pub name: String,
    /// Receive errors.
    pub rx_errs: u64,
    /// Receive drops.
    pub rx_drop: u64,
    /// Transmit errors.
    pub tx_errs: u64,
    /// Transmit drops.
    pub tx_drop: u64,
}

impl NetDevCounters {
    /// This interface's errors + drops total (the delta quantity).
    pub fn total(&self) -> u64 {
        self.rx_errs + self.rx_drop + self.tx_errs + self.tx_drop
    }
}

/// Read the live `/proc/net/dev` table (Linux). `None` when the table is
/// unreadable (container/chroot seam — the metric stays dormant instead
/// of reading a frozen zero); an empty-but-readable table yields `Some`
/// of no rows.
#[cfg(target_os = "linux")]
pub fn read_net_dev() -> Option<Vec<NetDevCounters>> {
    let table = std::fs::read_to_string(PROC_NET_DEV).ok()?;
    Some(parse_net_dev_table(&table))
}

/// Off-Linux seam: no procfs (the metric stays dormant).
#[cfg(not(target_os = "linux"))]
pub fn read_net_dev() -> Option<Vec<NetDevCounters>> {
    None
}

/// Parse a whole `/proc/net/dev` table into per-interface counters,
/// sorted by name for determinism. The two header lines carry no
/// `name:` column and drop out naturally; a row needs the interface
/// name + **16 numeric fields** (the stable kernel ABI — the defensive
/// contract mirrors `diskstats`); anything shorter or non-numeric is
/// dropped, never a panic.
pub fn parse_net_dev_table(table: &str) -> Vec<NetDevCounters> {
    let mut rows: Vec<NetDevCounters> = table.lines().filter_map(parse_net_dev_line).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// Parse one `/proc/net/dev` row: `face: rx0 … rx7 tx0 … tx7`. The
/// errors/drops columns are indices 2/3 (receive) and 10/11 (transmit)
/// of the sixteen fields after the name.
pub fn parse_net_dev_line(line: &str) -> Option<NetDevCounters> {
    let (name, rest) = line.split_once(':')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut cols = rest.split_whitespace();
    let mut fields = [0u64; 16];
    for field in fields.iter_mut() {
        *field = cols.next()?.parse().ok()?;
    }
    Some(NetDevCounters {
        name: name.to_owned(),
        rx_errs: fields[2],
        rx_drop: fields[3],
        tx_errs: fields[10],
        tx_drop: fields[11],
    })
}

/// Delta-based errors+drops rate tracker over the parsed table.
#[derive(Debug, Default)]
pub struct NetErrTracker {
    /// Interface → previous errors+drops total.
    prev: HashMap<String, u64>,
    prev_at: Option<Instant>,
    last: Option<f64>,
}

impl NetErrTracker {
    /// Feed one parsed table at `now`; returns the summed per-interface
    /// delta rate (errors+drops per second) since the previous feed, or
    /// `None` when no valid window exists yet (first feed, or a
    /// sub-millisecond window — the baseline is kept, so the next valid
    /// window measures from the original anchor). Interfaces that left
    /// the table are dropped; new ones baseline at zero delta.
    pub fn observe(&mut self, now: Instant, rows: &[NetDevCounters]) -> Option<f64> {
        let elapsed = match self.prev_at {
            Some(prev_at) => now.saturating_duration_since(prev_at).as_secs_f64(),
            None => {
                self.rebaseline(rows, now);
                return None;
            }
        };
        if elapsed < MIN_WINDOW_SECS {
            return None;
        }
        let delta: u64 = rows
            .iter()
            .filter_map(|row| {
                // New interfaces contribute zero (no history spike):
                // no baseline → skip. Resets saturate, never wrap;
                // vanished interfaces are simply absent from `rows`.
                let prev = self.prev.get(&row.name).copied()?;
                Some(row.total().saturating_sub(prev))
            })
            .sum();
        self.rebaseline(rows, now);
        let rate = delta as f64 / elapsed;
        self.last = Some(rate);
        Some(rate)
    }

    /// The most recent errors+drops rate, if any.
    pub fn last(&self) -> Option<f64> {
        self.last
    }

    /// Replace the per-interface baseline with this table's totals.
    fn rebaseline(&mut self, rows: &[NetDevCounters], now: Instant) {
        self.prev = rows
            .iter()
            .map(|row| (row.name.clone(), row.total()))
            .collect();
        self.prev_at = Some(now);
    }
}

#[cfg(test)]
mod tests;
