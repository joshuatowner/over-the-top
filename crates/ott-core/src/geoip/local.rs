//! GN2: the `LOCAL` short-circuit classifier (E15 §3.3).
//!
//! Private/reserved ranges resolve to `LOCAL` **without touching the DB** —
//! the privacy contract's other half: not only does no IP leave the machine,
//! non-routable addresses never generate a DB hit at all. The exact set
//! (E15 §3.3 lists RFC1918 / loopback / CGNAT `100.64/10` / link-local; the
//! additions below are the same species — unspecified, broadcast and the
//! IPv6 ULA/link-local counterparts — each pinned by a test):
//!
//! | Range | Why |
//! |---|---|
//! | `0.0.0.0/8`, `::` | unspecified ("this host on this network") |
//! | `10/8`, `172.16/12`, `192.168/16` | RFC1918 private |
//! | `127/8`, `::1` | loopback |
//! | `169.254/16`, `fe80::/10` | link-local |
//! | `100.64/10` | CGNAT (RFC 6598) |
//! | `255.255.255.255` | limited broadcast (the §6 dhclient row) |
//! | `fc00::/7` | IPv6 unique-local (the RFC1918 counterpart) |
//!
//! IPv4-mapped IPv6 (`::ffff:a.b.c.d`) delegates to the embedded v4 address —
//! the kernel's tcp6 table can surface them, and they are RFC1918/loopback
//! exactly as often as their v4 twins.
//!
//! Multicast (`224/4`, `ff00::/8`) is deliberately **not** LOCAL: it is not
//! "local" in the E15 sense, and a DB hit (or honest miss) is the correct
//! answer there.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Is `ip` a local/private/reserved address that short-circuits geo
/// resolution to [`GeoHit::local`](super::GeoHit::local) (E15 §3.3)?
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_local_v4(v4),
        IpAddr::V6(v6) => is_local_v6(v6),
    }
}

fn is_local_v4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    // 0.0.0.0/8 — unspecified / "this host on this network".
    if o[0] == 0 {
        return true;
    }
    // 10/8 + 192.168/16 + 172.16/12 — RFC1918 private.
    if o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) {
        return true;
    }
    // 127/8 — loopback.
    if o[0] == 127 {
        return true;
    }
    // 169.254/16 — link-local.
    if o[0] == 169 && o[1] == 254 {
        return true;
    }
    // 100.64/10 — CGNAT (RFC 6598): 100.64 – 100.127.
    if o[0] == 100 && (64..=127).contains(&o[1]) {
        return true;
    }
    // 255.255.255.255 — limited broadcast.
    v4.is_broadcast()
}

fn is_local_v6(v6: Ipv6Addr) -> bool {
    // :: and ::1 — unspecified + loopback (first 15 bits zero / 127-bit zero).
    if v6.is_unspecified() || v6.is_loopback() {
        return true;
    }
    // IPv4-mapped ::ffff:a.b.c.d — classify by the embedded v4 address.
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_local_v4(v4);
    }
    let seg = v6.segments();
    // fc00::/7 — unique-local (top two bits 111x: 0xfc–0xfd).
    if (seg[0] & 0xfe00) == 0xfc00 {
        return true;
    }
    // fe80::/10 — link-local (top ten bits 1111101000: 0xfe80–0xfebf).
    (seg[0] & 0xffc0) == 0xfe80
}

#[cfg(test)]
mod tests {
    use super::is_local_ip;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    fn v4(o: [u8; 4]) -> IpAddr {
        IpAddr::V4(Ipv4Addr::from(o))
    }

    /// The E15 §3.3 local set + the documented additions, one row per range
    /// boundary (both edges inclusive).
    #[test]
    fn local_ranges_inclusive_edges() {
        let local = [
            v4([0, 0, 0, 0]),
            v4([0, 255, 255, 255]),
            v4([10, 0, 0, 0]),
            v4([10, 255, 255, 255]),
            v4([127, 0, 0, 1]),
            v4([127, 255, 255, 255]),
            v4([169, 254, 0, 0]),
            v4([169, 254, 255, 255]),
            v4([172, 16, 0, 0]),
            v4([172, 31, 255, 255]),
            v4([192, 168, 0, 0]),
            v4([192, 168, 255, 255]),
            v4([100, 64, 0, 0]),
            v4([100, 127, 255, 255]),
            v4([255, 255, 255, 255]),
            IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::from_segments([0xfc00, 0, 0, 0, 0, 0, 0, 1])),
            IpAddr::V6(Ipv6Addr::from_segments([0xfdff, 0, 0, 0, 0, 0, 0, 1])),
            IpAddr::V6(Ipv6Addr::from_segments([0xfe80, 0, 0, 0, 0, 0, 0, 1])),
            IpAddr::V6(Ipv6Addr::from_segments([0xfebf, 0, 0, 0, 0, 0, 0, 1])),
            // IPv4-mapped delegates to the embedded v4 (RFC1918 twin).
            "::ffff:192.168.1.1".parse::<Ipv6Addr>().unwrap().into(),
        ];
        for ip in local {
            assert!(is_local_ip(ip), "expected LOCAL: {ip}");
        }
    }

    /// The ranges immediately outside each local boundary stay DB-eligible,
    /// and multicast is deliberately NOT local (module doc).
    #[test]
    fn non_local_neighbors_and_multicast() {
        let remote = [
            v4([1, 0, 0, 0]),
            v4([9, 255, 255, 255]),
            v4([11, 0, 0, 0]),
            v4([172, 15, 255, 255]),
            v4([172, 32, 0, 0]),
            v4([192, 169, 0, 0]), // 192.169 ≠ 192.168
            v4([100, 63, 255, 255]),
            v4([100, 128, 0, 0]),
            v4([255, 255, 255, 254]),
            v4([224, 0, 0, 1]),    // multicast — not LOCAL
            v4([203, 0, 113, 45]), // TEST-NET-3 (the §6 unresolved row)
            IpAddr::V6(Ipv6Addr::from_segments([0xff00, 0, 0, 0, 0, 0, 0, 1])), // v6 multicast
            IpAddr::V6(Ipv6Addr::from_segments([0x2001, 0x0db8, 0, 0, 0, 0, 0, 1])),
        ];
        for ip in remote {
            assert!(!is_local_ip(ip), "expected DB-eligible: {ip}");
        }
    }

    /// The §6 mock rows: the LOCAL peers are local, the countries are not.
    #[test]
    fn mock_row_contract() {
        assert!(is_local_ip(v4([192, 168, 1, 50]))); // node's LOCAL peer
        assert!(is_local_ip(v4([255, 255, 255, 255]))); // dhclient broadcast
        assert!(!is_local_ip(v4([162, 159, 130, 233]))); // discord US
        assert!(!is_local_ip(v4([203, 0, 113, 45]))); // unresolved TEST-NET-3
    }
}
