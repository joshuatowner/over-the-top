//! UN3: default-gateway discovery (NP2 §1.1) — the zero-dep extension of
//! the shipped `/proc/net/route` interface-only parser into a full
//! gateway card source, plus the honest IPv6 lane.
//!
//! - **IPv4:** `/proc/net/route` (world-readable) — the shipped
//!   [`parse_default_route`](crate::network) already matches Destination
//!   `00000000` and keeps the interface; this extends the same table read
//!   to **column 3 (Gateway), little-endian hex** (`FE01A8C0` →
//!   `192.168.1.254`, host-verified 2026-12-22). A `00000000` gateway on
//!   a default row is an **on-link** default — `gateway: None`, never
//!   `0.0.0.0`.
//! - **IPv6:** `/proc/net/ipv6_route` — the next-hop hex column is
//!   **big-endian text** (the opposite byte order of the v4 file) and RA
//!   defaults carry **link-local** next-hops that need the interface
//!   scope-id, so the row carries `(next_hop, iface)` together (never a
//!   bare `fe80::`). The kernel prints an all-zero next-hop for the null
//!   entry (metric `ffffffff` on `lo`) — unspecified next-hops never
//!   count as a gateway. **No `::/0` row → `None` → the UI renders the
//!   honest `NO V6 DEFAULT` state, never a synthesized gateway** (NP2
//!   §1.1(c): the research host had exactly that shape).
//!
//! Pure parsers over the table text (fixture-testable anywhere, no
//! filesystem); the live readers are thin `std::fs` wrappers. Malformed
//! rows drop, never panic (the E15 §2.1 defensive-parse contract).

use std::net::{Ipv4Addr, Ipv6Addr};

/// The IPv4 default route: the egress interface + its gateway.
///
/// `gateway: None` is an **on-link** default (no next-hop router — the
/// destination is directly attached); the UI renders the interface alone,
/// never `0.0.0.0`. [`DefaultRoute`] only exists when a real
/// `Destination == 00000000` row does — no row means no default route at
/// all and the GATEWAY row stays hidden (NP2 §5 rule 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultRoute {
    /// Egress interface name (`Iface` column).
    pub iface: String,
    /// Next-hop gateway; `None` = on-link default (never `0.0.0.0`).
    pub gateway: Option<Ipv4Addr>,
}

/// The IPv6 default route (`::/0`): next-hop + interface together.
///
/// The two always travel as a pair: RA-derived v6 defaults use
/// **link-local** next-hops whose scope is the interface (NP2 §1.1(c) —
/// never render a bare `fe80::` without it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultRouteV6 {
    /// Egress interface name (last column of the route row).
    pub iface: String,
    /// `::/0` next-hop (big-endian hex decode — never unspecified).
    pub next_hop: Ipv6Addr,
}

/// Parse a `/proc/net/route` table into the IPv4 default route (NP2
/// §1.1). First `Destination == 00000000` row wins (the shipped
/// `parse_default_route`'s first-match rule); the Gateway column decodes
/// as **little-endian hex** (`FE01A8C0` → `192.168.1.254`), and
/// `00000000` degrades to the on-link `None` gateway. Header-only or
/// default-less tables → `None` (no default route — row hidden).
pub fn parse_default_route_v4(table: &str) -> Option<DefaultRoute> {
    table.lines().skip(1).find_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 || cols[1] != "00000000" {
            return None;
        }
        Some(DefaultRoute {
            iface: cols[0].to_owned(),
            gateway: decode_v4_gateway(cols[2]),
        })
    })
}

/// The little-endian hex Gateway column → [`Ipv4Addr`]; any malformed
/// cell → `None` (honest — never `0.0.0.0` dressed as a router). The
/// kernel prints the v4 word in host (little-endian) byte order, so the
/// FIRST hex pair is the LAST octet (`FE01A8C0` → `192.168.1.254`).
fn decode_v4_gateway(cell: &str) -> Option<Ipv4Addr> {
    if cell.len() != 8 || !cell.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let b = cell.as_bytes();
    let byte_at = |i: usize| -> Option<u8> {
        let hi = (b[i * 2] as char).to_digit(16)?;
        let lo = (b[i * 2 + 1] as char).to_digit(16)?;
        Some((hi * 16 + lo) as u8)
    };
    let octets = [byte_at(3)?, byte_at(2)?, byte_at(1)?, byte_at(0)?];
    let gw = Ipv4Addr::from(octets);
    // `00000000` is the on-link default (no next-hop router) — an
    // unspecified address is never a gateway, so it degrades to `None`.
    (!gw.is_unspecified()).then_some(gw)
}

