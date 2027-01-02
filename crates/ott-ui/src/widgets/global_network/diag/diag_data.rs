//! UN5 line-budget split: the DIAG tab's data model + the pure token /
//! tone helpers for the finalized V3+V2+DNS design (framed glyph chain +
//! inline RTT bridges + clean DNS bar). Re-exported from [`diag`](super::diag)
//! so every call site stays put (the `tokens.rs` precedent). Pure data — no
//! probes, no host, no egui.

use ott_core::net_diag::{
    is_stub_resolver, rcode_label, DefaultRoute, DefaultRouteV6, DnsOutcome, DnsTiming, RttReading,
    TraceReport,
};

/// The monochrome HUD ink tone a DIAG glyph / token paints at. `Broken` is
/// the ONLY red (`#c40606`) and fires solely on a broken/unreachable hop or
/// a failed DNS query — everything else stays strictly monochrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Primary white `#FFFFFF` (live node frames, resolved values).
    Ink,
    /// Secondary `#9A9A9A` (measured RTT tokens, quiet keys).
    #[default]
    Sub,
    /// Dimmest `#5C5C5C` (untested / not-run / capability states).
    Dim,
    /// Error red `#c40606` — broken hop / failed DNS only.
    Broken,
}

/// The DIAG tab's accumulated readings — one honest state per lane, each
/// degrading on its own. The app layer fills them from the probe run; pure
/// data, no I/O.
#[derive(Debug, Clone, Default)]
pub struct DiagData {
    /// IPv4 default route (`None` → on-link / no next-hop; the ROUTER node
    /// degrades honestly, never `0.0.0.0`).
    pub route_v4: Option<DefaultRoute>,
    /// IPv6 `::/0` next-hop + iface (`None` → quiet `NONE` in the bar).
    pub route_v6: Option<DefaultRouteV6>,
    /// The LOCAL node's IP/host sub-line (the host identity's local IP).
    pub local_host: Option<String>,
    /// Gateway ICMP reading (the LOCAL→ROUTER bridge; `None` → `NOT RUN`).
    pub gateway_rtt: Option<RttReading>,
    /// Internet-target ICMP reading (the ROUTER→INTERNET bridge).
    pub internet_rtt: Option<RttReading>,
    /// The pinged internet target (the INTERNET node's address).
    pub internet_target: String,
    /// Resolver query samples (A + AAAA) from the latest run.
    pub dns: Vec<DnsTiming>,
    /// The name the resolver queries timed.
    pub dns_target: String,
    /// The latest hop-trace report (kept for the model; the finalized tab
    /// renders the chain + DNS bar, not a hop ladder).
    pub trace: Option<TraceReport>,
    /// A probe sweep is in flight (`RUNNING...` button; no fabricated values).
    pub probing: bool,
    /// Age of the last completed trace (`RUN <age> AGO` chip).
    pub trace_age: Option<String>,
    /// Set by the `RE-TEST` button; the app layer clears it after spawning
    /// the sweep (the trigger seam — the painter never blocks).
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

/// One chain bridge's honest inline token + tone (the V2 balanced bridge).
/// A measured round-trip is `X.X MS` at [`Tone::Sub`]; a silent hop is
/// `NO REPLY` at [`Tone::Broken`] (the only red); an untested lane (the
/// upstream hop is dead) is `UNTESTED` at [`Tone::Dim`]; before the first
/// probe `NOT RUN` at [`Tone::Dim`]; a closed ICMP socket is the dim
/// `ICMP UNAVAILABLE` capability state — never a zero, never a mock.
pub fn bridge_token(reading: Option<&RttReading>, untested: bool) -> (String, Tone) {
    match reading {
        Some(RttReading::Measured { ms }) => (format!("{ms:.1} MS"), Tone::Sub),
        Some(RttReading::NoReply) => ("NO REPLY".to_owned(), Tone::Broken),
        Some(RttReading::Unavailable { .. }) => ("ICMP UNAVAILABLE".to_owned(), Tone::Dim),
        None if untested => ("UNTESTED".to_owned(), Tone::Dim),
        None => ("NOT RUN".to_owned(), Tone::Dim),
    }
}

/// True when one reading is a broken (silent) hop — the sole `#c40606`
/// trigger for the chain's dashed link / red node.
pub fn is_broken(reading: Option<&RttReading>) -> bool {
    matches!(reading, Some(RttReading::NoReply))
}

/// The DNS bottom-bar value token + tone for the A-query outcome: a clean
/// `NOERROR` resolves to `X.X MS` at [`Tone::Ink`]; `TIMEOUT` / `SERVFAIL`
/// / `REFUSED` / `NO RESOLVER` are [`Tone::Broken`]; other rcodes and socket
/// errors stay monochrome (outcomes, never a second alarm).
pub fn dns_bar_value(timings: &[DnsTiming]) -> (String, Tone) {
    let Some(timing) = timings.first() else {
        return ("NOT RUN".to_owned(), Tone::Dim);
    };
    match &timing.outcome {
        DnsOutcome::Answered { rtt, rcode, .. } => {
            let label = rcode_label(*rcode);
            match *rcode {
                2 | 5 => (label.to_owned(), Tone::Broken), // SERVFAIL / REFUSED
                0 => (format!("{:.1} MS", rtt.as_secs_f64() * 1000.0), Tone::Ink),
                _ => (label.to_owned(), Tone::Ink),
            }
        }
        DnsOutcome::Timeout => ("TIMEOUT".to_owned(), Tone::Broken),
        DnsOutcome::NoResolver => ("NO RESOLVER".to_owned(), Tone::Broken),
        DnsOutcome::Err(_) => ("ERR".to_owned(), Tone::Dim),
    }
}

/// The DNS bottom-bar resolver address token (+ the ` (STUB)` suffix when
/// the resolver is loopback). `None` resolver is the honest `NO RESOLVER`
/// diagnosis, never a fabricated server.
pub fn dns_bar_addr(timings: &[DnsTiming]) -> (String, bool) {
    let server = timings.iter().find_map(|t| t.server);
    let Some(server) = server else {
        return ("NO RESOLVER".to_owned(), false);
    };
    let stub = is_stub_resolver(server);
    (server.to_string(), stub)
}
