//! Ping / HTTP reachability probes (v1 `src/ts/backend/network.ts`:
//! `si.inetLatency` + `si.inetChecksite`).
//!
//! Traits stay sync and graceful: every failure (missing raw-socket
//! privilege, DNS, TLS, timeout, offline) surfaces as an `Err` variant —
//! v1's web probe already degrades to `{ latency: -1, responseCode: 599 }`
//! while its ping probe has no failure handling at all ("TODO what about
//! fail??"), so v2 makes failure explicit for the status badges (T28).

use std::net::{IpAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Outcome of one ICMP probe (v1 `PingUpdate { latency? }`).
#[derive(Debug, Clone, PartialEq)]
pub enum PingResult {
    /// Reply received; round-trip time in milliseconds.
    Ok { latency_ms: f64 },
    /// Probe failed (unreachable host, no raw-socket privilege, ...).
    Err(String),
}

/// Outcome of one HTTP(S) check (v1 `WebUpdate { latency?, responseCode }`).
#[derive(Debug, Clone, PartialEq)]
pub enum WebResult {
    /// Response received: latency in ms + HTTP status code.
    Ok { latency_ms: f64, status: u16 },
    /// Check failed (DNS, TLS, timeout, offline, ...).
    Err(String),
}

/// ICMP latency probe. Implementations must never panic or block forever.
pub trait PingProbe {
    /// Probe `target` (IPv4/IPv6 literal or hostname).
    fn ping(&mut self, target: &str) -> PingResult;
}

/// HTTP(S) reachability probe. Implementations must never panic or block forever.
pub trait HttpProbe {
    /// GET `url`; reports latency + status, or a graceful error.
    fn check(&mut self, url: &str) -> WebResult;
}

/// Resolve a probe target to an IP literal; hostnames go through the system
/// resolver (blocking on the caller's poll thread — never a subprocess).
fn resolve_target_ip(target: &str) -> Option<IpAddr> {
    if let Ok(ip) = target.parse::<IpAddr>() {
        return Some(ip);
    }
    let addrs: Vec<IpAddr> = (target, 0u16)
        .to_socket_addrs()
        .ok()?
        .map(|a| a.ip())
        .collect();
    // Prefer IPv4 (v1 probes a single IP); any resolved family is acceptable.
    addrs
        .iter()
        .find(|ip| ip.is_ipv4())
        .copied()
        .or_else(|| addrs.into_iter().next())
}

/// Deterministic scripted probe: replays a fixed outcome sequence, cycling.
/// Used by tests and `--demo` so snapshots need no network access.
#[derive(Debug, Clone)]
pub struct MockPingProbe {
    script: Vec<PingResult>,
    idx: usize,
}

impl MockPingProbe {
    /// Plausible default script: ~11–16 ms replies with two unreachable rows,
    /// so both outcome states are exercised without network access.
    pub fn new() -> Self {
        Self::with_script(vec![
            PingResult::Ok { latency_ms: 12.4 },
            PingResult::Ok { latency_ms: 13.1 },
            PingResult::Ok { latency_ms: 11.8 },
            PingResult::Err("request timed out".to_string()),
            PingResult::Ok { latency_ms: 14.6 },
            PingResult::Ok { latency_ms: 12.9 },
            PingResult::Ok { latency_ms: 15.2 },
            PingResult::Err("network is unreachable".to_string()),
        ])
    }

    /// Build a probe replaying `script` (cycling; an empty script degrades
    /// every probe to `Err` rather than panicking on the modulo).
    pub fn with_script(script: Vec<PingResult>) -> Self {
        Self { script, idx: 0 }
    }
}

impl Default for MockPingProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl PingProbe for MockPingProbe {
    fn ping(&mut self, _target: &str) -> PingResult {
        if self.script.is_empty() {
            return PingResult::Err("mock ping script is empty".to_string());
        }
        let result = self.script[self.idx % self.script.len()].clone();
        self.idx += 1;
        result
    }
}

/// Deterministic scripted [`HttpProbe`] mirroring [`MockPingProbe`].
#[derive(Debug, Clone)]
pub struct MockHttpProbe {
    script: Vec<WebResult>,
    idx: usize,
}

impl MockHttpProbe {
    /// Plausible default script: HTTP 200 responses with one DNS-failure row.
    pub fn new() -> Self {
        Self::with_script(vec![
            WebResult::Ok {
                latency_ms: 48.2,
                status: 200,
            },
            WebResult::Ok {
                latency_ms: 52.7,
                status: 200,
            },
            WebResult::Ok {
                latency_ms: 45.9,
                status: 200,
            },
            WebResult::Ok {
                latency_ms: 61.3,
                status: 200,
            },
            WebResult::Err("dns lookup failed".to_string()),
        ])
    }

    /// Build a probe replaying `script` (cycling; an empty script degrades
    /// every check to `Err`).
    pub fn with_script(script: Vec<WebResult>) -> Self {
        Self { script, idx: 0 }
    }
}

impl Default for MockHttpProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpProbe for MockHttpProbe {
    fn check(&mut self, _url: &str) -> WebResult {
        if self.script.is_empty() {
            return WebResult::Err("mock http script is empty".to_string());
        }
        let result = self.script[self.idx % self.script.len()].clone();
        self.idx += 1;
        result
    }
}

/// Fixed ICMP identifier for this app's probes (arbitrary but stable).
const PING_IDENT: surge_ping::PingIdentifier = surge_ping::PingIdentifier(0x4F54);
/// Standard 8-byte echo payload, matching common ping tools.
const PING_PAYLOAD: [u8; 8] = *b"ott-poc!";

/// Real ICMP probe via `surge-ping` (v1 `si.inetLatency`). Owns a small
/// current-thread tokio runtime; a socket that cannot be opened (e.g. no
/// CAP_NET_RAW with `ping_group_range` disabled) fails construction, and
/// callers should fall back to [`MockPingProbe`].
pub struct SurgePingProbe {
    rt: tokio::runtime::Runtime,
    client: surge_ping::Client,
    seq: u16,
}

impl SurgePingProbe {
    /// Create the probe, opening the ICMP socket once. `Err` when neither a
    /// DGRAM nor a RAW socket can be created — a graceful, recoverable state.
    pub fn new() -> Result<Self, std::io::Error> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(std::io::Error::other)?;
        // `Client::new` spawns its receive task, so it needs a runtime context.
        let client =
            rt.block_on(async { surge_ping::Client::new(&surge_ping::Config::default()) })?;
        Ok(Self { rt, client, seq: 0 })
    }
}

