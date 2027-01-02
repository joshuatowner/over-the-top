//! N3 regression tests: the ledger's grouping rule sinks LOCAL endpoints
//! to the bottom — within a group, remote rows ride ahead of the LOCAL
//! tail (geo LOCAL short-circuit or no remote endpoint); across groups,
//! remote-carrying groups ride ahead of the local-only groups (count-desc
//! / first-appearance tiebreaks preserved inside each tier). Pure data —
//! no context, no host.

use ott_core::{GeoStatus, Proto, SocketRow, SocketState};

use crate::widgets::global_network::{GeoLabel, GlobalNetworkState, LOCAL, UNRESOLVED};

/// N3: LOCAL endpoints sink to the bottom — within a group, remote rows
/// ride ahead of the LOCAL tail (geo LOCAL short-circuit or no remote
/// endpoint); across groups, remote-carrying groups ride ahead of the
/// local-only groups (count-desc / first-appearance tiebreaks preserved
/// inside each tier).
#[test]
fn local_rows_and_groups_sort_to_the_bottom() {
    let rows = vec![
        // web: a listener (no remote), a remote EST and a LOCAL-peer EST.
        row(22, None, SocketState::Listen, Some("web")),
        row(
            51820,
            Some("93.184.216.34"),
            SocketState::Established,
            Some("web"),
        ),
        row(
            51821,
            Some("192.168.1.50"),
            SocketState::Established,
            Some("web"),
        ),
        // alpha: one remote EST.
        row(
            51830,
            Some("1.1.1.1"),
            SocketState::Established,
            Some("alpha"),
        ),
        // beta: two local-only rows (a listener + an idle UDP).
        row(80, None, SocketState::Listen, Some("beta")),
        row(5353, None, SocketState::Udp, Some("beta")),
    ];
    let labels = vec![
        label(UNRESOLVED), // web listener
        label("US"),       // web remote EST
        label(LOCAL),      // web LOCAL peer
        label("JP"),       // alpha remote EST
        label(UNRESOLVED), // beta listener
        label(UNRESOLVED), // beta UDP
    ];
    let state = GlobalNetworkState::build("ott-hud", "josh", rows, GeoStatus::Missing, labels);
    let groups = state.groups();
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["web", "alpha", "beta"],
        "remote-carrying groups ride ahead of the local-only group"
    );
    // Within web: the remote EST rides first, then the LOCAL-peer EST,
    // then the listener tail.
    let web = groups.iter().find(|g| g.name == "web").expect("web");
    let order: Vec<u16> = web
        .rows
        .iter()
        .map(|&i| state.rows()[i].row.lport)
        .collect();
    assert_eq!(
        order,
        vec![51820, 51821, 22],
        "remote rows ahead of the LOCAL tail"
    );
}

/// The unresolved `—` group stays last even when its rows carry remotes
/// (the r2 grammar outranks the N3 tier split).
#[test]
fn unresolved_group_stays_last_under_the_n3_tiers() {
    let rows = vec![
        // local-only group with two rows (would lead a plain count-desc).
        row(80, None, SocketState::Listen, Some("beta")),
        row(5353, None, SocketState::Udp, Some("beta")),
        // the unresolved group: one remote EST + one listener.
        row(51830, Some("203.0.113.45"), SocketState::Established, None),
        row(9999, None, SocketState::Listen, None),
    ];
    let labels = vec![
        label(UNRESOLVED), // beta listener
        label(UNRESOLVED), // beta UDP
        label(UNRESOLVED), // unresolved remote EST (DB miss)
        label(UNRESOLVED), // unresolved listener
    ];
    let state = GlobalNetworkState::build("ott-hud", "josh", rows, GeoStatus::Missing, labels);
    let groups = state.groups();
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, vec!["beta", UNRESOLVED], "`—` sorts last");
}

/// One fixture row for the N3 sort pins (the churn key never rides it).
fn row(lport: u16, raddr: Option<&str>, state: SocketState, proc: Option<&str>) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: "192.168.1.42".parse().expect("fixture v4"),
        lport,
        raddr: raddr.map(|a| a.parse().expect("fixture addr")),
        rport: raddr.map(|_| 443),
        state,
        uid: Some(1000),
        pid: proc.map(|_| 42),
        proc_name: proc.map(str::to_owned),
    }
}

/// One geo label for the N3 sort pins (the cc token is all it rides).
fn label(cc: &str) -> GeoLabel {
    GeoLabel {
        cc: cc.to_owned(),
        ..GeoLabel::default()
    }
}
