//! UN2 contract tests: the NP3 §1.2 exposure classifier (the v4-mapped
//! and multicast traps), the §1.3 static port classes, the §1.5
//! `(proto, lport)` dual-stack grouping and the §4 honesty semantics
//! (`UDP · UNCONN`, `— (uid 0)`, `OwnerCoverage::Partial`).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use sysinfo::IpNetwork;

use super::{
    build_ports_view, classify_exposure, is_ports_row, owner_token, port_class, unwrap_v4_mapped,
    Exposure, OwnerCoverage, PortClass, Proto, RowLabel, SocketRow, SocketState,
};
use crate::net_sockets::{MockSocketProvider, SocketProvider};

/// One IPv4 address from raw octets.
fn v4(octets: [u8; 4]) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(octets))
}

/// One IPv4-mapped IPv6 address (`::ffff:a.b.c.d`, the §4 rule 6 trap).
fn mapped(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    let hi = u16::from(a) << 8 | u16::from(b);
    let lo = u16::from(c) << 8 | u16::from(d);
    IpAddr::V6(Ipv6Addr::from([0, 0, 0, 0, 0, 0xffff, hi, lo]))
}

/// One `(name, network)` iface join entry (sysinfo's flat `IpNetwork`,
/// parsed from CIDR form).
fn iface(name: &str, cidr: &str) -> (String, IpNetwork) {
    (name.to_owned(), cidr.parse().expect("valid cidr"))
}

/// One socket row (no remote endpoint — the lens-shape default).
#[allow(clippy::too_many_arguments)]
fn row(
    proto: Proto,
    laddr: IpAddr,
    lport: u16,
    state: SocketState,
    uid: Option<u32>,
    pid: Option<u32>,
    name: Option<&str>,
) -> SocketRow {
    SocketRow {
        proto,
        laddr,
        lport,
        raddr: None,
        rport: None,
        state,
        uid,
        pid,
        proc_name: name.map(str::to_owned),
    }
}

/// The §1.2 evaluation order: `::ffff:` unwraps **first** — a naive
/// classifier mislabels `::ffff:127.0.0.1` as OTHER and
/// `::ffff:224.0.0.251` as IFACE (both shapes occur on real hosts).
#[test]
fn classify_unwraps_v4_mapped_first() {
    let no_ifaces: Vec<(String, IpNetwork)> = Vec::new();
    assert_eq!(
        classify_exposure(v4([127, 0, 0, 1]), &no_ifaces),
        Exposure::Loopback
    );
    assert_eq!(
        classify_exposure(mapped(127, 0, 0, 1), &no_ifaces),
        Exposure::Loopback
    );
    assert_eq!(
        classify_exposure(mapped(224, 0, 0, 251), &no_ifaces),
        Exposure::Multicast
    );
    assert_eq!(
        classify_exposure(mapped(0, 0, 0, 0), &no_ifaces),
        Exposure::Wildcard
    );
    // The unwrap itself: v4 and non-mapped v6 pass through untouched.
    assert_eq!(unwrap_v4_mapped(v4([10, 0, 0, 1])), v4([10, 0, 0, 1]));
    assert_eq!(
        unwrap_v4_mapped(IpAddr::V6(Ipv6Addr::LOCALHOST)),
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    );
    assert_eq!(unwrap_v4_mapped(mapped(127, 0, 0, 1)), v4([127, 0, 0, 1]));
}

/// One row per class (NP3 §1.2): loopback, wildcard, multicast,
/// link-local, other — both families at the range edges.
#[test]
fn classify_covers_every_bind_scope_class() {
    let no_ifaces: Vec<(String, IpNetwork)> = Vec::new();
    let classify = |addr: IpAddr| classify_exposure(addr, &no_ifaces);
    // LOOPBACK — 127.0.0.0/8 + ::1.
    assert_eq!(classify(v4([127, 0, 0, 1])), Exposure::Loopback);
    assert_eq!(classify(v4([127, 5, 5, 5])), Exposure::Loopback);
    assert_eq!(
        classify(IpAddr::V6(Ipv6Addr::LOCALHOST)),
        Exposure::Loopback
    );
    // WILDCARD — 0.0.0.0 + ::.
    assert_eq!(classify(v4([0, 0, 0, 0])), Exposure::Wildcard);
    assert_eq!(
        classify(IpAddr::V6(Ipv6Addr::UNSPECIFIED)),
        Exposure::Wildcard
    );
    // MULTICAST — 224.0.0.0/4 + ff00::/8 (the chrome mDNS shape).
    assert_eq!(classify(v4([224, 0, 0, 251])), Exposure::Multicast);
    assert_eq!(classify(v4([239, 1, 2, 3])), Exposure::Multicast);
    assert_eq!(
        classify(IpAddr::V6(Ipv6Addr::from([0xff02, 0, 0, 0, 0, 0, 0, 0xfb]))),
        Exposure::Multicast
    );
    // LINK-LOCAL — 169.254.0.0/16 + fe80::/10 (the DHCPv6 shape).
    assert_eq!(classify(v4([169, 254, 10, 1])), Exposure::LinkLocal);
    assert_eq!(
        classify(IpAddr::V6(Ipv6Addr::from([0xfe80, 0, 0, 0, 0, 0, 0, 1]))),
        Exposure::LinkLocal
    );
    // OTHER — TEST-NET-3 + a private v4 with no iface data.
    assert_eq!(classify(v4([203, 0, 113, 45])), Exposure::Other);
    assert_eq!(classify(v4([10, 0, 0, 1])), Exposure::Other);
}

