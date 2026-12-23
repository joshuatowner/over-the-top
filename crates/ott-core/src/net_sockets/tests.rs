//! GN1 contract tests: the E15 §6 / r2 18-row mock table, owner
//! coverage derivation, the churn diff stream and the deterministic
//! sample contract (parser fixtures live in `procfs_tests`).

use std::net::{IpAddr, Ipv6Addr};

use super::{
    owner_coverage, MockSocketProvider, OwnerCoverage, Proto, SocketChurnTracker, SocketProvider,
    SocketRow, SocketState,
};

/// The standard mock table (provider-sorted).
fn mock() -> Vec<SocketRow> {
    MockSocketProvider::standard().sample_sockets()
}

/// Rows belonging to one process name.
fn rows_for<'a>(rows: &'a [SocketRow], proc_name: &str) -> Vec<&'a SocketRow> {
    rows.iter()
        .filter(|r| r.proc_name.as_deref() == Some(proc_name))
        .collect()
}

/// E15 §6 table totals: 18 rows — 12 ESTABLISHED, 3 LISTEN, 2 UDP,
/// 1 TIME_WAIT (the r2 header chip row, verbatim).
#[test]
fn mock_table_matches_e15_counts() {
    let rows = mock();
    assert_eq!(rows.len(), 18);
    let count = |s: SocketState| rows.iter().filter(|r| r.state == s).count();
    assert_eq!(count(SocketState::Established), 12);
    assert_eq!(count(SocketState::Listen), 3);
    assert_eq!(count(SocketState::Udp), 2);
    assert_eq!(count(SocketState::TimeWait), 1);
    // No stray states leak into the ledger.
    assert!(rows.iter().all(|r| matches!(
        r.state,
        SocketState::Established | SocketState::Listen | SocketState::Udp | SocketState::TimeWait
    )));
}

/// The multi-country discord story (the task's headline fixture):
/// 4 ESTABLISHED rows, pid 4821, josh's uid, one arc per country —
/// US · DE · JP · SG, all :443 (the r2 process-filter render).
#[test]
fn mock_discord_multicountry_story() {
    let rows = mock();
    let discord = rows_for(&rows, "discord");
    assert_eq!(discord.len(), 4);
    let mut remotes: Vec<(String, u16)> = discord
        .iter()
        .map(|r| {
            assert_eq!(r.proto, Proto::Tcp);
            assert_eq!(r.state, SocketState::Established);
            assert_eq!(r.pid, Some(4821));
            assert_eq!(r.uid, Some(1000));
            (r.raddr.unwrap().to_string(), r.rport.unwrap())
        })
        .collect();
    remotes.sort();
    assert_eq!(
        remotes,
        vec![
            ("139.180.14.8".to_owned(), 443),    // SG
            ("141.193.213.21".to_owned(), 443),  // JP
            ("158.175.128.96".to_owned(), 443),  // DE
            ("162.159.130.233".to_owned(), 443), // US
        ]
    );
}

/// The 3 LISTEN rows carry no remote endpoint (E15 §5 `None` rule)
/// and the §6 identities: sshd `0.0.0.0:22`, node `127.0.0.1:9229`,
/// the unresolved `[::]:8443`.
#[test]
fn mock_listeners_have_no_remote() {
    let rows = mock();
    let listeners: Vec<&SocketRow> = rows
        .iter()
        .filter(|r| r.state == SocketState::Listen)
        .collect();
    assert_eq!(listeners.len(), 3);
    for r in &listeners {
        assert_eq!(
            r.raddr, None,
            "listener {}:{} must have no remote",
            r.laddr, r.lport
        );
        assert_eq!(r.rport, None);
    }
    let sshd = listeners.iter().find(|r| r.lport == 22).expect("sshd row");
    assert_eq!(sshd.laddr.to_string(), "0.0.0.0");
    assert_eq!(sshd.pid, Some(812));
    assert_eq!(sshd.proc_name.as_deref(), Some("sshd"));
    assert!(listeners
        .iter()
        .any(|r| r.lport == 9229 && r.pid == Some(2904)));
    assert!(listeners
        .iter()
        .any(|r| r.laddr == IpAddr::V6(Ipv6Addr::UNSPECIFIED)
            && r.lport == 8443
            && r.pid.is_none()));
}

/// The 2 UDP rows: avahi idle (no remote) and the dhclient connected
/// `192.168.1.9:68 → 255.255.255.255:67` LOCAL story — pid unresolved
/// (root daemon) but the process name still known (the r2 row).
#[test]
fn mock_udp_rows() {
    let rows = mock();
    let udp: Vec<&SocketRow> = rows.iter().filter(|r| r.proto == Proto::Udp).collect();
    assert_eq!(udp.len(), 2);
    let avahi = rows_for(&rows, "avahi");
    assert_eq!(avahi.len(), 1);
    assert_eq!(avahi[0].lport, 5353);
    assert_eq!(avahi[0].raddr, None, "idle UDP has no remote");
    assert_eq!(avahi[0].pid, Some(601));
    let dhclient = rows_for(&rows, "dhclient");
    assert_eq!(dhclient.len(), 1);
    assert_eq!(dhclient[0].laddr.to_string(), "192.168.1.9");
    assert_eq!(dhclient[0].lport, 68);
    assert_eq!(dhclient[0].raddr.unwrap().to_string(), "255.255.255.255");
    assert_eq!(dhclient[0].rport, Some(67));
    assert_eq!(dhclient[0].pid, None);
    assert_eq!(dhclient[0].state, SocketState::Udp);
}

