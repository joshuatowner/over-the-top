//! GN1 deterministic mock table (E15 §6 — the `06_global_network_r2`
//! 18-row ledger contract): 12 ESTABLISHED (7 remote countries + 1
//! LOCAL + 1 unresolved), 3 LISTEN, 2 UDP, 1 TIME_WAIT; the
//! multi-country `discord` story (US · DE · JP · SG) the r2
//! process-filter render answers. Host `ott-hud`, user `josh` (uid
//! 1000 — the real host's), owner coverage Partial (15/18 rows
//! resolved — the r2 `PARTIAL-OWNERSHIP` chip). Byte-stable: sampling
//! never advances state.
//!
//! Local endpoints sit on the SI1 mock `local_ip` (192.168.1.42) with
//! deterministic ephemeral ports (51820+); the r2 ledger renders
//! remote endpoints only, so the local ports are identity plumbing —
//! distinct per row keeps the churn keys unambiguous. The three
//! unresolved rows (dhclient, `203.0.113.45:8443`, `[::]:8443`) carry
//! `pid: None` per the r2 `OWNERSHIP 15/18` footnote; dhclient keeps
//! its process name (the r2 ledger shows `dhclient` with a `—` pid —
//! a root daemon whose fd the walk cannot attribute).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::{sort_socket_rows, Proto, SocketProvider, SocketRow, SocketState};

/// Deterministic [`SocketProvider`] handing out the fixed E15 §6 /
/// r2 18-row table — tests, `--demo` and the GN3–GN7 renders all see
/// the same sockets.
#[derive(Debug, Clone, Copy)]
pub struct MockSocketProvider {
    standard: bool,
}

impl MockSocketProvider {
    /// The E15 §6 18-row contract (r2 ledger order: discord → firefox
    /// → node → sshd → avahi → dhclient → unresolved).
    pub fn standard() -> Self {
        Self { standard: true }
    }

    /// Container seam: no sockets at all (the ledger renders empty).
    pub fn empty() -> Self {
        Self { standard: false }
    }
}

impl SocketProvider for MockSocketProvider {
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        if !self.standard {
            return Vec::new();
        }
        let mut rows = socket_rows();
        sort_socket_rows(&mut rows);
        rows
    }
}

/// Mock home address (the SI1 `local_ip` contract row).
const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 42);
/// josh's uid (E15 §6 "user josh" — the real host's uid).
const UID_JOSH: u32 = 1000;
/// root's uid (sshd / dhclient daemon rows).
const UID_ROOT: u32 = 0;

/// The 18 §6 rows in r2 ledger order (the provider sorts before
/// handing out — the kernel order is not contractual).
fn socket_rows() -> Vec<SocketRow> {
    let mut rows = discord_rows();
    rows.extend(firefox_rows());
    rows.extend(node_rows());
    rows.extend(daemon_rows());
    rows.extend(unresolved_rows());
    rows
}

/// discord — the multi-country story (US · DE · JP · SG, the r2
/// `global_net_process_discord` filter render: 4 country arcs).
fn discord_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(
            51820,
            [162, 159, 130, 233],
            443,
            SocketState::Established,
            Some((4821, "discord")),
        ),
        home_tcp(
            51821,
            [158, 175, 128, 96],
            443,
            SocketState::Established,
            Some((4821, "discord")),
        ),
        home_tcp(
            51822,
            [141, 193, 213, 21],
            443,
            SocketState::Established,
            Some((4821, "discord")),
        ),
        home_tcp(
            51823,
            [139, 180, 14, 8],
            443,
            SocketState::Established,
            Some((4821, "discord")),
        ),
    ]
}

