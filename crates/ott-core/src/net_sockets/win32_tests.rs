//! CG5 Win32 socket-table contract tests: the MIB row → [`SocketRow`]
//! mappings (network-order ports/address images, the unspecified-
//! remote rule, pid-0/name degradation, the `MIB_TCP_STATE` table,
//! the UDP no-remote contract). The live IP-helper smoke only runs on
//! Windows.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::win32::{
    row_from_tcp_v4, row_from_tcp_v6, row_from_udp_v4, row_from_udp_v6, MibTcp6RowOwnerPid,
    MibTcpRowOwnerPid, MibUdp6RowOwnerPid, MibUdpRowOwnerPid,
};
use super::{Proto, SocketState};

/// The MIB's port image: the host port byte-swapped into the DWORD's
/// low 16 bits (MSDN: the MIB ports are big-endian).
fn port_image(port: u16) -> u32 {
    u16::from_be(port) as u32
}

/// The MIB's v4 address image: the octets read as the host's native
/// DWORD — exactly what the decoder's `to_ne_bytes` undoes.
fn addr_image(ip: Ipv4Addr) -> u32 {
    u32::from_ne_bytes(ip.octets())
}

/// A connected v4 TCP row: 192.168.1.50:51234 ↔ 93.184.216.34:443,
/// pid 4242, state ESTAB.
fn tcp_v4_row() -> MibTcpRowOwnerPid {
    MibTcpRowOwnerPid {
        dw_state: 5, // MIB_TCP_STATE_ESTAB
        dw_local_addr: addr_image(Ipv4Addr::new(192, 168, 1, 50)),
        dw_local_port: port_image(51234),
        dw_remote_addr: addr_image(Ipv4Addr::new(93, 184, 216, 34)),
        dw_remote_port: port_image(443),
        dw_owning_pid: 4242,
    }
}

/// A v4 TCP ESTABLISHED row: both endpoints decode, the state maps,
/// the pid rides with its cached name.
#[test]
fn v4_tcp_established_maps_row() {
    let row = row_from_tcp_v4(&tcp_v4_row(), Some("chrome.exe".to_owned()));
    assert_eq!(row.proto, Proto::Tcp);
    assert_eq!(row.laddr, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)));
    assert_eq!(row.lport, 51234);
    assert_eq!(row.raddr, Some(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));
    assert_eq!(row.rport, Some(443));
    assert_eq!(row.state, SocketState::Established);
    assert_eq!(row.uid, None); // the MIB tables carry no uid column
    assert_eq!(row.pid, Some(4242));
    assert_eq!(row.proc_name.as_deref(), Some("chrome.exe"));
}

/// A v4 LISTEN row: the all-zero remote + port 0 hits the
/// unspecified-remote rule (the E15 §5 contract Linux shares).
#[test]
fn v4_tcp_listen_has_no_remote() {
    let mut row = tcp_v4_row();
    row.dw_state = 2; // MIB_TCP_STATE_LISTEN
    row.dw_remote_addr = 0;
    row.dw_remote_port = 0;
    let row = row_from_tcp_v4(&row, Some("svchost.exe".to_owned()));
    assert_eq!(row.state, SocketState::Listen);
    assert_eq!((row.raddr, row.rport), (None, None));
}

/// A v6 TCP ESTABLISHED row: the 16-byte images decode straight
/// through (scope IDs ignored — the ledger keys on address + port).
#[test]
fn v6_tcp_established_maps_row() {
    let row = MibTcp6RowOwnerPid {
        uc_local_addr: Ipv6Addr::LOCALHOST.octets(),
        dw_local_scope_id: 7,
        dw_local_port: port_image(22),
        uc_remote_addr: "2001:db8::abcd".parse::<Ipv6Addr>().unwrap().octets(),
        dw_remote_scope_id: 0,
        dw_remote_port: port_image(54321),
        dw_state: 5,
        dw_owning_pid: 88,
    };
    let row = row_from_tcp_v6(&row, Some("sshd.exe".to_owned()));
    assert_eq!(row.laddr, IpAddr::V6(Ipv6Addr::LOCALHOST));
    assert_eq!(row.lport, 22);
    assert_eq!(
        row.raddr,
        Some(IpAddr::V6("2001:db8::abcd".parse().unwrap()))
    );
    assert_eq!(row.rport, Some(54321));
    assert_eq!(row.state, SocketState::Established);
    assert_eq!(row.pid, Some(88));
}