/// The iface join (NP3 §1.2): membership names the interface, the
/// order pins loopback/multicast **ahead** of iface membership, and
/// empty iface data degrades IFACE to OTHER (honest, never guessed).
#[test]
fn classify_iface_join_order_and_degrade() {
    let ifaces = vec![
        iface("wlan0", "192.168.1.0/24"),
        iface("eth0", "10.0.0.0/8"),
    ];
    assert_eq!(
        classify_exposure(v4([192, 168, 1, 42]), &ifaces),
        Exposure::Iface("wlan0".to_owned())
    );
    // A v4-mapped bind classifies the embedded v4 against the v4 net.
    assert_eq!(
        classify_exposure(mapped(192, 168, 1, 42), &ifaces),
        Exposure::Iface("wlan0".to_owned())
    );
    // Multicast before iface: 224.0.0.0/4 in the list still says MULTICAST.
    let mc_ifaces = vec![iface("br0", "224.0.0.0/4")];
    assert_eq!(
        classify_exposure(v4([224, 0, 0, 251]), &mc_ifaces),
        Exposure::Multicast
    );
    // Loopback before iface: a 127.0.0.0/8 "iface" still says LOOPBACK.
    let lo_ifaces = vec![iface("lo", "127.0.0.0/8")];
    assert_eq!(
        classify_exposure(v4([127, 0, 0, 1]), &lo_ifaces),
        Exposure::Loopback
    );
    // No iface data → the IFACE class degrades to OTHER, never guessed.
    assert_eq!(
        classify_exposure(v4([192, 168, 1, 42]), &[]),
        Exposure::Other
    );
}

/// The §1.3 static IANA classes at every range edge (both edges
/// inclusive) — a static label, never an alarm.
#[test]
fn port_class_iana_boundaries() {
    assert_eq!(port_class(0), PortClass::WellKnown);
    assert_eq!(port_class(22), PortClass::WellKnown);
    assert_eq!(port_class(1023), PortClass::WellKnown);
    assert_eq!(port_class(1024), PortClass::Registered);
    assert_eq!(port_class(8080), PortClass::Registered);
    assert_eq!(port_class(49151), PortClass::Registered);
    assert_eq!(port_class(49152), PortClass::Dynamic);
    assert_eq!(port_class(65535), PortClass::Dynamic);
}

/// The §1.1 lens filter + the §4 rule 3 UDP honesty: TCP LISTEN and
/// unconnected UDP stay in; connected UDP and churn states stay out;
/// UDP labels are `UDP · UNCONN`, never `LISTENING`.
#[test]
fn lens_filter_and_udp_never_listening() {
    let tcp_listen = row(
        Proto::Tcp,
        v4([0, 0, 0, 0]),
        22,
        SocketState::Listen,
        Some(0),
        Some(812),
        Some("sshd"),
    );
    let udp_unconn = row(
        Proto::Udp,
        v4([0, 0, 0, 0]),
        5353,
        SocketState::Udp,
        Some(113),
        Some(601),
        Some("avahi"),
    );
    let mut udp_connected = row(
        Proto::Udp,
        v4([192, 168, 1, 9]),
        68,
        SocketState::Udp,
        Some(0),
        None,
        Some("dhclient"),
    );
    udp_connected.raddr = Some(IpAddr::V4(Ipv4Addr::BROADCAST));
    udp_connected.rport = Some(67);
    let est = row(
        Proto::Tcp,
        v4([192, 168, 1, 42]),
        51820,
        SocketState::Established,
        Some(1000),
        Some(2904),
        Some("node"),
    );
    assert!(is_ports_row(&tcp_listen));
    assert!(is_ports_row(&udp_unconn));
    assert!(!is_ports_row(&udp_connected), "connected UDP stays out");
    assert!(!is_ports_row(&est), "churn states are GLOBAL lens");
    // The label type forbids UDP LISTENING.
    let view = build_ports_view(&[tcp_listen, udp_unconn], &[]);
    let labels: Vec<RowLabel> = view
        .groups
        .iter()
        .flat_map(|g| g.members.iter())
        .map(|m| m.label())
        .collect();
    assert!(labels.contains(&RowLabel::Listening));
    assert!(labels.contains(&RowLabel::UdpUnconn));
}

