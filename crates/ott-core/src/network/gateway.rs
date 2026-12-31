//! F6b §4.9: the IPv4 default-route gateway collector — the GATEWAY
//! row's value for the System Info sheet. Linux reads the
//! `/proc/net/route` Gateway column, macOS the `NET_RT_DUMP`
//! `RTA_GATEWAY` sockaddr (the [`super::route`] dump walk, whose
//! `pub(super)` seams exist for this sibling); Windows is a documented
//! v1 deferral (`GetIpForwardTable2` raw-FFI follow-up) → hard `None`.
//! Offline / no default route → `None`; never fabricated.
//!
//! Sibling split of [`super`] to keep both files inside the 500-line
//! budget (the `route` precedent).

use std::net::Ipv4Addr;

/// The IPv4 default-route gateway as a display string — the GATEWAY
/// row's value (see the module docs for the per-OS sources).
pub(crate) fn default_route_gateway() -> Option<String> {
    default_route_gateway_v4().map(|gateway| gateway.to_string())
}

/// The live IPv4 gateway per OS (see [`default_route_gateway`]).
#[cfg(target_os = "linux")]
fn default_route_gateway_v4() -> Option<Ipv4Addr> {
    let table = std::fs::read_to_string("/proc/net/route").ok()?;
    parse_default_gateway(&table)
}

/// macOS: the same `NET_RT_DUMP` walk that resolves the default-route
/// index carries the `RTA_GATEWAY` sockaddr in the matching message.
#[cfg(target_os = "macos")]
fn default_route_gateway_v4() -> Option<Ipv4Addr> {
    let dump = super::route::route_table_dump()?;
    super::route::parse_default_route_index(&dump).and_then(|(_, gateway)| gateway)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn default_route_gateway_v4() -> Option<Ipv4Addr> {
    None
}

/// The IPv4 gateway of the default-route row in a `/proc/net/route`
/// table — the Destination-column `00000000` match (first row wins, the
/// same policy as `super::parse_default_route`); its Gateway column
/// parsed. Pure over the table text so tests need no filesystem; a row
/// missing columns degrades to skipped, never aborts.
#[cfg(target_os = "linux")]
fn parse_default_gateway(table: &str) -> Option<Ipv4Addr> {
    for line in table.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(dest) = cols.nth(1) else {
            continue;
        };
        let Some(gateway) = cols.next() else {
            continue;
        };
        if dest == "00000000" {
            return parse_gateway_hex(gateway);
        }
    }
    None
}

/// The Gateway column's host-LE hex print of a `__be32` → IPv4: parse
/// as byte pairs and reverse (endianness-independent — `0101A8C0` →
/// `192.168.1.1`). Zero (on-link, no next hop to show), odd length or
/// non-hex content → `None` (never fabricated).
#[cfg(target_os = "linux")]
fn parse_gateway_hex(gateway: &str) -> Option<Ipv4Addr> {
    if gateway.len() != 8 || gateway == "00000000" {
        return None;
    }
    let mut bytes = [0u8; 4];
    for (i, pair) in gateway.as_bytes().chunks(2).enumerate() {
        let hex = std::str::from_utf8(pair).ok()?;
        bytes[i] = u8::from_str_radix(hex, 16).ok()?;
    }
    Some(Ipv4Addr::new(bytes[3], bytes[2], bytes[1], bytes[0]))
}

// Linux-only: the pure parser under test is `cfg(linux)`-gated (the
// macOS/Windows collectors read live tables, not the procfs text).
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// F6b §4.9: the Gateway column parse — the host-LE hex print of a
    /// `__be32` reversed into the IPv4 next hop (`FE01A8C0` →
    /// `192.168.1.254`); the wg0 row keeps its non-match pin (the
    /// Destination column judges, its zero gateway never does); a
    /// zero-gateway default row degrades to `None` (on-link, no next hop
    /// to show); missing columns / header-only tables yield nothing.
    #[test]
    fn default_gateway_parser_reverses_hex_and_drops_zero() {
        let table = "Iface\tDestination\tGateway\tFlags\n\
                     enp11s0\t00000000\tFE01A8C0\t0003\n\
                     wg0\t0000080A\t00000000\t0001\n";
        assert_eq!(
            parse_default_gateway(table),
            Some(Ipv4Addr::new(192, 168, 1, 254))
        );
        // A zero-gateway default row (on-link): None, never a fabricated hop.
        let onlink = "Iface\tDestination\tGateway\tFlags\n\
                      eth0\t00000000\t00000000\t0001\n";
        assert_eq!(parse_default_gateway(onlink), None);
        // Header-only table / a row without a Gateway column at all.
        assert_eq!(parse_default_gateway("Iface\tDestination\tGateway\n"), None);
        assert_eq!(
            parse_default_gateway("Iface\tDestination\neth0\t00000000\n"),
            None
        );
    }
}
