//! W2 PORTS-tab contract tests (OPT 1): the bind token / ink grammar, the
//! process / pid cells with the `+N` multiplicity suffix and the honest
//! degrade, the port-sort + filter seams, the caret / hit / filter-box
//! geometry and the NP3 §1.5 search contract. Pure data — no context,
//! no host.

use ott_core::{
    net_ports::{build_ports_view, Exposure},
    OwnerCoverage, Proto, SocketRow, SocketState,
};

use super::ports::{
    bind_ink, bind_token, caret_points, filter_box_rect, group_matches, pid_cell,
    port_sort_hit_rect, process_cell, process_ink, proto_label, sorted_groups, TOOLBAR_H,
};
use crate::theme;
use eframe::egui::{self, Rect};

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

/// One listener with nothing resolved (the bare `—` degrade).
fn bare(laddr: std::net::IpAddr, lport: u16) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr,
        lport,
        raddr: None,
        rport: None,
        state: SocketState::Listen,
        uid: None,
        pid: None,
        proc_name: None,
    }
}

/// W2 OPT 1: the BIND cell states the bind address itself — port
/// stripped, `::ffff:` v4-mapped binds rendered through their embedded v4
/// (the NP3 §4 rule 6 unwrap).
#[test]
fn bind_token_strips_the_port_and_unwraps_v4_mapped() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 22, Some("sshd")),
        listen("::".parse().unwrap(), 8443, None),
        listen("::ffff:127.0.0.1".parse().unwrap(), 9229, Some("node")),
        listen("127.0.0.1".parse().unwrap(), 3000, Some("node")),
    ];
    let view = build_ports_view(&rows, &[]);
    let tok = |port| {
        bind_token(
            &view
                .groups
                .iter()
                .find(|g| g.lport == port)
                .expect("group")
                .members[0],
        )
    };
    assert_eq!(tok(22), "0.0.0.0");
    assert_eq!(tok(8443), "::");
    assert_eq!(tok(9229), "127.0.0.1");
    assert_eq!(tok(3000), "127.0.0.1");
}

/// The BIND ink grammar: exposed (`0.0.0.0` / `::`) bright white,
/// loopback (`127.0.0.1` / `::1`) dim, every other scope a quiet step.
#[test]
fn bind_ink_bright_for_exposed_dim_for_loopback() {
    assert_eq!(bind_ink(&Exposure::Wildcard), theme::INK_PRIMARY);
    assert_eq!(bind_ink(&Exposure::Loopback), theme::INK_DIM);
    assert_eq!(bind_ink(&Exposure::Iface("enp11s0".into())), theme::INK_SUB);
    assert_eq!(bind_ink(&Exposure::Multicast), theme::INK_SUB);
    assert_eq!(bind_ink(&Exposure::LinkLocal), theme::INK_SUB);
    assert_eq!(bind_ink(&Exposure::Other), theme::INK_SUB);
}

/// The PROCESS / PID cells: the name (or the honest N2 degrade —
/// `root (uid 0)` / `uid <n>` / `—`, dim ink) + the `+N` multiplicity
/// suffix; the pid rides its own right-aligned cell, `—` when the
/// platform gave none.
#[test]
fn process_and_pid_cells_carry_multiplicity_and_honest_degrade() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 22, Some("sshd")),
        listen("::".parse().unwrap(), 22, Some("sshd")),
    ];
    let view = build_ports_view(&rows, &[]);
    let group = view.groups.iter().find(|g| g.lport == 22).expect("22");
    assert_eq!(process_cell(group), "sshd +1");
    assert_eq!(pid_cell(group), "42");
    assert_eq!(
        process_ink(group),
        theme::INK_PRIMARY,
        "a resolved process rides primary white"
    );
    let single = build_ports_view(
        &[listen("127.0.0.1".parse().unwrap(), 8080, Some("python"))],
        &[],
    );
    assert_eq!(process_cell(&single.groups[0]), "python");
    // Unresolved: uid 0 → `root (uid 0)` (the root-owned daemon whose pid
    // the unprivileged walk hides); any other uid → `uid <n>`; nothing at
    // all → bare `—`. Every degrade rides dim ink.
    let unowned = build_ports_view(&[udp("0.0.0.0".parse().unwrap(), 5353)], &[]);
    assert_eq!(process_cell(&unowned.groups[0]), "root (uid 0)");
    assert_eq!(process_ink(&unowned.groups[0]), theme::INK_DIM);
    assert_eq!(pid_cell(&unowned.groups[0]), "—");
    let user_owned = build_ports_view(
        &[SocketRow {
            proto: Proto::Tcp,
            laddr: "0.0.0.0".parse().unwrap(),
            lport: 8081,
            raddr: None,
            rport: None,
            state: SocketState::Listen,
            uid: Some(1001),
            pid: None,
            proc_name: None,
        }],
        &[],
    );
    assert_eq!(process_cell(&user_owned.groups[0]), "uid 1001");
    assert_eq!(process_ink(&user_owned.groups[0]), theme::INK_DIM);
    let nothing = build_ports_view(&[bare("0.0.0.0".parse().unwrap(), 9999)], &[]);
    assert_eq!(process_cell(&nothing.groups[0]), "—");
    assert_eq!(process_ink(&nothing.groups[0]), theme::INK_DIM);
    assert_eq!(pid_cell(&nothing.groups[0]), "—");
}

