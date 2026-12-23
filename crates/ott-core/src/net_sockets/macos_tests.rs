//! CG5 macOS socket contract tests: the `in_sockinfo` → [`SocketRow`]
//! decode (vflag-gated addresses, network-order port ints, the
//! unbound-skip and unspecified-remote rules, the `TSI_S_*` state
//! table). The live libproc smoke only runs on macOS.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::macos::{row_from_inet, In4in6Addr, InAddrUnion, InSockInfo};
use super::{Proto, SocketState};

/// `proc_info.h` kind/protocol constants (the decoder's filter values).
const SOCKINFO_IN: i32 = 1;
const SOCKINFO_TCP: i32 = 2;
const IPPROTO_UDP: i32 = 17;
/// `insi_vflag` bits.
const INI_IPV4: u8 = 0x1;
const INI_IPV6: u8 = 0x2;

/// The kernel's port image: the host port byte-swapped into the int's
/// low 16 bits ("The ports are in network byte order, in an int" —
/// wireshark's comment).
fn port_image(port: u16) -> i32 {
    u16::from_be(port) as i32
}

/// The kernel's v4 address image: the octets read as the host's
/// native u32 — exactly what the decoder's `to_ne_bytes` undoes.
fn v4_image(ip: Ipv4Addr) -> u32 {
    u32::from_ne_bytes(ip.octets())
}

/// A v4-flagged address union (12 pad bytes, then the image at the
/// `in4in6_addr` offset 12 — the layout trap the declaration encodes).
fn v4_union(ip: Ipv4Addr) -> InAddrUnion {
    InAddrUnion {
        ina_46: In4in6Addr {
            i46a_pad32: [0; 3],
            i46a_addr4: v4_image(ip),
        },
    }
}

/// A v6-flagged address union (the raw 16-byte network-order image).
fn v6_union(ip: Ipv6Addr) -> InAddrUnion {
    InAddrUnion { ina_6: ip.octets() }
}

/// A connected v4 TCP endpoint record: 192.168.1.50:51234 ↔
/// 93.184.216.34:443.
fn v4_socket() -> InSockInfo {
    InSockInfo {
        insi_vflag: INI_IPV4,
        insi_lport: port_image(51234),
        insi_fport: port_image(443),
        insi_laddr: v4_union(Ipv4Addr::new(192, 168, 1, 50)),
        insi_faddr: v4_union(Ipv4Addr::new(93, 184, 216, 34)),
        ..InSockInfo::default()
    }
}

/// A v4 TCP ESTABLISHED row: both endpoints decode, the state maps,
/// the pid rides along; name/uid stay for the provider to join.
#[test]
fn v4_tcp_established_maps_row() {
    let ini = v4_socket();
    let row = row_from_inet(&ini, SOCKINFO_TCP, 6, 4, 4242).expect("row");
    assert_eq!(row.proto, Proto::Tcp);
    assert_eq!(row.laddr, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)));
    assert_eq!(row.lport, 51234);
    assert_eq!(row.raddr, Some(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));
    assert_eq!(row.rport, Some(443));
    assert_eq!(row.state, SocketState::Established);
    assert_eq!(row.uid, None); // the fd walk carries no uid (E15 §4)
    assert_eq!(row.pid, Some(4242));
    assert_eq!(row.proc_name, None);
}

/// A v6 TCP LISTEN row: the 16-byte images decode straight through;
/// the all-zero remote + port 0 hits the unspecified-remote rule.
#[test]
fn v6_tcp_listen_has_no_remote() {
    let ini = InSockInfo {
        insi_vflag: INI_IPV6,
        insi_lport: port_image(80),
        insi_laddr: v6_union("2001:db8::1".parse().unwrap()),
        ..InSockInfo::default()
    };
    let row = row_from_inet(&ini, SOCKINFO_TCP, 6, 1, 7).expect("row");
    assert_eq!(row.laddr, IpAddr::V6("2001:db8::1".parse().unwrap()));
    assert_eq!(row.lport, 80);
    assert_eq!(row.state, SocketState::Listen);
    assert_eq!((row.raddr, row.rport), (None, None));
}

/// A v6 TCP ESTABLISHED row: both 16-byte endpoints decode.
#[test]
fn v6_tcp_established_maps_row() {
    let ini = InSockInfo {
        insi_vflag: INI_IPV6,
        insi_lport: port_image(22),
        insi_fport: port_image(54321),
        insi_laddr: v6_union(Ipv6Addr::LOCALHOST),
        insi_faddr: v6_union("2001:db8::abcd".parse().unwrap()),
        ..InSockInfo::default()
    };
    let row = row_from_inet(&ini, SOCKINFO_TCP, 6, 4, 3).expect("row");
    assert_eq!(row.laddr, IpAddr::V6(Ipv6Addr::LOCALHOST));
    assert_eq!(
        row.raddr,
        Some(IpAddr::V6("2001:db8::abcd".parse().unwrap()))
    );
    assert_eq!(row.rport, Some(54321));
}

