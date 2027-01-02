//! Network throughput telemetry: interface resolution + tx/rx byte rates.
//!
//! v1 reads `tx_sec`/`rx_sec` from systeminformation's `networkStats`
//! (`src/ts/backend/network.ts`); here rates are computed from cumulative
//! interface counters so counter resets and non-advancing windows degrade
//! gracefully instead of emitting spike garbage.
//!
//! Default-route resolution is per-OS: Linux reads `/proc/net/route`,
//! macOS the BSD routing table via a `NET_RT_DUMP` sysctl (the pure
//! parser lives in [`route`], fixture-tested on every OS); elsewhere — or
//! when no default route exists — the first non-loopback, non-virtual
//! interface name-sorted. F6b §4.9 adds the IPv4 default-route gateway
//! (the System Info GATEWAY row) in the [`gateway`] sibling.

use std::time::Instant;

use sysinfo::Networks;

/// F6b §4.9: the IPv4 default-route gateway collector (the GATEWAY row's
/// value) — sibling split to keep this file inside the 500-line budget.
mod gateway;
pub(crate) use gateway::default_route_gateway;

/// M3: macOS default-route resolution — the pure `NET_RT_DUMP` parser
/// (fixture-tested on every OS) + the target-gated `sysctl` glue.
mod route;

#[cfg(target_os = "macos")]
use route::default_route_interface;
#[cfg(target_os = "macos")]
pub(crate) use route::default_route_v4;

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
    /// T2: negotiated link speed in Mb/s (sysfs `speed`), `None` when the
    /// driver does not report one (interface down or silent).
    pub link_speed_mbps: Option<u64>,
    /// T2: operational-state display name (`UP`, `DOWN`, …) from sysfs
    /// `operstate`, `None` when unknown or unrecognized.
    pub oper_state: Option<String>,
    /// T2: cumulative RX bytes moved since the session baselined on
    /// `interface` (saturating sum of window deltas; resets on interface
    /// change).
    pub session_rx_bytes: u64,
    /// T2: cumulative TX bytes moved since the session baselined.
    pub session_tx_bytes: u64,
}

/// T2: sysfs `operstate` → display name (`UP`, `DOWN`, …); `None` for
/// unknown/unrecognized states so the legend omits the suffix instead of
/// painting chrome noise.
pub fn oper_state_label(state: sysinfo::InterfaceOperationalState) -> Option<String> {
    use sysinfo::InterfaceOperationalState as S;
    let name = match state {
        S::Up => "UP",
        S::Down => "DOWN",
        S::Testing => "TESTING",
        S::Dormant => "DORMANT",
        S::NotPresent => "NOTPRESENT",
        S::LowerLayerDown => "LOWER_LAYER_DOWN",
        _ => return None,
    };
    Some(name.to_string())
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
    /// T2: cumulative session RX/TX bytes (saturating sum of the window
    /// deltas; resets when the interface changes).
    session_rx: u64,
    session_tx: u64,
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
        // Interface switch (e.g. the default route moved): re-baseline, no
        // rate, and the session totals restart for the new interface.
        if interface != self.interface || self.prev_totals.is_none() {
            self.interface = interface.to_string();
            self.prev_totals = Some((rx_total, tx_total));
            self.prev_at = Some(now);
            self.session_rx = 0;
            self.session_tx = 0;
            return None;
        }
        let elapsed = now.saturating_duration_since(self.prev_at?).as_secs_f64();
        if elapsed < MIN_RATE_WINDOW_SECS {
            return None;
        }
        let (prev_rx, prev_tx) = self.prev_totals?;
        self.session_rx = self
            .session_rx
            .saturating_add(rx_total.saturating_sub(prev_rx));
        self.session_tx = self
            .session_tx
            .saturating_add(tx_total.saturating_sub(prev_tx));
        let snapshot = NetworkSnapshot {
            interface: interface.to_string(),
            up_bytes_per_sec: tx_total.saturating_sub(prev_tx) as f64 / elapsed,
            down_bytes_per_sec: rx_total.saturating_sub(prev_rx) as f64 / elapsed,
            link_speed_mbps: None,
            oper_state: None,
            session_rx_bytes: self.session_rx,
            session_tx_bytes: self.session_tx,
        };
        self.prev_totals = Some((rx_total, tx_total));
        self.prev_at = Some(now);
        Some(snapshot)
    }
}

/// Resolve the egress interface, mirroring v1's `networkInterfaceDefault()`:
/// on Linux and macOS the interface carrying the default route (Linux reads
/// `/proc/net/route`, macOS the BSD routing table via sysctl — no shell on
/// either); elsewhere — or when no default route exists — the first
/// non-loopback interface, name-sorted for determinism.
pub fn resolve_default_interface(networks: &Networks) -> Option<String> {
    let names: Vec<String> = networks
        .keys()
        .map(|key| key.to_string_lossy().into_owned())
        .collect();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if let Some(iface) = default_route_interface() {
            if names.contains(&iface) {
                return Some(iface);
            }
        }
    }
    pick_fallback_interface(names.into_iter())
}

