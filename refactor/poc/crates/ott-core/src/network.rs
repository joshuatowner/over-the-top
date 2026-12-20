//! Network throughput telemetry: interface resolution + tx/rx byte rates.
//!
//! v1 reads `tx_sec`/`rx_sec` from systeminformation's `networkStats`
//! (`src/ts/backend/network.ts`); here rates are computed from cumulative
//! interface counters so counter resets and non-advancing windows degrade
//! gracefully instead of emitting spike garbage.

use std::time::Instant;

use sysinfo::Networks;

/// One throughput sample on the resolved interface
/// (v1 `NetworkTransferUpdate { up, down }`, `src/ts/data/network.ts`).
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkSnapshot {
    /// Interface the rates were measured on.
    pub interface: String,
    /// Transmit rate in bytes/sec (v1 `tx_sec`).
    pub up_bytes_per_sec: f64,
    /// Receive rate in bytes/sec (v1 `rx_sec`).
    pub down_bytes_per_sec: f64,
}

/// Minimum observation window for a rate computation: sub-millisecond
/// windows would amplify counter noise into spike garbage.
const MIN_RATE_WINDOW_SECS: f64 = 0.001;

/// Rolling tx/rx rate tracker over cumulative interface counters.
#[derive(Debug, Default)]
pub struct NetworkRateTracker {
    interface: String,
    prev_totals: Option<(u64, u64)>,
    prev_at: Option<Instant>,
}

impl NetworkRateTracker {
    /// Feed a fresh cumulative reading for `interface`.
    ///
    /// Returns the byte rates since the previous feed, or `None` when no
    /// valid baseline exists yet (first feed, interface change, or a window
    /// shorter than [`MIN_RATE_WINDOW_SECS`], which keeps the old baseline).
    /// Counter resets — a total lower than the previous reading, e.g. after
    /// a link renegotiation — contribute zero delta, never a wrap.
    pub fn observe(
        &mut self,
        interface: &str,
        now: Instant,
        rx_total: u64,
        tx_total: u64,
    ) -> Option<NetworkSnapshot> {
        // Interface switch (e.g. the default route moved): re-baseline, no rate.
        if interface != self.interface || self.prev_totals.is_none() {
            self.interface = interface.to_string();
            self.prev_totals = Some((rx_total, tx_total));
            self.prev_at = Some(now);
            return None;
        }
        let elapsed = now.saturating_duration_since(self.prev_at?).as_secs_f64();
        if elapsed < MIN_RATE_WINDOW_SECS {
            return None;
        }
        let (prev_rx, prev_tx) = self.prev_totals?;
        let snapshot = NetworkSnapshot {
            interface: interface.to_string(),
            up_bytes_per_sec: tx_total.saturating_sub(prev_tx) as f64 / elapsed,
            down_bytes_per_sec: rx_total.saturating_sub(prev_rx) as f64 / elapsed,
        };
        self.prev_totals = Some((rx_total, tx_total));
        self.prev_at = Some(now);
        Some(snapshot)
    }
}

/// Resolve the egress interface, mirroring v1's `networkInterfaceDefault()`:
/// on Linux the interface carrying the default route (read straight from
/// `/proc/net/route`, no shell); elsewhere — or when no default route exists
/// — the first non-loopback interface, name-sorted for determinism.
pub fn resolve_default_interface(networks: &Networks) -> Option<String> {
    let names: Vec<String> = networks
        .keys()
        .map(|key| key.to_string_lossy().into_owned())
        .collect();
    #[cfg(target_os = "linux")]
    {
        if let Some(iface) = default_route_interface() {
            if names.contains(&iface) {
                return Some(iface);
            }
        }
    }
    pick_fallback_interface(names.into_iter())
}