/// Parse a `/proc/net/ipv6_route` table into the IPv6 default route (NP2
/// §1.1). Columns (host-verified 2026-12-22):
/// `dst(32hex) dst_len src(32hex) src_len next_hop(32hex) metric(8hex)
/// … iface` — the `::/0` row is `dst` all-zeros with `dst_len == 00`.
/// The next-hop hex is **big-endian** (opposite of the v4 file); the
/// kernel's null entry carries an all-zero next-hop and never counts.
/// Among real `::/0` rows the **lowest metric** wins; no usable row →
/// `None` → the honest `NO V6 DEFAULT` state.
pub fn parse_default_route_v6(table: &str) -> Option<DefaultRouteV6> {
    let mut best: Option<(u32, DefaultRouteV6)> = None;
    for row in table.lines().filter_map(parse_v6_row) {
        let better = match &best {
            Some((best_metric, _)) => row.0 < *best_metric,
            None => true,
        };
        if better {
            best = Some(row);
        }
    }
    best.map(|(_, route)| route)
}

/// One candidate `::/0` row → `(metric, route)`; non-default rows,
/// malformed rows and unspecified next-hops (the kernel null entry) drop.
fn parse_v6_row(line: &str) -> Option<(u32, DefaultRouteV6)> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 6 {
        return None;
    }
    let (dst, dst_len, next_hop, metric, iface) =
        (cols[0], cols[1], cols[4], cols[5], cols[cols.len() - 1]);
    if !dst.bytes().all(|b| b == b'0') || dst_len != "00" {
        return None;
    }
    let next_hop = decode_v6_big_endian(next_hop)?;
    if next_hop.is_unspecified() {
        return None; // the kernel null entry — never a gateway
    }
    let metric = u32::from_str_radix(metric, 16).ok()?;
    Some((
        metric,
        DefaultRouteV6 {
            iface: iface.to_owned(),
            next_hop,
        },
    ))
}

/// Big-endian 32-hex-digit cell → [`Ipv6Addr`] (NP2 §1.1(a): the v6
/// route file prints network-order hex, the opposite of the v4 file).
fn decode_v6_big_endian(cell: &str) -> Option<Ipv6Addr> {
    if cell.len() != 32 || !cell.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let b = cell.as_bytes();
    let mut bytes = [0u8; 16];
    for (i, slot) in bytes.iter_mut().enumerate() {
        let hi = (b[i * 2] as char).to_digit(16)?;
        let lo = (b[i * 2 + 1] as char).to_digit(16)?;
        *slot = (hi * 16 + lo) as u8;
    }
    Some(Ipv6Addr::from(bytes))
}

/// Live read: the IPv4 default route — `/proc/net/route` on Linux, BSD
/// `NET_RT_DUMP` sysctl on macOS. Unreadable or default-less → `None`
/// (the GATEWAY row degrades honestly, never `0.0.0.0`).
#[cfg(target_os = "linux")]
pub fn live_default_route_v4() -> Option<DefaultRoute> {
    let table = std::fs::read_to_string("/proc/net/route").ok()?;
    parse_default_route_v4(&table)
}

/// macOS live read: the IPv4 default route from the BSD `NET_RT_DUMP`
/// routing table (`crate::network::default_route_v4`, zero shell).
#[cfg(target_os = "macos")]
pub fn live_default_route_v4() -> Option<DefaultRoute> {
    let (iface, gateway) = crate::network::default_route_v4()?;
    Some(DefaultRoute { iface, gateway })
}

/// Non-Linux/non-macOS fallback: no default-route table reader yet.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn live_default_route_v4() -> Option<DefaultRoute> {
    None
}

/// Live read: the IPv6 default route from `/proc/net/ipv6_route`.
/// Unreadable or `::/0`-less → `None` → the UI renders `NO V6 DEFAULT`
/// (NP2 §1.1(c)/§5 rule 5 — never a synthesized gateway).
pub fn live_default_route_v6() -> Option<DefaultRouteV6> {
    let table = std::fs::read_to_string("/proc/net/ipv6_route").ok()?;
    parse_default_route_v6(&table)
}
