//! Linux `/proc/net/{tcp,tcp6,udp,udp6}` reader: the defensive row
//! parser + the own-user fd-walk join (GN1, E15 §2.1).
//!
//! Pure `std::fs` text reads — zero shell, zero new crates. Parsing is
//! platform-agnostic std code over the table text (fixture-testable
//! anywhere); only the provider's real-path entry is
//! `cfg(target_os = "linux")` — non-Linux samples no rows.

// Off-Linux the stub provider below is the only production consumer, so
// the portable table parsers (fixture-tested by `procfs_tests` on every
// OS, ready for the E15 §2.2/§2.3 phase-3 Win/mac ports) have no
// production caller there — the scoped allow keeps `clippy -D warnings`
// green on Windows/macOS without gating the parsers out of the
// cross-platform test runs (PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[cfg(target_os = "linux")]
use super::sort_socket_rows;
use super::{Proto, SocketProvider, SocketRow, SocketState};

/// The kernel's socket tables (world-readable, no privileges — E15 §2.1).
#[cfg(target_os = "linux")]
const PROC_TCP: &str = "/proc/net/tcp";
#[cfg(target_os = "linux")]
const PROC_TCP6: &str = "/proc/net/tcp6";
#[cfg(target_os = "linux")]
const PROC_UDP: &str = "/proc/net/udp";
#[cfg(target_os = "linux")]
const PROC_UDP6: &str = "/proc/net/udp6";

/// Socket table backed by `/proc/net` + the own-user `/proc/<pid>/fd`
/// walk (GN1).
///
/// Zero shell, zero new crates. Non-Linux platforms return an empty row
/// list cleanly for now (Windows/macOS ports are E15 §2.2/§2.3 phase-3
/// scope: `GetExtendedTcpTable` / `proc_pidfdinfo`).
pub struct ProcNetSockets;

#[cfg(target_os = "linux")]
impl SocketProvider for ProcNetSockets {
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        // (row, inode) pairs: the inode keys the fd walk, then drops —
        // `SocketRow` carries no inode (E15 §5 sketch).
        let mut raw = Vec::new();
        for (path, proto, udp) in [
            (PROC_TCP, Proto::Tcp, false),
            (PROC_TCP6, Proto::Tcp, false),
            (PROC_UDP, Proto::Udp, true),
            (PROC_UDP6, Proto::Udp, true),
        ] {
            let table = std::fs::read_to_string(path).unwrap_or_default();
            raw.extend(parse_net_table(&table, proto, udp));
        }
        let owners = super::owner::inode_owners();
        let mut names: HashMap<u32, Option<String>> = HashMap::new();
        let mut rows: Vec<SocketRow> = raw
            .into_iter()
            .map(|(mut row, inode)| {
                row.pid = inode.and_then(|i| owners.get(&i).copied());
                if let Some(pid) = row.pid {
                    row.proc_name = names
                        .entry(pid)
                        .or_insert_with(|| super::owner::process_name(pid))
                        .clone();
                }
                row
            })
            .collect();
        sort_socket_rows(&mut rows);
        rows
    }
}

#[cfg(not(target_os = "linux"))]
impl SocketProvider for ProcNetSockets {
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        Vec::new()
    }
}

/// Parse one whole socket table into `(row, inode)` pairs. The header
/// row fails the address parse and drops out naturally; the kernel's
/// row order is preserved (the provider sorts for determinism).
pub(super) fn parse_net_table(
    table: &str,
    proto: Proto,
    udp: bool,
) -> Vec<(SocketRow, Option<u64>)> {
    table
        .lines()
        .filter_map(|line| parse_socket_line(line, proto, udp))
        .collect()
}

