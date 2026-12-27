//! UN5 PORTS-tab contract tests: the bind-scope chip wording (never a
//! reachability verdict), the UDP honesty token, the v6/v4-mapped address
//! display, the multiplicity owner cell and the NP3 §1.5 search contract.
//! Pure data — no context, no host.

use ott_core::{
    net_ports::{build_ports_view, Exposure, PortClass},
    OwnerCoverage, Proto, SocketRow, SocketState,
};

use super::ports::{addr_token, exposure_label, group_matches, owner_cell, state_label};
use eframe::egui;

/// One TCP LISTEN row.
fn listen(laddr: std::net::IpAddr, lport: u16, proc: Option<&str>) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr,
        lport,
        raddr: None,
        rport: None,
        state: SocketState::Listen,
        uid: Some(1000),
        pid: proc.map(|_| 42),
        proc_name: proc.map(str::to_owned),
    }
}

/// One unconnected UDP row.
fn udp(laddr: std::net::IpAddr, lport: u16) -> SocketRow {
    SocketRow {
        proto: Proto::Udp,
        laddr,
        lport,
        raddr: None,
        rport: None,
        state: SocketState::Udp,
        uid: Some(0),
        pid: None,
        proc_name: None,
    }
}

/// NP3 §4 rule 1: every bind chip states the **bind scope only** — the
/// wording never claims reachability in either direction.
#[test]
fn exposure_chips_are_bind_scope_only() {
    assert_eq!(exposure_label(&Exposure::Loopback), "LOCAL");
    assert_eq!(exposure_label(&Exposure::Wildcard), "BIND: ALL IFACES");
    assert_eq!(
        exposure_label(&Exposure::Iface("enp11s0".into())),
        "BIND: enp11s0"
    );
    assert_eq!(exposure_label(&Exposure::Multicast), "MULTICAST");
    assert_eq!(exposure_label(&Exposure::LinkLocal), "LINK-LOCAL");
    assert_eq!(exposure_label(&Exposure::Other), "BOUND");
}

/// NP3 §4 rule 3: the type system forbids labeling UDP `LISTENING` —
/// the paint follows the token.
#[test]
fn udp_rows_never_read_listening() {
    let view = build_ports_view(&[udp("0.0.0.0".parse().unwrap(), 5353)], &[]);
    let group = &view.groups[0];
    assert_eq!(state_label(&group.members[0]), "UDP · UNCONN");
    let tcp = build_ports_view(
        &[listen("127.0.0.1".parse().unwrap(), 9229, Some("node"))],
        &[],
    );
    assert_eq!(state_label(&tcp.groups[0].members[0]), "LISTEN");
}

/// The address display: v6 binds carry brackets; a `::ffff:` bind renders
/// its embedded v4 (the NP3 §4 rule 6 unwrap — the row keeps its family).
#[test]
fn addr_token_brackets_v6_and_unwraps_v4_mapped() {
    let rows = vec![
        listen("::".parse().unwrap(), 8443, None),
        listen("::ffff:127.0.0.1".parse().unwrap(), 9229, Some("node")),
    ];
    let view = build_ports_view(&rows, &[]);
    let v6 = view
        .groups
        .iter()
        .find(|g| g.lport == 8443)
        .expect("v6 group");
    assert_eq!(addr_token(&v6.members[0]), "[::]:8443");
    let mapped = view
        .groups
        .iter()
        .find(|g| g.lport == 9229)
        .expect("mapped group");
    assert_eq!(addr_token(&mapped.members[0]), "[127.0.0.1]:9229");
    // The v4-mapped row classifies the embedded v4 (loopback), not OTHER.
    assert_eq!(mapped.members[0].exposure, Exposure::Loopback);
}

/// The multiplicity owner cell: first member + the extra count — never
/// silently deduped, never a fabricated name.
#[test]
fn owner_cell_counts_multiplicity() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 22, Some("sshd")),
        listen("::".parse().unwrap(), 22, Some("sshd")),
    ];
    let view = build_ports_view(&rows, &[]);
    let group = view.groups.iter().find(|g| g.lport == 22).expect("22");
    assert_eq!(group.members.len(), 2);
    assert_eq!(owner_cell(group), "sshd (42) · uid 1000  +1 more");
    // An unresolved row degrades to the platform-shaped `— (uid …)`
    // token — never a fabricated process name.
    let single = build_ports_view(&[listen("0.0.0.0".parse().unwrap(), 22, None)], &[]);
    assert_eq!(owner_cell(&single.groups[0]), "— (uid 1000)");
}

/// NP3 §1.5: the search matches port / process / address,
/// case-insensitive; empty matches everything; a miss is the honest
/// `NO LISTENER` zero (the renderer's empty-match branch).
#[test]
fn search_matches_port_process_and_address() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 22, Some("sshd")),
        udp("224.0.0.251".parse().unwrap(), 5353),
    ];
    let view = build_ports_view(&rows, &[]);
    assert!(group_matches(&view.groups[0], ""));
    assert!(group_matches(&view.groups[0], "22"));
    assert!(group_matches(&view.groups[0], "SSH"));
    assert!(group_matches(&view.groups[1], "224.0.0"));
    assert!(view.groups.iter().all(|g| !group_matches(g, "8080")));
}

/// The census counts the lens rows (sockets, not groups) and carries the
/// shipped coverage caveat.
#[test]
fn census_counts_sockets_not_groups() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 22, Some("sshd")),
        listen("::".parse().unwrap(), 22, Some("sshd")),
        udp("0.0.0.0".parse().unwrap(), 5353),
    ];
    let view = build_ports_view(&rows, &[]);
    assert_eq!(view.census.total(), 3);
    assert_eq!(view.census.tcp_listeners, 2);
    assert_eq!(view.census.udp_unconn, 1);
    // The UDP row has no pid (unresolved) → the honest PARTIAL caveat,
    // never a fabricated Full.
    assert_eq!(view.census.resolved, 2);
    assert_eq!(view.census.coverage, OwnerCoverage::Partial);
    assert_eq!(view.groups.len(), 2);
    // Dual-stack grouping: both families answer "who owns port 22?".
    let group = view.groups.iter().find(|g| g.lport == 22).expect("22");
    assert_eq!(group.class, PortClass::WellKnown);
}

/// QW8b/M3: the ledger body's filler rules let the body take its remaining
/// height — one per row pitch below the last drawn row, tiling exactly down
/// to (never past) the body bottom; an overflowing list leaves nothing to
/// rule.
#[test]
fn ledger_fill_rules_take_the_body_height() {
    let body = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1240.0, 390.0));
    // 4 drawn rows: COLS_H 20 + 4×26 = 124 is the first rule (the last row's
    // bottom boundary), tiling the 26px pitch to 384 ≤ 389.5.
    let ys = super::ports::ledger_fill_rule_ys(body, 4);
    assert_eq!(ys.first(), Some(&124.0));
    assert!(ys.last().is_some_and(|y| *y <= body.max.y - 0.5));
    for pair in ys.windows(2) {
        assert_eq!((pair[1] - pair[0]) as i32, 26, "the pitch tiles exactly");
    }
    // An overflowing list fills the body — nothing left to rule.
    assert!(super::ports::ledger_fill_rule_ys(body, 100).is_empty());
}
