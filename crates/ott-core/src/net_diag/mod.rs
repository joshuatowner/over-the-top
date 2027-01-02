//! UN3: the DIAG zero-dep core collectors (NP2 §6 P1, SYNTHESIS §5) —
//! the "can this machine reach out, and how far?" lane, built strictly
//! from stdlib + already-shipped ott-core probes. **Zero new crates,
//! zero shell, zero fabricated numbers.**
//!
//! Five independent lanes, each with its own honest degrade state
//! (the tabbed hub's per-section collapse grammar, SYNTHESIS §1):
//!
//! - [`route`] — default gateway IP + interface from `/proc/net/route`
//!   (the shipped LE-hex parser extended to the Gateway column) and the
//!   honest IPv6 lane: **no `::/0` → `NO V6 DEFAULT`**, never a
//!   synthesized gateway.
//! - [`dns`] — hand-rolled UDP resolver-query timing (A/AAAA rcode +
//!   RTT), stdlib-only. The row is labelled **DNS timing, not internet
//!   latency** (NP2 iron rule 4); `TIMEOUT` is a state distinct from the
//!   `NXDOMAIN`/`SERVFAIL` rcodes.
//! - [`trace`] — the Linux unprivileged hop trace via `IP_RECVERR` +
//!   `MSG_ERRQUEUE` (bounded TTL/timeout). Silent hops render `*`;
//!   **`NO REPLY` is never `0 ms`**; off-Linux the lane degrades cleanly
//!   to `Unsupported`.
//! - [`RttReading`] / [`live_icmp_probe`] — the ICMP wiring: the shipped
//!   `SurgePingProbe` where the socket opens, the honest
//!   `UnavailablePingProbe` (`ICMP UNAVAILABLE`) when it cannot —
//!   **never a `MockPingProbe` fallback** (UN1 honesty, NP2 §1.3).
//! - [`burst`] — DF1: the 5-ping burst lane over the same ICMP wiring —
//!   the representative RTT + the mean-abs-consecutive-delta jitter +
//!   the packet-loss percentage, every ping slot-bounded.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`. The DIAG tab
//! (UN5) composes these lanes; nothing here blocks on a timer
//! or spawns a thread — the app layer drives them off the UI thread.

pub mod burst;
pub mod dns;
pub mod route;
pub mod trace;

use crate::probes::{PingProbe, PingResult, SurgePingProbe, UnavailablePingProbe};

pub use burst::{
    burst_from_results, compute_jitter_ms, compute_loss_pct, ping_burst, BurstReading, BURST_PINGS,
    BURST_SPACING, BURST_TIMEOUT,
};
pub use dns::{
    build_dns_query, is_stub_resolver, parse_dns_response, parse_resolv_conf, rcode_label, DnsKind,
    DnsOutcome, DnsProbe, DnsResponse, DnsTiming,
};
pub use route::{
    live_default_route_v4, live_default_route_v6, parse_default_route_v4, parse_default_route_v6,
    DefaultRoute, DefaultRouteV6,
};
pub use trace::{HopOutcome, HopTracer, TraceHop, TraceLimits, TraceReport};

/// One honest ICMP round-trip reading for a single target (the DIAG
/// lane renders **state, not a second alarm** — NP2 iron rule 6: no
/// `#c40606`, degrade states are dim).
///
/// The type system forbids the two honesty landmines: a measurement is
/// always a real round-trip, and a non-reply is never a zero-millisecond
/// "success".
#[derive(Debug, Clone, PartialEq)]
pub enum RttReading {
    /// A real measured round-trip, in milliseconds (the probe's own
    /// sender-side timing — never stale, never fabricated).
    Measured { ms: f64 },
    /// The target did not answer within the probe's window — the honest
    /// `NO REPLY` state. **Never `0 ms`** (NP2 iron rule 2): a silent
    /// gateway is a failure to hear, not an instantaneous success.
    NoReply,
    /// ICMP cannot run on this host at all (closed `ping_group_range`,
    /// no raw/DGRAM socket) — a **capability state, not a measurement**
    /// (UN1). The UI renders the dim `ICMP UNAVAILABLE` chip; a mock
    /// latency must never stand in for it (NP2 §1.3).
    Unavailable { reason: String },
}

impl RttReading {
    /// Map one shipped [`PingResult`] onto the honest reading: `Ok` is a
    /// real measurement, `Err` is `NO REPLY` (never `0 ms`), and
    /// `Unavailable` stays a capability state (UN1).
    pub fn from_ping(result: PingResult) -> Self {
        match result {
            PingResult::Ok { latency_ms } => RttReading::Measured { ms: latency_ms },
            PingResult::Err(_) => RttReading::NoReply,
            PingResult::Unavailable { reason } => RttReading::Unavailable { reason },
        }
    }
}

/// Build the live DIAG ICMP probe: the real [`SurgePingProbe`] when the
/// socket opens, the honest [`UnavailablePingProbe`] (every probe reports
/// [`PingResult::Unavailable`]) when it cannot. **Never** a
/// [`crate::probes::MockPingProbe`] fallback — scripted latencies would
/// masquerade as measurements on closed-`ping_group_range` distros
/// (UN1 / NP2 §1.3); mocks stay strictly `--demo` / unit-test.
pub fn live_icmp_probe() -> Box<dyn PingProbe + Send> {
    match SurgePingProbe::new() {
        Ok(probe) => Box::new(probe),
        Err(err) => Box::new(UnavailablePingProbe::new(err.to_string())),
    }
}

#[cfg(test)]
mod burst_tests;
#[cfg(test)]
mod tests;