/// A v6 LISTEN row: the all-zero v6 remote + port 0 → no remote.
#[test]
fn v6_tcp_listen_has_no_remote() {
    let row = MibTcp6RowOwnerPid {
        uc_local_addr: Ipv6Addr::UNSPECIFIED.octets(),
        dw_local_port: port_image(443),
        dw_state: 2,
        dw_owning_pid: 4,
        ..MibTcp6RowOwnerPid::default()
    };
    let row = row_from_tcp_v6(&row, None);
    assert_eq!(row.state, SocketState::Listen);
    assert_eq!((row.raddr, row.rport), (None, None));
}

/// UDP rows: [`SocketState::Udp`] and — the documented MIB divergence
/// from `/proc/net/udp` — always no remote (the rows carry no remote
/// fields at all).
#[test]
fn udp_rows_carry_no_remote() {
    let v4 = row_from_udp_v4(
        &MibUdpRowOwnerPid {
            dw_local_addr: addr_image(Ipv4Addr::LOCALHOST),
            dw_local_port: port_image(5353),
            dw_owning_pid: 1234,
        },
        Some("dnscache.exe".to_owned()),
    );
    assert_eq!(v4.proto, Proto::Udp);
    assert_eq!(v4.laddr, IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(v4.lport, 5353);
    assert_eq!(v4.state, SocketState::Udp);
    assert_eq!((v4.raddr, v4.rport), (None, None));
    assert_eq!(v4.pid, Some(1234));

    let v6 = row_from_udp_v6(
        &MibUdp6RowOwnerPid {
            uc_local_addr: Ipv6Addr::LOCALHOST.octets(),
            dw_local_port: port_image(5353),
            dw_owning_pid: 1234,
            ..MibUdp6RowOwnerPid::default()
        },
        None,
    );
    assert_eq!(v6.laddr, IpAddr::V6(Ipv6Addr::LOCALHOST));
    assert_eq!((v6.raddr, v6.rport), (None, None));
}

/// pid 0 (kernel/system-owned socket) → `pid: None`, and the name is
/// dropped with it (an unresolved row renders `—`, E15 §4 — the
/// mapping never fabricates an owner from an inconsistent fixture).
#[test]
fn pid_zero_degrades_owner_and_name() {
    let mut row = tcp_v4_row();
    row.dw_owning_pid = 0;
    let row = row_from_tcp_v4(&row, Some("ghost.exe".to_owned()));
    assert_eq!(row.pid, None);
    assert_eq!(row.proc_name, None);
}

/// All twelve `MIB_TCP_STATE` codes map onto their [`SocketState`];
/// `DELETE_TCB` (12) and a future code degrade to `Unknown` (E10 rule
/// 1 — the row stays, the state degrades).
#[test]
fn mib_tcp_states_map() {
    let cases = [
        (1, SocketState::Close),
        (2, SocketState::Listen),
        (3, SocketState::SynSent),
        (4, SocketState::SynRecv),
        (5, SocketState::Established),
        (6, SocketState::FinWait1),
        (7, SocketState::FinWait2),
        (8, SocketState::CloseWait),
        (9, SocketState::Closing),
        (10, SocketState::LastAck),
        (11, SocketState::TimeWait),
        (12, SocketState::Unknown), // MIB_TCP_STATE_DELETE_TCB
        (99, SocketState::Unknown),
    ];
    for (code, expected) in cases {
        let mut row = tcp_v4_row();
        row.dw_state = code;
        let row = row_from_tcp_v4(&row, None);
        assert_eq!(row.state, expected, "MIB state {code}");
    }
}

/// Live smoke (Windows only): sampling never panics and every row is
/// well-formed (a resolved pid carries its endpoint; UDP rows never
/// carry a remote). This dev host is Linux → not run.
#[test]
#[cfg(target_os = "windows")]
fn win32_provider_smoke_never_panics() {
    use super::win32::Win32NetSockets;
    use super::SocketProvider;
    let mut provider = Win32NetSockets;
    let rows = provider.sample_sockets();
    for row in &rows {
        if row.proto == Proto::Udp {
            assert_eq!((row.raddr, row.rport), (None, None));
        }
        assert_ne!(row.lport, 0);
    }
}
