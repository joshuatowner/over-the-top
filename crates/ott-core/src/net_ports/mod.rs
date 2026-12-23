//! UN2: the PORTS pure classifier + grouped view model (NP3 §1,
//! SYNTHESIS §5 P1) — a lens over the shipped
//! [`net_sockets`](crate::net_sockets) rows with **zero new
//! collectors**: no new parsing, no new deps, no new syscalls.
//!
//! The PORTS tab answers "what is this machine bound on, and who owns
//! it?" over the same rows the GLOBAL lens churns through:
//!
//! - **Lens filter (NP3 §1.1):** TCP `st=0A` LISTEN rows + unconnected
//!   UDP rows (the shipped unspecified-remote rule). Churn states
//!   (EST/TIME_WAIT) and connected UDP belong to the GLOBAL lens.
//! - **Bind scope (NP3 §1.2):** [`classify_exposure`] is a pure
//!   function of `laddr` — `::ffff:x.x.x.x` unwraps **first** (the
//!   embedded v4 is classified; the row keeps its v6 family marker for
//!   display), then loopback → unspecified → multicast → link-local →
//!   iface membership → [`Exposure::Other`]. `EXPOSED` here means
//!   **bind scope only** — firewall state is unreadable unprivileged,
//!   so no class may ever render as a reachability verdict.
//! - **Port class (NP3 §1.3):** static IANA ranges (well-known /
//!   registered / dynamic) — a dim label, never an alarm.
//! - **Grouping (NP3 §1.5):** rows group by `(proto, lport)` so "who
//!   owns port 22?" is one answer over a dual-stack bind
//!   (`0.0.0.0:22` + `[::]:22`), and multiplicity counters replace
//!   both silent dedupe and 23 identical mDNS rows.
//! - **Ownership honesty (NP3 §4):** the lens reuses the shipped
//!   [`OwnerCoverage`] caveat; unresolved rows keep whatever the
//!   platform gave — `— (uid 0)` on Linux, `— (pid N)` on Windows,
//!   bare `—` when nothing — never a fabricated process name
//!   ([`owner_token`]).
//! - **UDP honesty (NP3 §4 rule 3):** unconnected UDP is *not* a
//!   listener (a DHCPv6 client socket is indistinguishable from one in
//!   the table) — [`RowLabel::UdpUnconn`], never `LISTENING`.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`. The iface
//! join is `(name, sysinfo::IpNetwork)` pairs — exactly what
//! `NetworkData::ip_networks()` hands out per interface (sysinfo is a
//! shipped ott-core dep; zero new crates). Empty iface data collapses
//! [`Exposure::Iface`] to [`Exposure::Other`] (honest, never guessed).

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;

use sysinfo::IpNetwork;

use crate::net_sockets::{owner_coverage, OwnerCoverage, Proto, SocketRow, SocketState};

/// Bind-scope class of one socket's local address (NP3 §1.2).
///
/// Every class is **bind scope only** — firewall state is unreadable
/// unprivileged, so no class may ever be rendered as a reachability
/// verdict ("internet-visible" is never asserted in either direction).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exposure {
    /// `127.0.0.0/8` / `::1` — this host only (`LOCAL`).
    Loopback,
    /// `0.0.0.0` / `::` — every local interface (`BIND: ALL IFACES`;
    /// reachability unknown).
    Wildcard,
    /// The address belongs to a local interface network —
    /// `BIND: <name>`.
    Iface(String),
    /// `224.0.0.0/4` / `ff00::/8` — a multicast group bind.
    Multicast,
    /// `169.254.0.0/16` / `fe80::/10` — link-local (dim).
    LinkLocal,
    /// Anything else — a stale bind or an unknown address (dim
    /// `BOUND`); also where [`Exposure::Iface`] degrades when the
    /// caller has no iface data.
    Other,
}