/// UDP connected vs idle (the wireshark rule): a foreign port means
/// connected (the remote rides); port 0 means an unbound datagram
/// socket (no remote). Both rows keep [`SocketState::Udp`].
#[test]
fn udp_connected_vs_idle_remote() {
    let mut ini = v4_socket();
    ini.insi_fport = port_image(5353);
    let row = row_from_inet(&ini, SOCKINFO_IN, IPPROTO_UDP, 0, 9).expect("row");
    assert_eq!(row.proto, Proto::Udp);
    assert_eq!(row.state, SocketState::Udp);
    assert_eq!(row.raddr, Some(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));
    assert_eq!(row.rport, Some(5353));

    ini.insi_fport = 0;
    let row = row_from_inet(&ini, SOCKINFO_IN, IPPROTO_UDP, 0, 9).expect("row");
    assert_eq!((row.raddr, row.rport), (None, None));
}

/// An unbound socket (`insi_lport == 0`) drops — there is no local
/// endpoint to ledger (wireshark's skip rule).
#[test]
fn unbound_socket_drops() {
    let mut ini = v4_socket();
    ini.insi_lport = 0;
    assert!(row_from_inet(&ini, SOCKINFO_TCP, 6, 4, 1).is_none());
}

/// Only TCP and UDP-inet rows survive the kind filter: unix-domain
/// (`SOCKINFO_UN` = 3) and non-UDP `SOCKINFO_IN` drop.
#[test]
fn non_inet_kinds_drop() {
    let ini = v4_socket();
    assert!(row_from_inet(&ini, 3, 0, 0, 1).is_none());
    assert!(row_from_inet(&ini, SOCKINFO_IN, 6, 0, 1).is_none());
}

/// All eleven `TSI_S_*` codes map onto their [`SocketState`]; the
/// reserved (11) and a future code degrade to `Unknown` (E10 rule 1 —
/// the row stays, the state degrades).
#[test]
fn tsi_states_map() {
    let cases = [
        (0, SocketState::Close),
        (1, SocketState::Listen),
        (2, SocketState::SynSent),
        (3, SocketState::SynRecv),
        (4, SocketState::Established),
        (5, SocketState::CloseWait),
        (6, SocketState::FinWait1),
        (7, SocketState::Closing),
        (8, SocketState::LastAck),
        (9, SocketState::FinWait2),
        (10, SocketState::TimeWait),
        (11, SocketState::Unknown), // TSI_S_RESERVED
        (99, SocketState::Unknown),
    ];
    for (code, expected) in cases {
        let ini = v4_socket();
        let row = row_from_inet(&ini, SOCKINFO_TCP, 6, code, 1).expect("row");
        assert_eq!(row.state, expected, "TSI code {code}");
    }
}

/// Port 443 arrives as 0xBB01 in the int (htons in an int) — the
/// decoder's `from_be` restores 443.
#[test]
fn ports_decode_from_network_order_ints() {
    let mut ini = v4_socket();
    ini.insi_lport = 0xBB01;
    let row = row_from_inet(&ini, SOCKINFO_TCP, 6, 2, 1).expect("row");
    assert_eq!(row.lport, 443);
}

/// No address-family flag → the local address is undecodable → the
/// row drops (a local endpoint is required; E10 degrades optional
/// fields, never the row's identity).
#[test]
fn missing_vflag_drops_the_row() {
    let mut ini = v4_socket();
    ini.insi_vflag = 0;
    assert!(row_from_inet(&ini, SOCKINFO_TCP, 6, 4, 1).is_none());
}

/// Live smoke (macOS only): sampling never panics and every row is
/// well-formed — the fd walk always knows its owner's pid, and unbound
/// sockets never surface. This dev host is Linux → not run.
#[test]
#[cfg(target_os = "macos")]
fn macos_provider_smoke_never_panics() {
    use super::macos::MacOsNetSockets;
    use super::SocketProvider;
    let mut provider = MacOsNetSockets;
    let rows = provider.sample_sockets();
    for row in &rows {
        assert!(row.pid.is_some(), "fd-walk rows always know their pid");
        assert_ne!(row.lport, 0);
    }
}