/// Every interface name sysinfo sees on this host, sorted for determinism
/// (S4: the Settings interface selector lists the detected interfaces
/// alongside `"default"`; loopback included — the selector is explicit).
/// M3: `Networks::new()` returns an *empty* map in sysinfo 0.40 until the
/// list is refreshed — `new_with_refreshed_list()` is the constructor that
/// populates it, so the Settings selector no longer shows only
/// `"default"`.
pub fn list_interface_names() -> Vec<String> {
    let mut names: Vec<String> = match Networks::new_with_refreshed_list() {
        Ok(networks) => networks
            .keys()
            .map(|key| key.to_string_lossy().into_owned())
            .collect(),
        // Unreadable network tables degrade to an empty listing (the
        // selector keeps its `"default"` choice).
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

/// macOS virtual/internal interface prefixes — Apple Wireless Direct Link
/// (`awdl`), AirDrop peer (`ap`), proximity (`anpi`), low-latency WLAN
/// (`llw`), 6to4 tunnels (`gif`/`stf`), bridges, `utun` tunnels and the
/// USB-bus pseudo-interfaces (`XHC`). M3: they are deprioritized behind
/// real `en*` / Ethernet / Wi-Fi interfaces when no default route is
/// readable — the old alphabetical-first pick landed on dead `XHC0` /
/// `anpi0` entries instead of the active `en0`.
const VIRTUAL_IFACE_PREFIXES: [&str; 9] = [
    "anpi", "ap", "awdl", "llw", "gif", "stf", "bridge", "utun", "xhc",
];

/// First non-loopback interface name, sorted for determinism (HashMap order
/// is unstable). Loopback = names starting with `lo` (`lo`, `lo0`, Windows
/// `Loopback Pseudo-Interface`). M3: virtual/internal names (the prefix
/// list above) sort behind real ones; a host whose only candidates are
/// virtual still yields one — an honest last resort, never silent.
fn pick_fallback_interface(names: impl Iterator<Item = String>) -> Option<String> {
    let mut real: Vec<String> = Vec::new();
    let mut virtuals: Vec<String> = Vec::new();
    for name in names {
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("lo") {
            continue;
        }
        if VIRTUAL_IFACE_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            virtuals.push(name);
        } else {
            real.push(name);
        }
    }
    real.sort();
    virtuals.sort();
    real.into_iter()
        .next()
        .or_else(|| virtuals.into_iter().next())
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

    /// T2: session totals sum the window deltas (saturating on counter
    /// resets) and reset when the interface changes.
    #[test]
    fn session_totals_accumulate_deltas_and_reset_on_interface_change() {
        let mut tracker = NetworkRateTracker::default();
        let t0 = Instant::now();
        tracker.observe("eth0", t0, 1_000, 500);
        let snap = tracker
            .observe(
                "eth0",
                t0 + Duration::from_secs(1),
                1_000 + 7_000,
                500 + 300,
            )
            .expect("rate after baseline");
        assert_eq!(snap.session_rx_bytes, 7_000);
        assert_eq!(snap.session_tx_bytes, 300);
        // Counter reset contributes zero, never a wrap.
        let snap = tracker
            .observe("eth0", t0 + Duration::from_secs(2), 10, 1_700)
            .expect("rate after reset");
        assert_eq!(snap.session_rx_bytes, 7_000);
        assert_eq!(snap.session_tx_bytes, 300 + 900);
        // Interface switch: totals restart at zero for the new session.
        assert!(tracker
            .observe("wlan0", t0 + Duration::from_secs(3), 99_000, 99_000,)
            .is_none());
        let snap = tracker
            .observe(
                "wlan0",
                t0 + Duration::from_secs(4),
                99_000 + 50,
                99_000 + 25,
            )
            .expect("rate on the new interface");
        assert_eq!((snap.session_rx_bytes, snap.session_tx_bytes), (50, 25));
    }

    #[test]
    fn oper_state_label_maps_known_states_and_drops_unknown() {
        use sysinfo::InterfaceOperationalState as S;
        assert_eq!(oper_state_label(S::Up).as_deref(), Some("UP"));
        assert_eq!(oper_state_label(S::Down).as_deref(), Some("DOWN"));
        assert_eq!(oper_state_label(S::Dormant).as_deref(), Some("DORMANT"));
        assert_eq!(oper_state_label(S::Unknown), None);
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

    /// M3: the virtual/internal prefixes lose to real interfaces — the
    /// old alphabetical-first pick on a Mac landed on `XHC0` / `anpi0`
    /// dead entries instead of the active `en0`.
    #[test]
    fn fallback_deprioritizes_macos_virtual_interfaces() {
        let names = ["anpi0", "ap1", "awdl0", "en0", "lo0", "utun0", "XHC0"]
            .into_iter()
            .map(String::from);
        assert_eq!(pick_fallback_interface(names).as_deref(), Some("en0"));
    }

    /// M3: a host whose only candidates are virtual still yields one
    /// (the honest last resort), alphabetically among them.
    #[test]
    fn fallback_falls_back_to_virtual_when_nothing_real() {
        let names = ["utun3", "awdl0"].into_iter().map(String::from);
        assert_eq!(pick_fallback_interface(names).as_deref(), Some("awdl0"));
    }

    /// T26 smoke: the live resolver finds a real interface on this host.
    #[test]
    fn resolve_default_interface_finds_an_interface() {
        let networks = Networks::new_with_refreshed_list().expect("interfaces readable");
        let iface = resolve_default_interface(&networks).expect("a non-loopback interface");
        assert!(!iface.is_empty());
        assert!(!iface.to_ascii_lowercase().starts_with("lo"));
    }

    /// S4: the Settings selector listing is deterministic, sorted and
    /// stable within a host (smoke: no panic, non-empty names).
    #[test]
    fn list_interface_names_is_sorted_and_stable() {
        let first = list_interface_names();
        let mut sorted = first.clone();
        sorted.sort();
        assert_eq!(first, sorted, "listing must be sorted");
        assert_eq!(first, list_interface_names(), "stable within a host");
        assert!(first.iter().all(|name| !name.is_empty()));
    }
}

#[cfg(test)]
mod route_tests;
