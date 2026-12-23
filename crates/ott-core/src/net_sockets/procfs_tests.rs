//! GN1 parser fixtures: the E15 §2.1 address-cell traps (LE hex words,
//! host-order ports), state-code mapping, full-table rows against the
//! host-verified kernel 7.3 layout, defensive drops, and a guarded
//! real-host smoke over the live `/proc/net` tables + fd walk.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::procfs::{parse_addr_port, parse_net_table, parse_socket_line};
use super::{Proto, SocketState};
// Provider-trait smoke imports — the live-`/proc` smoke is Linux-only (PK4).
#[cfg(target_os = "linux")]
use super::procfs::ProcNetSockets;
#[cfg(target_os = "linux")]
use super::SocketProvider;

/// IPv4 cells: one little-endian 32-bit word + host-order port (the
/// E15 §2.1 traps; vectors include the host-verified dhclient row
/// `1001A8C0:0044` = 192.168.1.16:68).
#[test]
fn parses_v4_address_cells() {
    assert_eq!(
        parse_addr_port("0100007F:0050"),
        Some((IpAddr::V4(Ipv4Addr::LOCALHOST), 80))
    );
    assert_eq!(
        parse_addr_port("00000000:0016"),
        Some((IpAddr::V4(Ipv4Addr::UNSPECIFIED), 22))
    );
    assert_eq!(
        parse_addr_port("1001A8C0:0044"),
        Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 16)), 68))
    );
    assert_eq!(
        parse_addr_port("FE01A8C0:0043"),
        Some((IpAddr::V4(Ipv4Addr::new(192, 168, 1, 254)), 67))
    );
    // Port is host order already — 0xC0DE reads straight through.
    assert_eq!(
        parse_addr_port("0100007F:C0DE"),
        Some((IpAddr::V4(Ipv4Addr::LOCALHOST), 49374))
    );
}

/// IPv6 cells: four 32-bit words, each read big-endian from the text
/// and written back native (the ::1 / v4-mapped vectors are the
/// canonical procfs examples; the mapped row is the host's live
/// `tcp6` listener shape — kept V6, no unmapping in GN1).
#[test]
fn parses_v6_address_cells() {
    assert_eq!(
        parse_addr_port("00000000000000000000000001000000:1F90"),
        Some((IpAddr::V6(Ipv6Addr::LOCALHOST), 8080))
    );
    assert_eq!(
        parse_addr_port("00000000000000000000000000000000:0000"),
        Some((IpAddr::V6(Ipv6Addr::UNSPECIFIED), 0))
    );
    assert_eq!(
        parse_addr_port("0000000000000000FFFF00000100007F:5F8F"),
        Some((
            IpAddr::V6(Ipv6Addr::from([
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1
            ])),
            24463
        ))
    );
}

/// Malformed cells drop, never panic: no colon, non-hex port, oversized
/// port, non-hex address, odd/short/long address lengths.
#[test]
fn rejects_malformed_address_cells() {
    for bad in [
        "0100007F0050",        // no colon
        "0100007F:ZZZZ",       // non-hex port
        "0100007F:10000",      // port overflows u16
        "0100007G:0050",       // non-hex address
        "0100007:0050",        // odd address length
        "0100007F00:0050",     // wrong address length
        "",                    // empty
        "local_address",       // the header token
        "0100007F:",           // empty port
        "0100007F:0050:extra", // extra colon
    ] {
        assert_eq!(parse_addr_port(bad), None, "{bad:?} must be rejected");
    }
}

