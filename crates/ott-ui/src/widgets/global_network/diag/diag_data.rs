//! UN5 / v01310 DF2 line-budget split: the DIAG tab's data model + the pure
//! token / tone helpers for the finalized first-party-DNS design (framed
//! glyph chain + inline RTT bridges with ± jitter + loss tags, the Opt 3
//! symmetric split fork into a Circle-in-Circle DNS node, and the quiet
//! IPv6 / RE-TEST bottom bar). Re-exported from [`diag`](super::diag) so
//! every call site stays put (the `tokens.rs` precedent). Pure data — no
//! probes, no host, no egui.

use ott_core::net_diag::{
    is_stub_resolver, rcode_label, BurstReading, DefaultRoute, DefaultRouteV6, DnsOutcome,
    DnsTiming, TraceReport,
};

/// The monochrome HUD ink tone a DIAG glyph / token paints at. `Broken` is
/// the ONLY red (`#c40606`) and fires solely on a broken/unreachable hop,
/// a failed DNS query, or a lossy burst — everything else stays strictly
/// monochrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Primary white `#FFFFFF` (live node frames, resolved values).
    Ink,
    /// Secondary `#9A9A9A` (measured RTT tokens, quiet keys).
    #[default]
    Sub,
    /// Dimmest `#5C5C5C` (untested / not-run / capability states).
    Dim,
    /// Error red `#c40606` — broken hop / failed DNS / packet loss only.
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
    /// Gateway 5-ping burst reading (the LOCAL→ROUTER bridge; `None` →
    /// `NOT RUN`).
    pub gateway_rtt: Option<BurstReading>,
    /// Internet-target 5-ping burst reading (the ROUTER→INTERNET bridge).
    pub internet_rtt: Option<BurstReading>,
    /// The pinged internet target (the INTERNET node's address).
    pub internet_target: String,
    /// Resolver query samples (A + AAAA) from the latest run.
    pub dns: Vec<DnsTiming>,
    /// The name the resolver queries timed.
    pub dns_target: String,
    /// The latest hop-trace report (kept for the model; the finalized tab
    /// renders the chain + DNS fork + bottom bar, not a hop ladder).
    pub trace: Option<TraceReport>,
    /// A probe sweep is in flight (`RUNNING...` button; no fabricated values).
    pub probing: bool,
    /// Age of the last completed trace (`RUN <age> AGO` chip).
    pub trace_age: Option<String>,
    /// Set by the `RE-TEST` button; the app layer clears it after spawning
    /// the sweep (the trigger seam — the painter never blocks).
    pub run_requested: bool,
}

/// One inline bridge's honest label: the crisp main token + its tone, the
/// quieter ± jitter run (a burst sample detail, `None` below two replies),
/// and the `<n>% LOSS` tag — present ONLY when the burst dropped a ping
/// (completely hidden at 0% loss).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeLabel {
    /// The crisp token: `X.X MS` / `NO REPLY` / `ICMP UNAVAILABLE` /
    /// `UNTESTED` / `NOT RUN`.
    pub main: String,
    /// The main token's ink (red only on a fully silent hop).
    pub tone: Tone,
    /// The ± jitter run (`±0.2`), seated right beside the RTT in dimmer
    /// ink — `None` when the burst has fewer than two replies.
    pub jitter: Option<String>,
    /// The `<n>% LOSS` tag — `None` at 0% loss (a clean burst never
    /// carries the tag; a fully silent lane reads `NO REPLY`, not a tag).
    pub loss: Option<String>,
}

/// One chain bridge's honest label + tone (the DF2 inline bridge). A
/// measured burst is `X.X MS` at [`Tone::Sub`] with the quieter ± jitter
/// run right beside it and a `<n>% LOSS` tag when any ping dropped; a
/// fully silent hop is `NO REPLY` at [`Tone::Broken`] (the only red); an
/// untested lane (the upstream hop is dead) is `UNTESTED` at [`Tone::Dim`];
/// before the first probe `NOT RUN` at [`Tone::Dim`]; a closed ICMP socket
/// is the dim `ICMP UNAVAILABLE` capability state — never a zero, never a
/// mock.
pub fn bridge_token(reading: Option<&BurstReading>, untested: bool) -> BridgeLabel {
    match reading {
        Some(BurstReading::Measured {
            rtt_ms,
            jitter_ms,
            loss_pct,
        }) => BridgeLabel {
            main: format!("{rtt_ms:.1} MS"),
            tone: Tone::Sub,
            jitter: jitter_ms.map(|j| format!("±{j:.1}")),
            loss: (*loss_pct > 0.0).then(|| format!("{loss_pct:.0}% LOSS")),
        },
        Some(BurstReading::NoReply) => BridgeLabel {
            main: "NO REPLY".to_owned(),
            tone: Tone::Broken,
            jitter: None,
            loss: None,
        },
        Some(BurstReading::Unavailable { .. }) => BridgeLabel {
            main: "ICMP UNAVAILABLE".to_owned(),
            tone: Tone::Dim,
            jitter: None,
            loss: None,
        },
        None if untested => BridgeLabel {
            main: "UNTESTED".to_owned(),
            tone: Tone::Dim,
            jitter: None,
            loss: None,
        },
        None => BridgeLabel {
            main: "NOT RUN".to_owned(),
            tone: Tone::Dim,
            jitter: None,
            loss: None,
        },
    }
}