/// The NP3 §4 rule 6 unwrap: `::ffff:x.x.x.x` resolves to the embedded
/// `x.x.x.x`; every other address is returned unchanged. Classifiers
/// and renders both go through this — a naive classifier mislabels
/// `::ffff:127.0.0.1` as OTHER and `::ffff:224.0.0.251` as IFACE
/// (both shapes occur on real hosts). The *row* keeps its v6 family
/// marker for display; only the classification/render address unwraps.
pub fn unwrap_v4_mapped(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
        v4 => v4,
    }
}

/// Classify one local address (NP3 §1.2). `ifaces` is the
/// `(name, sysinfo::IpNetwork)` join — exactly what
/// `NetworkData::ip_networks()` hands out per interface; empty iface
/// data collapses [`Exposure::Iface`] to [`Exposure::Other`] (honest,
/// never guessed).
///
/// Evaluation order matters (NP3 §1.2): unwrap `::ffff:` **first**,
/// then loopback → unspecified → multicast → link-local → iface
/// membership → [`Exposure::Other`]. A naive order mislabels
/// `224.0.0.251` as IFACE and `::ffff:127.0.0.1` as OTHER — both
/// shapes occur on real hosts.
pub fn classify_exposure(laddr: IpAddr, ifaces: &[(String, IpNetwork)]) -> Exposure {
    let addr = unwrap_v4_mapped(laddr);
    if addr.is_loopback() {
        return Exposure::Loopback;
    }
    if addr.is_unspecified() {
        return Exposure::Wildcard;
    }
    if addr.is_multicast() {
        return Exposure::Multicast;
    }
    if is_link_local(addr) {
        return Exposure::LinkLocal;
    }
    if let Some((name, _)) = ifaces.iter().find(|(_, net)| net_contains(net, addr)) {
        return Exposure::Iface(name.clone());
    }
    Exposure::Other
}

/// CIDR membership for sysinfo's flat [`IpNetwork`] (interface address
/// and prefix — the network base is *not* stored): both sides mask
/// with the prefix before comparing, so a `192.168.1.42/24` iface
/// entry joins `192.168.1.0/24`-style membership exactly. Families
/// must match; an out-of-range prefix never matches (honest, never
/// guessed).
fn net_contains(net: &IpNetwork, addr: IpAddr) -> bool {
    match (addr, net.addr) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = v4_mask(net.prefix);
            net.prefix <= 32 && (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let mask = v6_mask(net.prefix);
            net.prefix <= 128 && (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

/// Top-`prefix`-bits mask for v4 (total — any prefix, never a shift panic).
fn v4_mask(prefix: u8) -> u32 {
    match prefix.min(32) {
        0 => 0,
        p => u32::MAX << (32 - p),
    }
}

/// Top-`prefix`-bits mask for v6 (total — any prefix, never a shift panic).
fn v6_mask(prefix: u8) -> u128 {
    match prefix.min(128) {
        0 => 0,
        p => u128::MAX << (128 - p),
    }
}

/// `169.254.0.0/16` (v4) / `fe80::/10` (v6) — [`IpAddr`] has no
/// combined v4 link-local predicate (`is_unicast_link_local` is
/// v6-only), so the families are checked per variant.
fn is_link_local(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unicast_link_local(),
    }
}

/// IANA port class (NP3 §1.3) — a **static** label, never an alarm:
/// the chips stay dim grayscale and `#c40606` never fires in this lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PortClass {
    /// 0–1023 — system ports. A sub-1024 bind implies a privileged
    /// binder on Linux/macOS; the uid cross-check is a caller-side,
    /// platform-gated concern — never applied cross-platform.
    WellKnown,
    /// 1024–49151 — registered/user ports.
    Registered,
    /// 49152–65535 — dynamic/ephemeral ports.
    Dynamic,
}

/// The static IANA class of one port (NP3 §1.3, zero I/O).
pub fn port_class(port: u16) -> PortClass {
    match port {
        0..=1023 => PortClass::WellKnown,
        1024..=49151 => PortClass::Registered,
        _ => PortClass::Dynamic,
    }
}

/// Honest state token for a PORTS-lens row (NP3 §4 rule 3) — the type
/// system itself forbids labeling UDP `LISTENING`: unconnected UDP is
/// a superset of listeners (a DHCPv6 client socket is
/// indistinguishable from one in the table), and the Windows MIB
/// carries no UDP state at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLabel {
    /// TCP `st=0A` — a real listener.
    Listening,
    /// Unconnected UDP — bound; service-hood is carried by the
    /// port-class chip, never by the word LISTENING.
    UdpUnconn,
}

