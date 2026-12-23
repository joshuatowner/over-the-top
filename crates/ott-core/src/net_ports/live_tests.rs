//! UN5 live-seam tests: the sysinfo iface join and
//! [`build_live_ports_view`](super::build_live_ports_view) over the E15
//! §6 mock persona. The join itself is host I/O (smoke only — never
//! asserted on specific interfaces); the census over the mock rows is
//! iface-independent (loopback / wildcard binds classify without any
//! iface data), so it is pinned exactly.

use super::{build_live_ports_view, build_ports_view, live_iface_networks};
use crate::net_sockets::{MockSocketProvider, SocketProvider};

/// Smoke: the live join never panics and hands out well-formed pairs
/// (name + network). A host without readable interface data degrades to
/// empty — the classifier then collapses `Iface` to `Other`, never
/// guessed (the honesty contract; the shape is host-dependent, so only
/// the no-panic contract is pinned).
#[test]
fn live_iface_networks_is_total() {
    let _ = live_iface_networks();
}

/// The mock persona's PORTS census is iface-independent: 3 TCP listeners
/// (`127.0.0.1:9229` loopback + `0.0.0.0:22` + `[::]:8443` wildcard) +
/// 1 unconnected UDP (`0.0.0.0:5353`), 3/4 resolved → `Partial`. The
/// live-view seam must agree with the pure `build_ports_view` over empty
/// iface data on exactly this (no mock row needs an iface join).
#[test]
fn live_view_census_matches_the_pure_view_on_mock_rows() {
    let rows = MockSocketProvider::standard().sample_sockets();
    let live = build_live_ports_view(&rows);
    let pure = build_ports_view(&rows, &[]);
    assert_eq!(live.census.tcp_listeners, 3);
    assert_eq!(live.census.udp_unconn, 1);
    assert_eq!(live.census.resolved, 3);
    assert!(matches!(
        live.census.coverage,
        crate::OwnerCoverage::Partial
    ));
    // No mock row classifies through the iface join → the two views are
    // identical over the same rows.
    assert_eq!(live, pure);
}