/// firefox — 4 EST across US/BR/GB/FR + the 1 TIME_WAIT churn row.
fn firefox_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(
            51824,
            [151, 101, 65, 69],
            443,
            SocketState::Established,
            Some((3120, "firefox")),
        ),
        home_tcp(
            51825,
            [189, 7, 194, 23],
            443,
            SocketState::Established,
            Some((3120, "firefox")),
        ),
        home_tcp(
            51826,
            [51, 140, 109, 22],
            443,
            SocketState::Established,
            Some((3120, "firefox")),
        ),
        home_tcp(
            51827,
            [35, 180, 44, 12],
            443,
            SocketState::Established,
            Some((3120, "firefox")),
        ),
        home_tcp(
            51828,
            [151, 101, 2, 69],
            443,
            SocketState::TimeWait,
            Some((3120, "firefox")),
        ),
    ]
}

/// node — 2 remote EST (US/JP) + the LOCAL peer + the 9229 debugger
/// listener.
fn node_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(
            51829,
            [104, 18, 32, 7],
            443,
            SocketState::Established,
            Some((2904, "node")),
        ),
        home_tcp(
            51830,
            [133, 11, 104, 22],
            443,
            SocketState::Established,
            Some((2904, "node")),
        ),
        home_tcp(
            51831,
            [192, 168, 1, 50],
            49152,
            SocketState::Established,
            Some((2904, "node")),
        ),
        SocketRow {
            proto: Proto::Tcp,
            laddr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            lport: 9229,
            raddr: None,
            rport: None,
            state: SocketState::Listen,
            uid: Some(UID_JOSH),
            pid: Some(2904),
            proc_name: Some("node".to_owned()),
        },
    ]
}

/// System daemons: the sshd listener (root), avahi mDNS (idle UDP) and
/// dhclient DHCP — connected UDP (the §6 LOCAL story), pid unresolved
/// (root daemon) but the process name still known (the r2 row).
fn daemon_rows() -> Vec<SocketRow> {
    vec![
        // sshd listener (root) — the §6 `0.0.0.0:22` row.
        SocketRow {
            proto: Proto::Tcp,
            laddr: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            lport: 22,
            raddr: None,
            rport: None,
            state: SocketState::Listen,
            uid: Some(UID_ROOT),
            pid: Some(812),
            proc_name: Some("sshd".to_owned()),
        },
        // avahi mDNS — idle UDP (no remote endpoint).
        SocketRow {
            proto: Proto::Udp,
            laddr: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            lport: 5353,
            raddr: None,
            rport: None,
            state: SocketState::Udp,
            uid: Some(113),
            pid: Some(601),
            proc_name: Some("avahi".to_owned()),
        },
        SocketRow {
            proto: Proto::Udp,
            laddr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 9)),
            lport: 68,
            raddr: Some(IpAddr::V4(Ipv4Addr::BROADCAST)),
            rport: Some(67),
            state: SocketState::Udp,
            uid: Some(UID_ROOT),
            pid: None,
            proc_name: Some("dhclient".to_owned()),
        },
    ]
}

/// The unresolved rows — another user / kernel, no elevation (the r2
/// `—` process rows; `203.0.113.45` is TEST-NET-3): the EST row plus
/// the v6 listener, the third `—` row of the 15/18 story.
fn unresolved_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(
            51832,
            [203, 0, 113, 45],
            8443,
            SocketState::Established,
            None,
        ),
        SocketRow {
            proto: Proto::Tcp,
            laddr: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            lport: 8443,
            raddr: None,
            rport: None,
            state: SocketState::Listen,
            uid: None,
            pid: None,
            proc_name: None,
        },
    ]
}

/// One TCP row from the mock home address (13 of the 18 rows): josh's
/// apps carry `(pid, proc)` + `UID_JOSH`; the unresolved EST row passes
/// `None` owner (uid/proc/pid all `—`).
fn home_tcp(
    lport: u16,
    remote: [u8; 4],
    rport: u16,
    state: SocketState,
    owner: Option<(u32, &str)>,
) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::V4(HOME),
        lport,
        raddr: Some(IpAddr::V4(Ipv4Addr::from(remote))),
        rport: Some(rport),
        state,
        uid: owner.map(|_| UID_JOSH),
        pid: owner.map(|(pid, _)| pid),
        proc_name: owner.map(|(_, name)| name.to_owned()),
    }
}