impl PingProbe for SurgePingProbe {
    fn ping(&mut self, target: &str) -> PingResult {
        let Some(ip) = resolve_target_ip(target) else {
            return PingResult::Err(format!("cannot resolve probe target: {target}"));
        };
        self.seq = self.seq.wrapping_add(1);
        let ident = PING_IDENT;
        let seq = surge_ping::PingSequence(self.seq);
        // `Pinger::ping` carries its own 2s timeout, so this never hangs.
        let outcome = self.rt.block_on(async {
            let mut pinger = self.client.pinger(ip, ident).await;
            pinger.ping(seq, &PING_PAYLOAD).await
        });
        match outcome {
            Ok((_packet, rtt)) => PingResult::Ok {
                latency_ms: rtt.as_secs_f64() * 1000.0,
            },
            Err(err) => PingResult::Err(err.to_string()),
        }
    }
}

/// Real HTTP(S) probe via reqwest's blocking client (v1 `si.inetChecksite`).
/// Every failure — DNS, TLS, timeout, offline — degrades to `WebResult::Err`.
pub struct ReqwestHttpProbe {
    client: Option<reqwest::blocking::Client>,
}

impl ReqwestHttpProbe {
    /// Build the probe with a per-request timeout. A failed client build
    /// (extremely rare) degrades every check to `Err` instead of panicking.
    pub fn new(timeout: Duration) -> Self {
        Self {
            client: reqwest::blocking::Client::builder()
                .timeout(timeout)
                .build()
                .ok(),
        }
    }
}