/// The PORTS lens filter (NP3 §1.1): TCP LISTEN rows + unconnected UDP
/// rows (the shipped unspecified-remote rule). Everything else — churn
/// states, connected UDP — belongs to the GLOBAL lens.
pub fn is_ports_row(row: &SocketRow) -> bool {
    match row.proto {
        Proto::Tcp => row.state == SocketState::Listen,
        Proto::Udp => row.raddr.is_none(),
    }
}

/// The honest owner cell of one row (NP3 §4's platform-shaped degrade
/// chain, derived from what the platform actually gave the row — never
/// a fabricated name):
///
/// - resolved: `name (pid) · uid N` (Linux) / `name (pid)` (Windows —
///   the MIB has no uid column);
/// - name unknown, pid known: `— (pid N)` (a protected process);
/// - name known, pid unknown: the name alone (the r2 `dhclient` row —
///   the fd walk could not attribute the pid, but the name is real);
/// - pid unknown, uid known: `— (uid N)` (the Linux kernel-table uid
///   column is always present — never a blank owner);
/// - nothing: bare `—`.
pub fn owner_token(row: &SocketRow) -> String {
    match (row.proc_name.as_deref(), row.pid, row.uid) {
        (Some(name), Some(pid), Some(uid)) => format!("{name} ({pid}) · uid {uid}"),
        (Some(name), Some(pid), None) => format!("{name} ({pid})"),
        (Some(name), None, Some(uid)) => format!("{name} · uid {uid}"),
        (Some(name), None, None) => name.to_owned(),
        (None, Some(pid), Some(uid)) => format!("— (pid {pid}) · uid {uid}"),
        (None, Some(pid), None) => format!("— (pid {pid})"),
        (None, None, Some(uid)) => format!("— (uid {uid})"),
        (None, None, None) => "—".to_owned(),
    }
}

/// One socket in the PORTS lens — the shipped row + its bind-scope
/// classification. The row keeps its raw family (`laddr`'s `V4`/`V6`
/// variant): a `::ffff:127.0.0.1` bind renders as `127.0.0.1` with a
/// `v6` family marker (NP3 §4 rule 6), while [`Exposure`] classifies
/// the embedded v4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortMember {
    /// The shipped socket row (owned — the view is a per-tick snapshot).
    pub row: SocketRow,
    /// Bind scope of [`PortMember::row`]'s `laddr` (NP3 §1.2).
    pub exposure: Exposure,
}

impl PortMember {
    /// The honest state token (NP3 §4 rule 3): TCP lens rows are
    /// listeners; UDP lens rows are `UDP · UNCONN`, never `LISTENING`.
    pub fn label(&self) -> RowLabel {
        match self.row.proto {
            Proto::Tcp => RowLabel::Listening,
            Proto::Udp => RowLabel::UdpUnconn,
        }
    }
}

/// One `(proto, lport)` group — "who owns port 8080?" answers with one
/// group, not one row per family (NP3 §1.5): a dual-stack service
/// (`0.0.0.0:22` + `[::]:22`) carries both binds as members, and a
/// 23-socket mDNS bind carries its multiplicity instead of 23
/// identical rows (never silently deduped — the sockets are real).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortGroup {
    /// Transport protocol of the group's rows.
    pub proto: Proto,
    /// Local port (host order).
    pub lport: u16,
    /// Static IANA class of [`PortGroup::lport`] (NP3 §1.3).
    pub class: PortClass,
    /// Member sockets, each with its own bind scope — families and
    /// exposures may differ inside one group; the ledger shows
    /// per-member chips.
    pub members: Vec<PortMember>,
}

impl PortGroup {
    /// Distinct owning pids in the group (the `×23 sockets · chrome
    /// (×2 pids)` multiplicity counter; unresolved rows carry no pid
    /// and never inflate the count).
    pub fn distinct_pids(&self) -> usize {
        self.members
            .iter()
            .filter_map(|m| m.row.pid)
            .collect::<HashSet<u32>>()
            .len()
    }
}