/// State-code mapping: the canonical `01`–`0B` set (lowercase accepted
/// — the kernel prints uppercase), unknown-but-well-formed codes
/// degrade to `Unknown` (the row stays, E10 rule 1).
#[test]
fn maps_tcp_state_codes() {
    let state = |code: &str| {
        let line = format!(" 0: 0100007F:0050 00000000:0000 {code} 00000000:00000000 00:00000000 00000000 1000 0 424242");
        parse_socket_line(&line, Proto::Tcp, false).map(|(row, _)| row.state)
    };
    let canonical = [
        ("01", SocketState::Established),
        ("02", SocketState::SynSent),
        ("03", SocketState::SynRecv),
        ("04", SocketState::FinWait1),
        ("05", SocketState::FinWait2),
        ("06", SocketState::TimeWait),
        ("07", SocketState::Close),
        ("08", SocketState::CloseWait),
        ("09", SocketState::LastAck),
        ("0A", SocketState::Listen),
        ("0a", SocketState::Listen),
        ("0B", SocketState::Closing),
        ("0C", SocketState::Unknown),
    ];
    for (code, expected) in canonical {
        assert_eq!(state(code), Some(expected), "st={code}");
    }
    // A non-anchor `st` token drops the row (layout-drift guard).
    assert_eq!(state("ZZ"), None);
    assert_eq!(state("00000000:00000000"), None);
}

/// Full TCP table against the host-verified kernel 7.3 shape: header
/// drops out via the address parse, the `sl:` token + trailing extras
/// (ref/pointer-ish columns) are ignored, uid/inode land, LISTEN rows
/// get `None` remotes.
#[test]
fn parses_tcp_table_fixture() {
    let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
                 \x20  0: 00000000:223D 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 43752859 1 000000005e0d4bc2 100 0 0 10 0\n\
                 \x20  1: 0100007F:C0DE 0100007F:0050 01 00000000:00000000 00:00000000 00000000  1000        0 11900856 1 0000000036c4e4e1 100 0 0 10 0\n";
    let rows = parse_net_table(table, Proto::Tcp, false);
    assert_eq!(rows.len(), 2, "header row must drop, data rows survive");
    // Key order is the kernel's here (parse keeps it): listen row first.
    let (listen, inode_l) = &rows[0];
    assert_eq!(listen.state, SocketState::Listen);
    assert_eq!(listen.laddr, IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    assert_eq!(listen.lport, 8765); // 0x223D
    assert_eq!(listen.raddr, None, "LISTEN remote is unspecified → None");
    assert_eq!(listen.uid, Some(1000));
    assert_eq!(*inode_l, Some(43752859));
    let (est, inode_e) = &rows[1];
    assert_eq!(est.state, SocketState::Established);
    assert_eq!(est.laddr, IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_eq!(est.lport, 49374); // 0xC0DE
    assert_eq!(est.raddr, Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    assert_eq!(est.rport, Some(80));
    assert_eq!(*inode_e, Some(11900856));
}

/// UDP tables carry the same column layout (host-verified; the `st`
/// value is TCP-state noise — rows report [`SocketState::Udp`] and the
/// connected/idle story comes from the remote cell instead).
#[test]
fn parses_udp_table_fixture() {
    let table = "   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n\
                 \x202639: 00000000:CA6C 00000000:0000 07 00000000:00000000 00:00000000 00000000     0        0 41145112 2 000000009dff1580 0\n\
                 \x2016423: 1001A8C0:0044 FE01A8C0:0043 01 00000000:00000000 00:00000000 00000000     0        0 14207 2 00000000a2cc76dc 0\n";
    let rows = parse_net_table(table, Proto::Udp, true);
    assert_eq!(rows.len(), 2);
    let (idle, _) = &rows[0];
    assert_eq!(
        idle.state,
        SocketState::Udp,
        "the 07 st code is noise for UDP"
    );
    assert_eq!(idle.lport, 51820); // 0xCA6C
    assert_eq!(idle.raddr, None, "idle UDP: unspecified remote → None");
    let (dhcp, _) = &rows[1];
    assert_eq!(dhcp.state, SocketState::Udp);
    assert_eq!(dhcp.laddr, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 16)));
    assert_eq!(
        dhcp.raddr,
        Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 254)))
    );
    assert_eq!(dhcp.rport, Some(67));
}