impl HttpProbe for ReqwestHttpProbe {
    fn check(&mut self, url: &str) -> WebResult {
        let Some(client) = self.client.as_ref() else {
            return WebResult::Err("http client unavailable".to_string());
        };
        let started = Instant::now();
        match client.get(url).send() {
            Ok(response) => WebResult::Ok {
                latency_ms: started.elapsed().as_secs_f64() * 1000.0,
                status: response.status().as_u16(),
            },
            Err(err) => WebResult::Err(err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_ping_replays_script_and_wraps() {
        let mut probe = MockPingProbe::with_script(vec![
            PingResult::Ok { latency_ms: 1.0 },
            PingResult::Err("down".to_string()),
        ]);
        assert_eq!(probe.ping("8.8.8.8"), PingResult::Ok { latency_ms: 1.0 });
        assert_eq!(probe.ping("8.8.8.8"), PingResult::Err("down".to_string()));
        // Cycles back to the first row.
        assert_eq!(probe.ping("8.8.8.8"), PingResult::Ok { latency_ms: 1.0 });
    }

    /// Error fallback: failure rows surface verbatim instead of panicking or
    /// faking a latency.
    #[test]
    fn mock_probes_surface_error_rows() {
        let mut ping = MockPingProbe::with_script(vec![PingResult::Err("boom".to_string())]);
        assert_eq!(ping.ping("1.1.1.1"), PingResult::Err("boom".to_string()));

        let mut http = MockHttpProbe::with_script(vec![WebResult::Err("boom".to_string())]);
        assert_eq!(
            http.check("https://example.com"),
            WebResult::Err("boom".to_string())
        );

        // Empty scripts degrade gracefully rather than panicking on modulo.
        let mut empty_ping = MockPingProbe::with_script(vec![]);
        assert!(matches!(empty_ping.ping("x"), PingResult::Err(_)));
        let mut empty_http = MockHttpProbe::with_script(vec![]);
        assert!(matches!(empty_http.check("x"), WebResult::Err(_)));
    }

    #[test]
    fn mock_default_scripts_carry_both_outcome_states() {
        let mut ping = MockPingProbe::new();
        let mut saw_ok = false;
        let mut saw_err = false;
        for _ in 0..16 {
            match ping.ping("8.8.8.8") {
                PingResult::Ok { latency_ms } => {
                    assert!(latency_ms > 0.0 && latency_ms.is_finite());
                    saw_ok = true;
                }
                PingResult::Err(_) => saw_err = true,
            }
        }
        assert!(saw_ok && saw_err, "default script exercises both states");

        let mut http = MockHttpProbe::new();
        let mut saw_ok = false;
        let mut saw_err = false;
        for _ in 0..10 {
            match http.check("https://www.google.com/") {
                WebResult::Ok { status, .. } => {
                    assert_eq!(status, 200);
                    saw_ok = true;
                }
                WebResult::Err(_) => saw_err = true,
            }
        }
        assert!(saw_ok && saw_err, "default script exercises both states");
    }

    #[test]
    fn resolve_target_ip_accepts_literals_and_rejects_garbage() {
        assert_eq!(
            resolve_target_ip("8.8.8.8"),
            Some("8.8.8.8".parse::<IpAddr>().unwrap())
        );
        assert_eq!(
            resolve_target_ip("::1"),
            Some("::1".parse::<IpAddr>().unwrap())
        );
        assert_eq!(resolve_target_ip("not a valid target !!"), None);
    }

    /// Graceful fallback: either the ICMP socket opens (loopback ping must
    /// then succeed) or construction fails cleanly — never a panic, and the
    /// 2s internal timeout bounds every probe.
    #[test]
    fn surge_ping_probe_opens_socket_or_degrades_cleanly() {
        match SurgePingProbe::new() {
            Ok(mut probe) => match probe.ping("127.0.0.1") {
                PingResult::Ok { latency_ms } => {
                    assert!(latency_ms.is_finite() && latency_ms >= 0.0);
                }
                PingResult::Err(err) => {
                    panic!("loopback ping failed with the socket open: {err}");
                }
            },
            Err(_) => {
                // No CAP_NET_RAW / ping_group_range disabled: the app layer
                // falls back to MockPingProbe; nothing to assert beyond
                // "construction degraded gracefully".
            }
        }
    }

    /// Error fallback: an invalid URL degrades to `Err` without touching
    /// the network (deterministic, offline-safe).
    #[test]
    fn http_probe_invalid_url_degrades_to_err() {
        let mut probe = ReqwestHttpProbe::new(Duration::from_secs(5));
        assert!(matches!(probe.check("not a url"), WebResult::Err(_)));
    }
}