/// The PORTS census strip (NP3 §1.4): lens totals + the shipped
/// ownership caveat — the `52 sockets · PARTIAL-OWNERSHIP 46/52` chip
/// pair, counted over lens rows (sockets, not groups).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortsCensus {
    /// TCP LISTEN rows in the lens.
    pub tcp_listeners: usize,
    /// Unconnected UDP rows in the lens.
    pub udp_unconn: usize,
    /// Lens rows with a resolved owning pid.
    pub resolved: usize,
    /// Ownership coverage over the lens rows (the `PARTIAL-OWNERSHIP`
    /// annunciator trigger — the ratio is the UI's call).
    pub coverage: OwnerCoverage,
}

impl PortsCensus {
    /// Total lens sockets (TCP listeners + unconnected UDP).
    pub fn total(&self) -> usize {
        self.tcp_listeners + self.udp_unconn
    }
}

/// The PORTS lens view model (NP3 §6 P1): filtered → classified →
/// grouped, zero new collectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortsView {
    /// `(proto, lport)` groups, deterministically ordered (proto, then
    /// port ascending).
    pub groups: Vec<PortGroup>,
    /// The census strip counts over the lens rows.
    pub census: PortsCensus,
}

/// Live iface-address join: every `(interface name, IpNetwork)` pair the
/// platform reports (sysinfo's refreshed [`sysinfo::Networks`] list —
/// exactly the per-interface `ip_networks()` the classifier consumes).
/// Unreadable → empty, and the classifier degrades [`Exposure::Iface`]
/// to [`Exposure::Other`] (honest, never guessed).
pub fn live_iface_networks() -> Vec<(String, IpNetwork)> {
    let Ok(networks) = sysinfo::Networks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, data) in networks.iter() {
        for net in data.ip_networks() {
            out.push((name.to_string_lossy().into_owned(), *net));
        }
    }
    out
}

/// [`build_ports_view`] over the live iface join — the PORTS tab's
/// per-frame seam (the UI crates carry no sysinfo dep; the join happens
/// here, in the crate that owns it).
pub fn build_live_ports_view(rows: &[SocketRow]) -> PortsView {
    build_ports_view(rows, &live_iface_networks())
}

/// Build the PORTS lens view over shipped [`SocketRow`]s (NP3 §6 P1):
/// keep [`is_ports_row`] rows, classify each `laddr` against `ifaces`
/// (the `(name, sysinfo::IpNetwork)` iface join; empty degrades
/// [`Exposure::Iface`] to [`Exposure::Other`]), group by `(proto,
/// lport)`, and census the lens with the shipped [`OwnerCoverage`].
pub fn build_ports_view(rows: &[SocketRow], ifaces: &[(String, IpNetwork)]) -> PortsView {
    let lens: Vec<SocketRow> = rows.iter().filter(|r| is_ports_row(r)).cloned().collect();
    let mut buckets: BTreeMap<(Proto, u16), Vec<SocketRow>> = BTreeMap::new();
    for row in &lens {
        buckets
            .entry((row.proto, row.lport))
            .or_default()
            .push(row.clone());
    }
    let groups = buckets
        .into_iter()
        .map(|((proto, lport), members)| {
            let members = members
                .into_iter()
                .map(|row| {
                    let exposure = classify_exposure(row.laddr, ifaces);
                    PortMember { row, exposure }
                })
                .collect();
            PortGroup {
                proto,
                lport,
                class: port_class(lport),
                members,
            }
        })
        .collect();
    let tcp_listeners = lens.iter().filter(|r| r.proto == Proto::Tcp).count();
    let resolved = lens.iter().filter(|r| r.pid.is_some()).count();
    PortsView {
        groups,
        census: PortsCensus {
            tcp_listeners,
            udp_unconn: lens.len() - tcp_listeners,
            resolved,
            coverage: owner_coverage(&lens),
        },
    }
}

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod tests;