/// Parse one socket-table row. Column layout — host-verified identical
/// across all four tables on kernel 7.3 (and per the 2020-era tables
/// E15 §2.1/§8 cites; the UDP tables carry the same `st` anchor, its
/// value being TCP-state noise):
///
/// `sl: local rem st tx:rx tr:tm retrnsmt uid timeout inode [extras…]`
///
/// Defensive contract: the row needs ≥ 10 tokens, well-formed
/// `hex:port` local + remote cells, and a two-hex-digit `st` anchor —
/// a drifted column layout fails the anchor and drops instead of
/// misparsing. `uid`/`inode` degrade per field (E10 rule 1:
/// unparseable → `None`, row kept). Junk/header rows drop, never panic.
pub(super) fn parse_socket_line(
    line: &str,
    proto: Proto,
    udp: bool,
) -> Option<(SocketRow, Option<u64>)> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 10 {
        return None;
    }
    let (laddr, lport) = parse_addr_port(cols[1])?;
    let (raddr, rport) = parse_addr_port(cols[2])?;
    if !is_hex_pair(cols[3]) {
        return None; // `st` layout anchor — drift drops, never misparses
    }
    let state = if udp {
        SocketState::Udp
    } else {
        tcp_state(cols[3])
    };
    let uid = cols[7].parse().ok(); // degrade: unparseable uid → None
    let inode = cols[9].parse().ok(); // degrade: unresolvable owner join
                                      // Unspecified remote (LISTEN / idle UDP): the kernel prints
                                      // `0.0.0.0:0` / `:::0` → `None` per the E15 §5 sketch.
    let remote = (!is_unspecified(raddr, rport)).then_some((raddr, rport));
    Some((
        SocketRow {
            proto,
            laddr,
            lport,
            raddr: remote.map(|(a, _)| a),
            rport: remote.map(|(_, p)| p),
            state,
            uid,
            pid: None, // joined by the provider's fd walk
            proc_name: None,
        },
        inode,
    ))
}

/// Parse one `ADDR:PORT` cell (the E15 §2.1 traps): the address hex is
/// the kernel's memory-order bytes — IPv4 one 32-bit word, IPv6 four —
/// each word read big-endian from the text and written back in native
/// order (the portable little-endian undo; the target is x86_64 LE).
/// The port is already host order (the kernel applies `ntohs` before
/// printing) → plain hex `u16`, ≤ 4 digits. Anything malformed →
/// `None` (header tokens, odd lengths, non-hex, oversized ports).
pub(super) fn parse_addr_port(cell: &str) -> Option<(IpAddr, u16)> {
    let (hex, port) = cell.split_once(':')?;
    if !is_hex(port) || port.len() > 4 {
        return None;
    }
    let port = u16::from_str_radix(port, 16).ok()?;
    let bytes = decode_hex(hex)?;
    match bytes.len() {
        4 => {
            let word: [u8; 4] = bytes.try_into().ok()?;
            Some((
                IpAddr::V4(Ipv4Addr::from(u32::from_be_bytes(word).to_ne_bytes())),
                port,
            ))
        }
        16 => {
            let mut out = [0u8; 16];
            for (word, slot) in bytes.chunks(4).zip(out.chunks_mut(4)) {
                let value = u32::from_be_bytes(word.try_into().ok()?);
                slot.copy_from_slice(&value.to_ne_bytes());
            }
            Some((IpAddr::V6(Ipv6Addr::from(out)), port))
        }
        _ => None,
    }
}

/// Kernel `st` hex code → [`SocketState`]: the canonical `01`–`0B`
/// set; anything else (a well-formed but unknown code) →
/// [`SocketState::Unknown`] — the row stays, the state degrades.
fn tcp_state(code: &str) -> SocketState {
    match code {
        "01" => SocketState::Established,
        "02" => SocketState::SynSent,
        "03" => SocketState::SynRecv,
        "04" => SocketState::FinWait1,
        "05" => SocketState::FinWait2,
        "06" => SocketState::TimeWait,
        "07" => SocketState::Close,
        "08" => SocketState::CloseWait,
        "09" => SocketState::LastAck,
        "0A" | "0a" => SocketState::Listen,
        "0B" | "0b" => SocketState::Closing,
        _ => SocketState::Unknown,
    }
}

/// The unspecified-remote rule: `0.0.0.0:0` / `:::0` means LISTEN or
/// idle UDP — no remote endpoint (E15 §5 `None` contract). `pub(super)`
/// for CG5's Win/mac ports (the same rule, their row decoders).
pub(super) fn is_unspecified(addr: IpAddr, port: u16) -> bool {
    port == 0
        && match addr {
            IpAddr::V4(v4) => v4.is_unspecified(),
            IpAddr::V6(v6) => v6.is_unspecified(),
        }
}

/// Exactly two ASCII hex digits — the `st` layout anchor.
fn is_hex_pair(s: &str) -> bool {
    s.len() == 2 && is_hex(s)
}

/// Non-empty ASCII hex digits (ports, address words, state anchors).
fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Decode an even-length ASCII hex string to bytes; `None` on odd
/// length or any non-hexdigit character.
fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
        i += 2;
    }
    Some(out)
}
