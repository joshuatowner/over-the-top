//! UN3: hand-rolled UDP resolver-query timing (NP2 §1.2) — the stdlib-only
//! DNS lane. **This row is DNS timing, never internet latency** (NP2 iron
//! rule 4): it measures the resolver hop (send → first response byte),
//! not an end-to-end reachability verdict.
//!
//! - **Zero deps:** a 12-byte-header + question query, `sendto` on an
//!   ephemeral UDP socket, a bounded read window, and a defensive response
//!   parser (ID echo check, rcode + ANCOUNT, A/AAAA rdata). No
//!   `hickory`/`dns-parser` crate — `std::net::UdpSocket` only.
//! - **Honesty chips (NP2 §1.2):** a loopback resolver is a **stub**
//!   ([`is_stub_resolver`] — systemd-resolved `127.0.0.53`, Docker
//!   `127.0.0.11`, dnsmasq); its timing measures the stub, not the
//!   upstream, and a caching stub's sub-ms repeats are not upstream
//!   health. `TIMEOUT` is a distinct state from the `NXDOMAIN`/`SERVFAIL`
//!   rcodes — rcodes are outcomes, never errors to hide.
//! - **No resolver** → [`DnsOutcome::NoResolver`]: the row stays as the
//!   diagnosis (NP2 §5 rule 3), never a fabricated server.
//!
//! Pure builders/parsers are fixture-tested anywhere; only the live
//! `query` touches the network, and every read is bounded by `timeout`
//! (the `PING_TIMEOUT` never-hangs contract).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Resolver-query families the DIAG card times (qtype 1 / 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DnsKind {
    /// A — IPv4 address query (qtype 1, 4-byte rdata).
    A,
    /// AAAA — IPv6 address query (qtype 28, 16-byte rdata).
    Aaaa,
}

impl DnsKind {
    /// The DNS query type code (wire, big-endian).
    fn qtype(self) -> u16 {
        match self {
            DnsKind::A => 1,
            DnsKind::Aaaa => 28,
        }
    }
}

/// Outcome of one bounded resolver query.
#[derive(Debug, Clone, PartialEq)]
pub enum DnsOutcome {
    /// The resolver answered within the window: `rcode` (0 = NOERROR,
    /// 3 = NXDOMAIN, 2 = SERVFAIL, …), the answer count, any parsed
    /// A/AAAA addresses, and the round-trip time.
    Answered {
        /// DNS response code (low nibble of the flags word).
        rcode: u8,
        /// ANCOUNT — answers in the response.
        answers: u16,
        /// Parsed A/AAAA rdata (up to [`MAX_ANSWERS`]; honest subset).
        addresses: Vec<IpAddr>,
        /// Send → first-response-byte round-trip.
        rtt: Duration,
    },
    /// No response within the bounded window — a distinct state from any
    /// rcode (NP2 §1.2: `TIMEOUT` is never dressed as `NXDOMAIN`).
    Timeout,
    /// Socket/send/receive failure, carrying the honest reason.
    Err(String),
    /// No `nameserver` is configured — the row stays as the diagnosis
    /// (NP2 §5 rule 3), never a fabricated resolver.
    NoResolver,
}

/// One resolver-query timing sample for the DIAG card.
#[derive(Debug, Clone, PartialEq)]
pub struct DnsTiming {
    /// The resolver queried; `None` when none is configured
    /// ([`DnsOutcome::NoResolver`]).
    pub server: Option<IpAddr>,
    /// The family queried.
    pub kind: DnsKind,
    /// The honest outcome.
    pub outcome: DnsOutcome,
}

/// Cap on parsed answer records (the card lists a handful; a 100-answer
/// response must never allocate unboundedly).
const MAX_ANSWERS: u16 = 4;
/// Default per-query read window (the `PING_TIMEOUT` bound pattern).
const DEFAULT_DNS_TIMEOUT: Duration = Duration::from_secs(2);

/// Honest rcode label (NP2 iron rule 4: rcode states are outcomes, not
/// errors to hide). Unknown codes degrade to `RCODE?`, never a guess.
pub fn rcode_label(rcode: u8) -> &'static str {
    match rcode {
        0 => "NOERROR",
        1 => "FORMERR",
        2 => "SERVFAIL",
        3 => "NXDOMAIN",
        4 => "NOTIMP",
        5 => "REFUSED",
        _ => "RCODE?",
    }
}

/// A loopback resolver is a **stub** (systemd-resolved `127.0.0.53`,
/// Docker embedded DNS `127.0.0.11`, dnsmasq): its timing measures the
/// stub, not the upstream (NP2 §1.2 `STUB` chip). The UI dims the chip;
/// the core only reports the fact.
pub fn is_stub_resolver(server: IpAddr) -> bool {
    server.is_loopback()
}

/// Parse `/etc/resolv.conf` text into its `nameserver` list (deduped,
/// order preserved). Comments and malformed lines drop; a `nameserver`
/// cell must parse as an [`IpAddr`] or it is skipped (honest, never a
/// guess). Pure — fixture-testable, no filesystem.
pub fn parse_resolv_conf(text: &str) -> Vec<IpAddr> {
    let mut servers: Vec<IpAddr> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("nameserver") else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with(|c: char| c.is_whitespace()) {
            continue; // `nameserverfoo` — not the keyword
        }
        if let Ok(ip) = rest.trim().parse::<IpAddr>() {
            if !servers.contains(&ip) {
                servers.push(ip);
            }
        }
    }
    servers
}