/// First non-loopback interface name, sorted for determinism (HashMap order
/// is unstable). Loopback = names starting with `lo` (`lo`, `lo0`, Windows
/// `Loopback Pseudo-Interface`).
fn pick_fallback_interface(names: impl Iterator<Item = String>) -> Option<String> {
    let mut candidates: Vec<String> = names
        .filter(|name| !name.to_ascii_lowercase().starts_with("lo"))
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// Interface carrying the default route in a `/proc/net/route` table
/// (Destination column `00000000`; first match wins). Pure over the table
/// text so tests need no filesystem.
#[cfg(target_os = "linux")]
fn parse_default_route(table: &str) -> Option<String> {
    table.lines().skip(1).find_map(|line| {
        let mut cols = line.split_whitespace();
        let (iface, dest) = (cols.next()?, cols.next()?);
        if dest == "00000000" {
            Some(iface.to_string())
        } else {
            None
        }
    })
}

/// Read the live default-route interface from `/proc/net/route`.
#[cfg(target_os = "linux")]
fn default_route_interface() -> Option<String> {
    let table = std::fs::read_to_string("/proc/net/route").ok()?;
    parse_default_route(&table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const MIB: f64 = 1024.0 * 1024.0;

    #[test]
    fn first_observe_only_baselines() {
        let mut tracker = NetworkRateTracker::default();
        assert!(tracker
            .observe("eth0", Instant::now(), 1_000, 500)
            .is_none());
    }

    #[test]
    fn rates_over_a_two_second_window() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        assert!(tracker.observe("eth0", t0, 0, 0).is_none());

        let snap = tracker
            .observe(
                "eth0",
                t0 + Duration::from_secs(2),
                (20.0 * MIB) as u64,
                (5.0 * MIB) as u64,
            )
            .expect("rate after baseline");
        assert_eq!(snap.interface, "eth0");
        assert!((snap.down_bytes_per_sec - 10.0 * MIB).abs() < 1.0);
        assert!((snap.up_bytes_per_sec - 2.5 * MIB).abs() < 1.0);
    }

    #[test]
    fn counter_reset_contributes_zero_not_wrap() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        tracker.observe("eth0", t0, 1_000, 1_000);
        // rx counter reset below the baseline; tx keeps climbing.
        let snap = tracker
            .observe("eth0", t0 + Duration::from_secs(1), 10, 1_500)
            .expect("rate after reset");
        assert_eq!(snap.down_bytes_per_sec, 0.0);
        assert_eq!(snap.up_bytes_per_sec, 500.0);
    }

    #[test]
    fn tiny_or_backwards_windows_keep_the_baseline() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        tracker.observe("eth0", t0, 0, 0);
        // Sub-millisecond window: no rate, baseline untouched.
        assert!(tracker
            .observe("eth0", t0 + Duration::from_micros(500), 1_000, 0)
            .is_none());
        // Clock ran backwards: saturating duration → sub-ms window → None.
        assert!(tracker.observe("eth0", t0, 2_000, 0).is_none());
        // The next valid window still measures from the original baseline.
        let snap = tracker
            .observe("eth0", t0 + Duration::from_secs(1), 3_000, 0)
            .expect("rate over the combined window");
        assert_eq!(snap.down_bytes_per_sec, 3_000.0);
    }

    #[test]
    fn interface_change_rebaselines() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        tracker.observe("eth0", t0, 100, 100);
        assert!(tracker
            .observe("wlan0", t0 + Duration::from_secs(1), 900, 900)
            .is_none());
        let snap = tracker
            .observe("wlan0", t0 + Duration::from_secs(3), 1_900, 900)
            .expect("rate on the new interface");
        assert_eq!(snap.interface, "wlan0");
        assert_eq!(snap.down_bytes_per_sec, 500.0);
    }

    #[test]
    fn idle_interface_reports_zero_rates() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        tracker.observe("eth0", t0, 42, 7);
        let snap = tracker
            .observe("eth0", t0 + Duration::from_secs(5), 42, 7)
            .expect("idle rates are still valid");
        assert_eq!(snap.down_bytes_per_sec, 0.0);
        assert_eq!(snap.up_bytes_per_sec, 0.0);
    }

    #[test]
    fn fallback_skips_loopback_and_sorts() {
        let names = ["wlan0", "lo", "eth0", "docker0"]
            .into_iter()
            .map(String::from);
        assert_eq!(pick_fallback_interface(names).as_deref(), Some("docker0"));

        let only_lo = ["lo", "lo0"].into_iter().map(String::from);
        assert_eq!(pick_fallback_interface(only_lo), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn default_route_parser_matches_destination_not_gateway() {
        // Mirrors a real /proc/net/route table: the wg0 row has a zero
        // *gateway* but a non-zero destination and must not match.
        let table = "Iface\tDestination\tGateway\tFlags\n\
                     enp11s0\t00000000\tFE01A8C0\t0003\n\
                     wg0\t0000080A\t00000000\t0001\n";
        assert_eq!(parse_default_route(table).as_deref(), Some("enp11s0"));
        // Header-only table: no routes at all.
        assert_eq!(parse_default_route("Iface\tDestination\n"), None);
    }

    /// T26 smoke: the live resolver finds a real interface on this host.
    #[test]
    fn resolve_default_interface_finds_an_interface() {
        let networks = Networks::new_with_refreshed_list().expect("interfaces readable");
        let iface = resolve_default_interface(&networks).expect("a non-loopback interface");
        assert!(!iface.is_empty());
        assert!(!iface.to_ascii_lowercase().starts_with("lo"));
    }
}
