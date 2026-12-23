//! UN5 line-budget split: the DIAG tab's data model + the pure token
//! helpers (moved out of [`diag`](super::diag) verbatim — re-exported
//! there so every call site stays put; the `tokens.rs` precedent).

use ott_core::net_diag::{
    is_stub_resolver, rcode_label, DefaultRoute, DefaultRouteV6, DnsOutcome, DnsTiming, RttReading,
    TraceReport,
};

/// The DIAG tab's accumulated readings — one honest state per lane, each
/// degrading on its own (the app layer fills them from the probe run; the
/// preview harness seeds the host-truth fixture). Pure data, no I/O.
#[derive(Debug, Clone, Default)]
pub struct DiagData {
    /// IPv4 default route (`None` → GATEWAY card + hop lane hidden,
    /// never `0.0.0.0`).
    pub route_v4: Option<DefaultRoute>,
    /// IPv6 `::/0` next-hop + iface (`None` → dim `NO V6 DEFAULT`).
    pub route_v6: Option<DefaultRouteV6>,
    /// Gateway ICMP reading (`None` → `NOT RUN`; never `0 ms`).
    pub gateway_rtt: Option<RttReading>,
    /// Internet-target ICMP reading.
    pub internet_rtt: Option<RttReading>,
    /// The pinged internet target (the shipped `ping_up` target).
    pub internet_target: String,
    /// Resolver query samples (A + AAAA) from the latest run.
    pub dns: Vec<DnsTiming>,
    /// The name the resolver queries timed.
    pub dns_target: String,
    /// The latest hop-trace report (`None` → lane not run yet).
    pub trace: Option<TraceReport>,
    /// A probe sweep is in flight (`RUNNING` chip; no fabricated values
    /// while waiting).
    pub probing: bool,
    /// Age of the last completed trace (`RUN <age> AGO` chip).
    pub trace_age: Option<String>,
    /// Set by the `RUN` chip; the app layer clears it after spawning the
    /// sweep (the trigger seam — the painter never blocks).
    pub run_requested: bool,
}

/// The honest ms token of one reading — `NO REPLY` / `ICMP UNAVAILABLE`
/// for the degrade states (never `0 ms`, iron rule 2), `NOT RUN` before
/// the first probe.
pub fn rtt_token(reading: Option<&RttReading>) -> (String, bool) {
    match reading {
        None => ("NOT RUN".to_owned(), false),
        Some(RttReading::Measured { ms }) => (format!("{ms:.1} ms"), true),
        Some(RttReading::NoReply) => ("NO REPLY".to_owned(), false),
        Some(RttReading::Unavailable { .. }) => ("ICMP UNAVAILABLE".to_owned(), false),
    }
}

/// The resolver chip: `STUB` when the resolver is loopback (its timing
/// measures the stub, not the upstream), else `DIRECT` (NP2 §1.2).
pub fn resolver_chip(server: Option<std::net::IpAddr>) -> &'static str {
    match server {
        Some(server) if is_stub_resolver(server) => "STUB",
        Some(_) => "DIRECT",
        None => "NO RESOLVER",
    }
}

/// The DNS ms token of one query outcome (rcode states are outcomes, not
/// errors to hide — iron rule 4).
pub fn dns_token(timing: &DnsTiming) -> String {
    match &timing.outcome {
        DnsOutcome::Answered { rtt, rcode, .. } => {
            format!(
                "{:.1} ms · {}",
                rtt.as_secs_f64() * 1000.0,
                rcode_label(*rcode)
            )
        }
        DnsOutcome::Timeout => "TIMEOUT".to_owned(),
        DnsOutcome::Err(_) => "ERR".to_owned(),
        DnsOutcome::NoResolver => "NO RESOLVER".to_owned(),
    }
}