/// The §1.5 dual-stack grouping: `0.0.0.0:22` + `[::]:22` is one
/// answer ("who owns port 22?"), not two rows — both binds ride as
/// members with their own bind scopes.
#[test]
fn dual_stack_grouping_is_one_answer() {
    let v4_row = row(
        Proto::Tcp,
        v4([0, 0, 0, 0]),
        22,
        SocketState::Listen,
        Some(0),
        Some(812),
        Some("sshd"),
    );
    let v6_row = SocketRow {
        laddr: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        ..v4_row.clone()
    };
    let view = build_ports_view(&[v4_row, v6_row], &[]);
    assert_eq!(
        view.groups.len(),
        1,
        "dual-stack binds group by (proto, lport)"
    );
    let group = &view.groups[0];
    assert_eq!(group.proto, Proto::Tcp);
    assert_eq!(group.lport, 22);
    assert_eq!(group.class, PortClass::WellKnown);
    assert_eq!(group.members.len(), 2);
    assert!(group
        .members
        .iter()
        .all(|m| m.exposure == Exposure::Wildcard));
    assert_eq!(group.distinct_pids(), 1);
    assert_eq!(view.census.total(), 2, "census counts sockets, not groups");
}

/// The §1.5 multiplicity counter: the 23-socket chrome mDNS shape —
/// `×3 sockets · 2 pids` over one group; never silently deduped (the
/// sockets are real), never dumped as identical rows.
#[test]
fn multiplicity_counters_not_dedupe() {
    let rows = vec![
        row(
            Proto::Udp,
            v4([224, 0, 0, 251]),
            5353,
            SocketState::Udp,
            Some(113),
            Some(18462),
            Some("chrome"),
        ),
        row(
            Proto::Udp,
            v4([224, 0, 0, 251]),
            5353,
            SocketState::Udp,
            Some(113),
            Some(18462),
            Some("chrome"),
        ),
        row(
            Proto::Udp,
            v4([224, 0, 0, 251]),
            5353,
            SocketState::Udp,
            Some(113),
            Some(18513),
            Some("chrome"),
        ),
    ];
    let view = build_ports_view(&rows, &[]);
    assert_eq!(view.groups.len(), 1);
    let group = &view.groups[0];
    assert_eq!(group.members.len(), 3, "every socket stays a member");
    assert_eq!(group.distinct_pids(), 2, "the ×2-pids counter");
    assert_eq!(group.members[0].exposure, Exposure::Multicast);
    assert_eq!(view.census.total(), 3);
}

/// The §4 owner degrade chain: every shape the platform can hand the
/// row renders honestly — never a fabricated process name.
#[test]
fn owner_tokens_degrade_honestly() {
    // Linux resolved: name (pid) · uid N.
    let node = row(
        Proto::Tcp,
        v4([127, 0, 0, 1]),
        9229,
        SocketState::Listen,
        Some(1000),
        Some(2904),
        Some("node"),
    );
    assert_eq!(owner_token(&node), "node (2904) · uid 1000");
    // Linux unresolved: — (uid 0) — the kernel uid column is always present.
    let wg = row(
        Proto::Tcp,
        v4([0, 0, 0, 0]),
        51820,
        SocketState::Listen,
        Some(0),
        None,
        None,
    );
    assert_eq!(owner_token(&wg), "— (uid 0)");
    // Windows resolved: name (pid) — the MIB has no uid column.
    let chrome = row(
        Proto::Tcp,
        v4([0, 0, 0, 0]),
        443,
        SocketState::Listen,
        None,
        Some(4242),
        Some("chrome"),
    );
    assert_eq!(owner_token(&chrome), "chrome (4242)");
    // Windows protected process: — (pid N).
    let protected = row(
        Proto::Tcp,
        v4([0, 0, 0, 0]),
        445,
        SocketState::Listen,
        None,
        Some(4),
        None,
    );
    assert_eq!(owner_token(&protected), "— (pid 4)");
    // The r2 dhclient shape: name known, pid unresolved.
    let dhclient = row(
        Proto::Udp,
        v4([192, 168, 1, 9]),
        68,
        SocketState::Udp,
        Some(0),
        None,
        Some("dhclient"),
    );
    assert_eq!(owner_token(&dhclient), "dhclient · uid 0");
    // Nothing at all: bare —.
    let nothing = row(
        Proto::Tcp,
        IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        8443,
        SocketState::Listen,
        None,
        None,
        None,
    );
    assert_eq!(owner_token(&nothing), "—");
}