/// Build one DNS query packet: 12-byte header (RD=1, QDCOUNT=1) + the
/// label-encoded QNAME + QTYPE/QCLASS. `None` for an empty/over-long
/// label or an over-long total name (defensive — the resolver would
/// FORMERR it anyway). Pure, no I/O.
pub fn build_dns_query(id: u16, name: &str, kind: DnsKind) -> Option<Vec<u8>> {
    let name = name.strip_suffix('.').unwrap_or(name); // tolerate an FQDN dot
    let mut qname = Vec::new();
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        qname.push(label.len() as u8);
        qname.extend_from_slice(label.as_bytes());
    }
    if qname.is_empty() || qname.len() > 253 {
        return None;
    }
    qname.push(0); // root terminator
    let mut packet = Vec::with_capacity(12 + qname.len() + 4);
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&0x0100u16.to_be_bytes()); // flags: RD=1
    packet.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    packet.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT
    packet.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    packet.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    packet.extend_from_slice(&qname);
    packet.extend_from_slice(&kind.qtype().to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes()); // QCLASS: IN
    Some(packet)
}

/// A parsed DNS response: the echoed ID, the rcode, the answer count, and
/// any A/AAAA addresses pulled from the answer section.
#[derive(Debug, Clone, PartialEq)]
pub struct DnsResponse {
    /// The echoed query ID (the parser rejects a mismatch).
    pub id: u16,
    /// The response code (low nibble of the flags word).
    pub rcode: u8,
    /// ANCOUNT — total answers in the response.
    pub answers: u16,
    /// Parsed A/AAAA rdata matching `kind` (up to [`MAX_ANSWERS`]).
    pub addresses: Vec<IpAddr>,
}

/// Parse a DNS response packet, verifying the ID echo against `id`. `None`
/// on a short/malformed packet or an ID mismatch (not our response —
/// never trust it). Pure, no I/O.
pub fn parse_dns_response(id: u16, packet: &[u8], kind: DnsKind) -> Option<DnsResponse> {
    if packet.len() < 12 {
        return None;
    }
    let resp_id = u16::from_be_bytes([packet[0], packet[1]]);
    if resp_id != id {
        return None; // ID mismatch — drop, never trust a stray response
    }
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    let qdcount = u16::from_be_bytes([packet[4], packet[5]]);
    let answers = u16::from_be_bytes([packet[6], packet[7]]);
    let pos = skip_questions(packet, 12, qdcount)?;
    let addresses = parse_answers(packet, pos, kind, answers);
    Some(DnsResponse {
        id: resp_id,
        rcode: (flags & 0x0F) as u8,
        answers,
        addresses,
    })
}

/// Skip `qdcount` question sections (name + QTYPE + QCLASS), returning the
/// offset of the first answer RR.
fn skip_questions(packet: &[u8], mut pos: usize, qdcount: u16) -> Option<usize> {
    for _ in 0..qdcount {
        pos = skip_name(packet, pos)?;
        pos = pos.checked_add(4)?; // QTYPE + QCLASS
        if pos > packet.len() {
            return None;
        }
    }
    Some(pos)
}

/// Skip one DNS name at `pos` (length-prefixed labels, or a `0xC0`
/// compression pointer that ends the name). A loop guard bounds a
/// malformed/cyclic packet. Returns the offset just past the name.
fn skip_name(packet: &[u8], mut pos: usize) -> Option<usize> {
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 128 || pos >= packet.len() {
            return None;
        }
        let len = packet[pos] as usize;
        if len == 0 {
            return Some(pos + 1); // root terminator
        }
        if len & 0xC0 == 0xC0 {
            return (pos + 2 <= packet.len()).then_some(pos + 2); // pointer ends name
        }
        pos = pos.checked_add(1 + len)?;
        if pos > packet.len() {
            return None;
        }
    }
}

/// Parse up to `answers.min(MAX_ANSWERS)` answer RRs at `pos`, collecting
/// the A/AAAA rdata matching `kind`. Malformed RRs stop the walk (the
/// honest subset — never a panic, never an unbounded allocation).
fn parse_answers(packet: &[u8], mut pos: usize, kind: DnsKind, answers: u16) -> Vec<IpAddr> {
    let mut out = Vec::new();
    for _ in 0..answers.min(MAX_ANSWERS) {
        let Some(name_end) = skip_name(packet, pos) else {
            break;
        };
        let Some((rtype, rdata, next)) = read_rr(packet, name_end) else {
            break;
        };
        if rtype == kind.qtype() {
            if let Some(addr) = parse_rdata(rdata) {
                out.push(addr);
            }
        }
        pos = next;
    }
    out
}