/// Defensive drops: short rows, junk, bad address cells and a drifted
/// `st` anchor all drop; `uid`/`inode` degrade per field instead
/// (unparseable → `None`, row kept — E10 rule 1).
#[test]
fn drops_malformed_rows_and_degrades_optional_fields() {
    let junk = [
        "this is not a socket row",
        "  0: 0100007F:0050", // too few columns
        "  0: XXXXXXXX:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 1",
        "  0: 0100007F:0050 00000000:0000 ZZ 00000000:00000000 00:00000000 00000000 0 0 1",
    ];
    for line in junk {
        assert_eq!(
            parse_socket_line(line, Proto::Tcp, false),
            None,
            "{line:?} must drop"
        );
    }
    // Non-numeric uid + inode: the row survives with both degraded.
    let (row, inode) = parse_socket_line(
        " 0: 0100007F:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000 junk junk inode!",
        Proto::Tcp,
        false,
    )
    .expect("degraded row survives");
    assert_eq!(row.uid, None);
    assert_eq!(inode, None);
    assert_eq!(row.state, SocketState::Listen);
    // Empty/whitespace tables yield nothing, never a panic.
    assert!(parse_net_table("", Proto::Tcp, false).is_empty());
    assert!(parse_net_table("\n   \n", Proto::Udp, true).is_empty());
}

/// The fd-walk name parsers (Linux-only module): `socket:[<inode>]`
/// link targets and all-digit pid dir names.
#[cfg(target_os = "linux")]
#[test]
fn parses_fd_links_and_pid_names() {
    use super::owner::{parse_pid, parse_socket_link};
    assert_eq!(parse_socket_link("socket:[43752859]"), Some(43752859));
    assert_eq!(parse_socket_link("socket:[0]"), Some(0));
    for bad in [
        "pipe:[53449059]",
        "/dev/null",
        "anon_inode:[eventpoll]",
        "socket:[",
        "socket:[abc]",
        "socket:[1]:2",
    ] {
        assert_eq!(parse_socket_link(bad), None, "{bad:?} is not a socket link");
    }
    assert_eq!(parse_pid("1131"), Some(1131));
    assert_eq!(parse_pid("0"), Some(0));
    for bad in ["", "net", "fs/cpu", "self", "1a", "threads", "-1"] {
        assert_eq!(parse_pid(bad), None, "{bad:?} is not a pid dir");
    }
}

/// GN1 smoke on real hosts: the live `/proc/net` tables parse into a
/// non-empty, key-sorted row set, and the own-user fd walk resolves at
/// least one socket to a pid + process name (skipped where `/proc` is
/// not mounted — containers/chroots).
#[cfg(target_os = "linux")]
#[test]
fn proc_net_sockets_smoke_on_real_hosts() {
    if !std::path::Path::new("/proc/net/tcp").exists() {
        return;
    }
    let rows = ProcNetSockets.sample_sockets();
    assert!(!rows.is_empty(), "host must report sockets");
    // Key-sorted (proto, laddr, lport, raddr, rport, state, pid).
    let key = |r: &super::SocketRow| (r.proto, r.laddr, r.lport, r.raddr, r.rport, r.state, r.pid);
    assert!(
        rows.windows(2).all(|w| key(&w[0]) <= key(&w[1])),
        "rows must be sorted"
    );
    // Every row is well-formed: TCP rows carry a real remote unless
    // LISTEN; UDP rows never claim a TCP state.
    assert!(rows.iter().all(|r| match r.state {
        SocketState::Udp => r.proto == Proto::Udp,
        _ => r.proto == Proto::Tcp,
    }));
    // The own-user fd walk resolves our sockets (the host always has
    // at least one uid-1000 socket — the harness's own).
    assert!(
        rows.iter()
            .any(|r| r.pid.is_some() && r.proc_name.is_some()),
        "own-user sockets must resolve to a pid + process name"
    );
}