/// The shipped `OwnerCoverage` caveat over the lens: a mixed row set
/// is `Partial` (the `PARTIAL-OWNERSHIP` annunciator trigger), the
/// census counts resolved rows, and the empty table is vacuously
/// `Full` (honest zero, never a caveat for nothing).
#[test]
fn partial_coverage_census_and_empty_view() {
    let rows = vec![
        row(
            Proto::Tcp,
            v4([127, 0, 0, 1]),
            9229,
            SocketState::Listen,
            Some(1000),
            Some(2904),
            Some("node"),
        ),
        row(
            Proto::Tcp,
            v4([0, 0, 0, 0]),
            51820,
            SocketState::Listen,
            Some(0),
            None,
            None,
        ),
    ];
    let view = build_ports_view(&rows, &[]);
    assert_eq!(view.census.coverage, OwnerCoverage::Partial);
    assert_eq!(view.census.resolved, 1);
    assert_eq!(view.census.total(), 2);

    let empty = build_ports_view(&[], &[]);
    assert!(empty.groups.is_empty());
    assert_eq!(empty.census.total(), 0);
    assert_eq!(empty.census.coverage, OwnerCoverage::Full);
}

/// The iface join flows through the view: a listener bound inside an
/// interface network carries `Iface(<name>)`, not `Other`.
#[test]
fn view_classifies_against_iface_join() {
    let rows = vec![row(
        Proto::Tcp,
        v4([192, 168, 1, 42]),
        8080,
        SocketState::Listen,
        Some(1000),
        Some(2904),
        Some("node"),
    )];
    let ifaces = vec![iface("wlan0", "192.168.1.0/24")];
    let view = build_ports_view(&rows, &ifaces);
    assert_eq!(
        view.groups[0].members[0].exposure,
        Exposure::Iface("wlan0".to_owned())
    );
    // Without the join the same row degrades to OTHER (never guessed).
    let view = build_ports_view(&rows, &[]);
    assert_eq!(view.groups[0].members[0].exposure, Exposure::Other);
}

/// End-to-end lens counts over the shipped mock persona (E15 §6):
/// 3 TCP listeners and 1 unconnected UDP (avahi) enter — dhclient's
/// connected UDP and all churn rows stay out; deterministic (proto,
/// port) group order; ownership `Partial` 3/4.
#[test]
fn mock_persona_lens_counts_and_order() {
    let rows = MockSocketProvider::standard().sample_sockets();
    let view = build_ports_view(&rows, &[]);
    assert_eq!(view.census.tcp_listeners, 3);
    assert_eq!(view.census.udp_unconn, 1);
    assert_eq!(view.census.total(), 4);
    assert_eq!(view.census.resolved, 3);
    assert_eq!(view.census.coverage, OwnerCoverage::Partial);
    let keys: Vec<(Proto, u16)> = view.groups.iter().map(|g| (g.proto, g.lport)).collect();
    assert_eq!(
        keys,
        vec![
            (Proto::Tcp, 22),
            (Proto::Tcp, 8443),
            (Proto::Tcp, 9229),
            (Proto::Udp, 5353),
        ],
        "deterministic (proto, port) order"
    );
}

/// The mock persona's group details: the sshd wildcard listener, the
/// unresolved `[::]:8443` honest `—` owner, node loopback, and avahi
/// `UDP · UNCONN` — never LISTENING.
#[test]
fn mock_persona_group_details() {
    let rows = MockSocketProvider::standard().sample_sockets();
    let view = build_ports_view(&rows, &[]);
    // sshd 0.0.0.0:22 — well-known, wildcard bind, a real listener.
    let sshd = &view.groups[0];
    assert_eq!(sshd.class, PortClass::WellKnown);
    assert_eq!(sshd.members[0].exposure, Exposure::Wildcard);
    assert_eq!(sshd.members[0].label(), RowLabel::Listening);
    assert_eq!(owner_token(&sshd.members[0].row), "sshd (812) · uid 0");
    // The unresolved [::]:8443 — wildcard v6 bind, honest bare — owner.
    let unresolved = &view.groups[1];
    assert_eq!(unresolved.class, PortClass::Registered);
    assert_eq!(unresolved.members[0].exposure, Exposure::Wildcard);
    assert_eq!(owner_token(&unresolved.members[0].row), "—");
    // node 127.0.0.1:9229 — loopback.
    assert_eq!(view.groups[2].members[0].exposure, Exposure::Loopback);
    // avahi 0.0.0.0:5353 — registered, UDP · UNCONN, never LISTENING.
    let avahi = &view.groups[3];
    assert_eq!(avahi.class, PortClass::Registered);
    assert_eq!(avahi.members[0].label(), RowLabel::UdpUnconn);
    assert_eq!(owner_token(&avahi.members[0].row), "avahi (601) · uid 113");
}