/// The ownership story: exactly 3 rows unresolved (dhclient,
/// `203.0.113.45:8443`, `[::]:8443`), 15 resolved → the r2
/// `OWNERSHIP 15/18` footnote + `PARTIAL-OWNERSHIP` chip.
#[test]
fn mock_unresolved_story_is_partial() {
    let rows = mock();
    let unresolved: Vec<&SocketRow> = rows.iter().filter(|r| r.pid.is_none()).collect();
    assert_eq!(unresolved.len(), 3);
    let mut names: Vec<&str> = unresolved
        .iter()
        .map(|r| r.proc_name.as_deref().unwrap_or("—"))
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["dhclient", "—", "—"],
        "the unresolved trio: dhclient (named) + the two anonymous rows"
    );
    let est_unresolved = rows
        .iter()
        .filter(|r| r.state == SocketState::Established && r.pid.is_none())
        .collect::<Vec<_>>();
    assert_eq!(est_unresolved.len(), 1);
    assert_eq!(est_unresolved[0].raddr.unwrap().to_string(), "203.0.113.45");
    assert_eq!(est_unresolved[0].rport, Some(8443));
    assert_eq!(owner_coverage(&rows), OwnerCoverage::Partial);
}

/// [`owner_coverage`] derivation: all-resolved → Full, mixed →
/// Partial, none-resolved → None, empty table → Full (vacuous).
#[test]
fn coverage_derivation() {
    let row = |pid: Option<u32>| SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::from([127, 0, 0, 1]),
        lport: 1,
        raddr: None,
        rport: None,
        state: SocketState::Listen,
        uid: None,
        pid,
        proc_name: None,
    };
    assert_eq!(owner_coverage(&[]), OwnerCoverage::Full);
    assert_eq!(
        owner_coverage(&[row(Some(1)), row(Some(2))]),
        OwnerCoverage::Full
    );
    assert_eq!(
        owner_coverage(&[row(Some(1)), row(None)]),
        OwnerCoverage::Partial
    );
    assert_eq!(owner_coverage(&[row(None), row(None)]), OwnerCoverage::None);
}

/// Churn stream (E15 §2.5): the first observe reports everything as
/// `added`; a stable second poll is silent; removals surface as
/// `closed`, new rows as `added`.
#[test]
fn churn_diffs_consecutive_samples() {
    let mut tracker = SocketChurnTracker::new();
    let rows = mock();
    let first = tracker.observe(&rows);
    assert_eq!(first.added.len(), 18);
    assert!(first.closed.is_empty());

    let steady = tracker.observe(&rows);
    assert!(
        steady.added.is_empty() && steady.closed.is_empty(),
        "stable table must be silent"
    );

    // Drop one row (a closed connection) and add another (a new one).
    let mut next = rows.clone();
    let gone = next.remove(0);
    next.push(row_from(&gone, 9999));
    let diff = tracker.observe(&next);
    assert_eq!(diff.closed.len(), 1);
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.closed[0], gone);
    assert_eq!(diff.added[0].lport, 9999);
}

/// The E15 §2.5 key letter: a state transition (EST → TIME_WAIT) and
/// a pid attribution change both churn `Added` + `Closed` — the row's
/// identity changed, the arc animation gets the honest cross-fade.
#[test]
fn churn_key_includes_state_and_pid() {
    let base = SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::from([192, 168, 1, 42]),
        lport: 51820,
        raddr: Some(IpAddr::from([162, 159, 130, 233])),
        rport: Some(443),
        state: SocketState::Established,
        uid: Some(1000),
        pid: Some(4821),
        proc_name: Some("discord".to_owned()),
    };
    // State transition: same endpoints, TIME_WAIT now.
    let mut tracker = SocketChurnTracker::new();
    tracker.observe(std::slice::from_ref(&base));
    let mut tw = base.clone();
    tw.state = SocketState::TimeWait;
    tw.pid = None; // TIME_WAIT sockets have no owning process
    let diff = tracker.observe(std::slice::from_ref(&tw));
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.closed.len(), 1);
    assert_eq!(diff.closed[0], base);

    // Pid attribution change alone (endpoint + state identical) also
    // churns — pid is part of the documented identity key.
    let mut tracker = SocketChurnTracker::new();
    tracker.observe(std::slice::from_ref(&base));
    let resolved = SocketRow {
        pid: Some(4822),
        ..base.clone()
    };
    let diff = tracker.observe(std::slice::from_ref(&resolved));
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.closed.len(), 1);
}

/// Deterministic sample contract: repeated samples are byte-identical,
/// samples are sorted by the churn key, and the empty seam yields none.
#[test]
fn mock_is_deterministic_and_sorted() {
    let mut provider = MockSocketProvider::standard();
    let first = provider.sample_sockets();
    let second = provider.sample_sockets();
    assert_eq!(first, second, "mock must be byte-stable");
    assert!(MockSocketProvider::empty().sample_sockets().is_empty());

    // Sorted by the churn key: adjacent rows never go backwards.
    let key = |r: &SocketRow| (r.proto, r.laddr, r.lport, r.raddr, r.rport, r.state, r.pid);
    assert!(
        first.windows(2).all(|w| key(&w[0]) <= key(&w[1])),
        "sample must be key-sorted"
    );
}

/// Helper: a copy of `row` with a different local port (the churn
/// test's "new connection" stand-in).
fn row_from(row: &SocketRow, lport: u16) -> SocketRow {
    SocketRow {
        lport,
        ..row.clone()
    }
}

/// GN6: the surface identity helpers always answer with a non-empty,
/// shell-free label — the host resolves from `/proc/sys/kernel/hostname`
/// (or the env fallback), the user from `USER`/`USERNAME` (or the
/// unresolved token). Environment-dependent, so the contract is the
/// shape, never the value.
#[test]
fn surface_identity_helpers_always_answer() {
    assert!(!super::surface_host().is_empty());
    assert!(!super::surface_user().is_empty());
}