/// The transport token (`TCP` / `UDP`).
#[test]
fn proto_tokens_are_tcp_and_udp() {
    assert_eq!(proto_label(Proto::Tcp), "TCP");
    assert_eq!(proto_label(Proto::Udp), "UDP");
}

/// The sort seam: the filter first (NP3 §1.5), then the port order —
/// ascending by default, the PORT header flipping it descending.
#[test]
fn sorted_groups_rides_the_filter_and_the_direction() {
    let rows = vec![
        listen("0.0.0.0".parse().unwrap(), 8443, Some("docker-proxy")),
        udp("224.0.0.251".parse().unwrap(), 5353),
        listen("127.0.0.1".parse().unwrap(), 22, Some("sshd")),
    ];
    let view = build_ports_view(&rows, &[]);
    let ports = |desc| {
        sorted_groups(&view, "", desc)
            .iter()
            .map(|g| g.lport)
            .collect::<Vec<u16>>()
    };
    assert_eq!(ports(false), vec![22, 5353, 8443]);
    assert_eq!(ports(true), vec![8443, 5353, 22]);
    let filtered: Vec<u16> = sorted_groups(&view, "SSH", false)
        .iter()
        .map(|g| g.lport)
        .collect();
    assert_eq!(filtered, vec![22]);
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

/// The painted sort caret: apex up for ascending, down for descending —
/// the geometry the painter emits (pure, pin-able).
#[test]
fn caret_points_flip_with_the_direction() {
    assert_eq!(
        caret_points(10.0, 20.0, false),
        [
            egui::pos2(10.0, 22.0),
            egui::pos2(16.0, 22.0),
            egui::pos2(13.0, 17.0),
        ]
    );
    assert_eq!(
        caret_points(10.0, 20.0, true),
        [
            egui::pos2(10.0, 18.0),
            egui::pos2(16.0, 18.0),
            egui::pos2(13.0, 23.0),
        ]
    );
}

/// The header-row geometry: the clickable PORT hit rect spans label +
/// caret + quiet pad; the N2 toolbar filter box reserves the strip's right
/// edge, vertically centred, and degrades to nothing on a body too narrow
/// to host it (never overlap).
#[test]
fn header_hit_and_filter_box_grammar() {
    let header = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1160.0, 26.0));
    let hit = port_sort_hit_rect(header, 12.0, 30.0);
    assert_eq!(hit.min, egui::pos2(8.0, 0.0));
    assert_eq!(hit.max.x, (12.0 - 4.0) + 30.0 + 6.0 + 6.0 + 8.0);
    assert_eq!(hit.height(), 26.0);
    let toolbar = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1160.0, TOOLBAR_H));
    let box_rect = filter_box_rect(toolbar).expect("the wide strip hosts the box");
    assert_eq!(box_rect.width(), 200.0);
    assert_eq!(box_rect.height(), 22.0);
    assert!(box_rect.max.x <= toolbar.max.x - 12.0);
    assert_eq!(box_rect.center().y, TOOLBAR_H / 2.0, "vertically centred");
    let narrow = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(120.0, TOOLBAR_H));
    assert!(filter_box_rect(narrow).is_none());
}

/// The census counts the lens rows (sockets, not groups) and carries the
/// shipped coverage caveat (the strip that painted it is retired — the
/// model seam stays).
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
}