/// True when one reading is a broken (fully silent) hop — the sole
/// `#c40606` trigger for the chain's dashed link / red node.
pub fn is_broken(reading: Option<&BurstReading>) -> bool {
    matches!(reading, Some(BurstReading::NoReply))
}

/// The Opt 3 symmetric split fork's owner: a loopback (stub) resolver is
/// hosted at LOCAL (index 0); a router-hosted or public resolver forks
/// from ROUTER (index 1 — so public DNS runs parallel to the INTERNET
/// span with zero additive-RTT confusion). With no resolver sampled yet
/// the fork defaults to ROUTER.
pub fn dns_fork_owner(timings: &[DnsTiming]) -> usize {
    let server = timings.iter().find_map(|t| t.server);
    match server {
        Some(server) if is_stub_resolver(server) => 0,
        _ => 1,
    }
}

/// The DNS node's resolver sub-line: the resolver IP at [`Tone::Sub`]
/// with the quiet `STUB` cue flag for a loopback resolver, or the honest
/// `NOT RUN` / `NO RESOLVER` diagnosis at [`Tone::Dim`] — never a
/// fabricated server.
pub fn dns_node_addr(timings: &[DnsTiming]) -> (String, Tone, bool) {
    let Some(server) = timings.iter().find_map(|t| t.server) else {
        return if timings.is_empty() {
            ("NOT RUN".to_owned(), Tone::Dim, false)
        } else {
            ("NO RESOLVER".to_owned(), Tone::Dim, false)
        };
    };
    (server.to_string(), Tone::Sub, is_stub_resolver(server))
}

/// N1: the LINK & ROUTE `RESOLVERS` row token — the deduped resolver IPs
/// (order preserved), each loopback server carrying the quiet ` (STUB)`
/// cue; the honest dim diagnosis when nothing was sampled or no resolver
/// is configured. Pure — unit-testable without a context.
pub fn resolvers_token(timings: &[DnsTiming]) -> (String, Tone) {
    let mut servers: Vec<String> = Vec::new();
    for timing in timings {
        let Some(server) = timing.server else {
            continue;
        };
        let token = if is_stub_resolver(server) {
            format!("{server} (STUB)")
        } else {
            server.to_string()
        };
        if !servers.contains(&token) {
            servers.push(token);
        }
    }
    if servers.is_empty() {
        return if timings.is_empty() {
            ("NOT RUN".to_owned(), Tone::Dim)
        } else {
            ("NO RESOLVER".to_owned(), Tone::Dim)
        };
    }
    (servers.join(" · "), Tone::Sub)
}

/// N1: the PATH HOPS micro header — `PATH TO <target> · <N> HOPS` over a
/// ran trace (the trace's own destination + its honest hop count); the
/// lane's target alone before the first run / on an unsupported platform
/// (never a fabricated hop count).
pub fn path_header(trace: Option<&TraceReport>, target: &str) -> String {
    let target = match trace {
        Some(TraceReport::Ran { target, .. }) => target.to_string(),
        _ => {
            if target.is_empty() {
                "—".to_owned()
            } else {
                target.to_owned()
            }
        }
    };
    match trace {
        Some(TraceReport::Ran { hops, .. }) if !hops.is_empty() => {
            format!("PATH TO {target} · {} HOPS", hops.len())
        }
        _ => format!("PATH TO {target}"),
    }
}

/// N1: the honest dim state for the PATH HOPS body when no ladder can
/// render — `NOT RUN` before the first probe (and an empty ladder),
/// `UNAVAILABLE` on the off-platform degrade; `None` when a ran trace
/// with hops gives the ladder its rows.
pub fn path_state_token(trace: Option<&TraceReport>) -> Option<&'static str> {
    match trace {
        None => Some("NOT RUN"),
        Some(TraceReport::Unsupported { .. }) => Some("UNAVAILABLE"),
        Some(TraceReport::Ran { hops, .. }) if hops.is_empty() => Some("NOT RUN"),
        Some(TraceReport::Ran { .. }) => None,
    }
}

/// The DNS fork bridge's inline value token + tone — the exact same
/// grammar as the chain bridges: a clean `NOERROR` resolves to `X.X MS`
/// at [`Tone::Sub`]; `TIMEOUT` / `SERVFAIL` / `REFUSED` / `NO RESOLVER`
/// are [`Tone::Broken`] (the fork's only red — the main physical chain
/// stays solid white); other rcodes and socket errors stay monochrome
/// (outcomes, never a second alarm); before the first probe `NOT RUN` at
/// [`Tone::Dim`].
pub fn dns_bridge_token(timings: &[DnsTiming]) -> (String, Tone) {
    let Some(timing) = timings.first() else {
        return ("NOT RUN".to_owned(), Tone::Dim);
    };
    match &timing.outcome {
        DnsOutcome::Answered { rtt, rcode, .. } => {
            let label = rcode_label(*rcode);
            match *rcode {
                2 | 5 => (label.to_owned(), Tone::Broken), // SERVFAIL / REFUSED
                0 => (format!("{:.1} MS", rtt.as_secs_f64() * 1000.0), Tone::Sub),
                _ => (label.to_owned(), Tone::Sub),
            }
        }
        DnsOutcome::Timeout => ("TIMEOUT".to_owned(), Tone::Broken),
        DnsOutcome::NoResolver => ("NO RESOLVER".to_owned(), Tone::Broken),
        DnsOutcome::Err(_) => ("ERR".to_owned(), Tone::Dim),
    }
}