/// Read one RR header at `pos` (TYPE, CLASS, TTL, RDLENGTH, RDATA) →
/// `(rtype, rdata, next_pos)`. `None` when the header or rdata overruns
/// the packet (defensive — a truncated response drops the rest).
fn read_rr(packet: &[u8], pos: usize) -> Option<(u16, &[u8], usize)> {
    if pos + 10 > packet.len() {
        return None;
    }
    let rtype = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
    let rdlength = u16::from_be_bytes([packet[pos + 8], packet[pos + 9]]) as usize;
    let rdata_start = pos + 10;
    let rdata_end = rdata_start.checked_add(rdlength)?;
    if rdata_end > packet.len() {
        return None;
    }
    Some((rtype, &packet[rdata_start..rdata_end], rdata_end))
}

/// Parse A (4-byte) / AAAA (16-byte) rdata; any other length → `None`
/// (the family is the length arbiter — honest, never a guess).
fn parse_rdata(rdata: &[u8]) -> Option<IpAddr> {
    match rdata.len() {
        4 => {
            let octets: [u8; 4] = rdata.try_into().ok()?;
            Some(IpAddr::V4(Ipv4Addr::from(octets)))
        }
        16 => {
            let octets: [u8; 16] = rdata.try_into().ok()?;
            Some(IpAddr::V6(Ipv6Addr::from(octets)))
        }
        _ => None,
    }
}

/// A bounded UDP resolver-timing probe over a configured server list.
#[derive(Debug, Clone)]
pub struct DnsProbe {
    servers: Vec<IpAddr>,
    timeout: Duration,
    id: u16,
}

impl DnsProbe {
    /// Build from `/etc/resolv.conf` (Linux/macOS); a missing/unreadable
    /// file yields an empty server list → [`DnsOutcome::NoResolver`]
    /// (the Windows `GetNetworkParams` lane is P3 scope).
    pub fn from_resolv_conf() -> Self {
        let text = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        Self::with_timeout(parse_resolv_conf(&text), DEFAULT_DNS_TIMEOUT)
    }

    /// Build over an explicit server list + read window.
    pub fn with_timeout(servers: Vec<IpAddr>, timeout: Duration) -> Self {
        Self {
            servers,
            timeout,
            id: seed_id(),
        }
    }

    /// The configured resolver servers (empty → the UI renders the
    /// `NO RESOLVER` chip; the row itself stays, NP2 §5 rule 3).
    pub fn servers(&self) -> &[IpAddr] {
        &self.servers
    }

    /// Time one query against the first configured server. Every read is
    /// bounded by the probe's `timeout`; a dead resolver surfaces as
    /// [`DnsOutcome::Timeout`], never a hang or a fabricated latency.
    pub fn query(&mut self, name: &str, kind: DnsKind) -> DnsTiming {
        let Some(server) = self.servers.first().copied() else {
            return DnsTiming {
                server: None,
                kind,
                outcome: DnsOutcome::NoResolver,
            };
        };
        let outcome = self.query_server(server, name, kind);
        DnsTiming {
            server: Some(server),
            kind,
            outcome,
        }
    }

    /// One bounded send → recv → parse against `server`.
    fn query_server(&self, server: IpAddr, name: &str, kind: DnsKind) -> DnsOutcome {
        let id = self.id.wrapping_add(1);
        let Some(query) = build_dns_query(id, name, kind) else {
            return DnsOutcome::Err("invalid query name".to_owned());
        };
        let bind = if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = match UdpSocket::bind(bind) {
            Ok(socket) => socket,
            Err(err) => return DnsOutcome::Err(err.to_string()),
        };
        let _ = socket.set_read_timeout(Some(self.timeout));
        // RTT spans send → first response byte (the resolver hop), so the
        // clock starts here, before the send.
        let started = Instant::now();
        if let Err(err) = socket.send_to(&query, (server, 53)) {
            return DnsOutcome::Err(err.to_string());
        }
        self.recv_and_parse(&socket, id, kind, started)
    }

    /// Bounded read + response parse; a read timeout is the honest
    /// [`DnsOutcome::Timeout`], never a zero-millisecond success.
    fn recv_and_parse(
        &self,
        socket: &UdpSocket,
        id: u16,
        kind: DnsKind,
        started: Instant,
    ) -> DnsOutcome {
        let mut buf = [0u8; 512];
        match socket.recv(&mut buf) {
            Ok(n) => match parse_dns_response(id, &buf[..n], kind) {
                Some(resp) => DnsOutcome::Answered {
                    rcode: resp.rcode,
                    answers: resp.answers,
                    addresses: resp.addresses,
                    rtt: started.elapsed(),
                },
                None => DnsOutcome::Err("malformed or mismatched DNS response".to_owned()),
            },
            Err(err) if is_timeout(&err) => DnsOutcome::Timeout,
            Err(err) => DnsOutcome::Err(err.to_string()),
        }
    }
}

/// A read-window expiry on Linux surfaces as `WouldBlock` (and `TimedOut`
/// on some platforms); both are the honest `Timeout` state.
fn is_timeout(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// Seed the query ID from the clock's sub-second nanos (any value works —
/// the parser verifies the echo, so collisions across queries are fine).
fn seed_id() -> u16 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u16)
        .unwrap_or(0x4F54)
}
