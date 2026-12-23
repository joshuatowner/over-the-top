//! GN1: zero-shell, zero-dep socket enumeration for the Global Network
//! Viz (E15).
//!
//! Contract per `06_global_network/FEASIBILITY.md` §2/§5 and the
//! `06_global_network_r2` reference renders (the 18-row process-grouped
//! endpoint ledger):
//!
//! - **Zero shell, zero new crates:** plain `std::fs` reads of
//!   `/proc/net/{tcp,tcp6,udp,udp6}` + an own-user `/proc/<pid>/fd`
//!   inode→PID walk — no `netstat`/`ss`/`lsof` subprocess, no
//!   `netstat2`/`netsock` crate (E15 §2.4: the unified crates are
//!   low-activity; the `procfs` crate's net parsers are thinner than
//!   rolling our own, ~150 LOC here).
//! - **Defensive parse (E15 §2.1 traps):** `local_address`/`rem_address`
//!   are hex `ADDR:PORT` — IPv4 one little-endian 32-bit word, IPv6 four
//!   words; the port is already host order (the kernel applies `ntohs`
//!   before printing). Malformed rows drop, never panic.
//! - **Ownership honesty (E15 §4):** the fd walk only sees our own
//!   processes' fd dirs (the kernel's unprivileged constraint — the same
//!   one `lsof` lives with; `hidepid=2` hides the rest entirely), so
//!   unresolved rows render `—` and [`OwnerCoverage`] caveats the counts.
//!   No elevation prompt in v1.
//! - **Churn stream (E15 §2.5):** [`SocketChurnTracker`] diffs
//!   consecutive samples on the row identity key
//!   `(proto, family, laddr, lport, raddr, rport, state, pid)` — family
//!   folded into [`IpAddr`] — emitting `Added`/`Closed` events that
//!   drive the map/globe arc fade-in/out.
//! - **Geo is out of scope here:** the country lens (`GeoStatus`,
//!   `per_country` tally, E15 §3) lands in GN2/GN3 over these rows; the
//!   interface-level [`NetworkSnapshot`](crate::network::NetworkSnapshot)
//!   stays untouched — the two layers compose (E15 §5).
//! - **Non-Linux (CG5):** macOS walks the libproc fd table
//!   ([`macos::MacOsNetSockets`] — `lsof -i`'s source, real TCP states
//!   and remote addresses, E15 §2.3); Windows reads the IP-helper
//!   owner-PID tables ([`win32::Win32NetSockets`] — `netstat -ano`'s
//!   source; UDP rows carry no remotes, the MIB has no such fields).
//!   [`ProcNetSockets`] itself stays an empty-list stub elsewhere.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`.

mod macos;
mod mock;
#[cfg(target_os = "linux")]
mod owner;
mod procfs;
mod win32;

pub use mock::MockSocketProvider;
pub use procfs::ProcNetSockets;

// CG5: the platform's socket-table source. macOS runs the libproc fd
// walk, Windows the IP-helper owner-PID tables; every other platform
// keeps the procfs stub's empty list (the ledger renders empty).
// `pub(crate)` — only `sysinfo_provider` consumes it (the app layer
// goes through `SysinfoProvider::sample_socket_table`).
#[cfg(target_os = "macos")]
pub(crate) use macos::MacOsNetSockets as SystemNetSockets;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) use procfs::ProcNetSockets as SystemNetSockets;
#[cfg(target_os = "windows")]
pub(crate) use win32::Win32NetSockets as SystemNetSockets;

use std::collections::HashSet;
use std::net::IpAddr;

/// Transport protocol of a socket row (E15 §5 sketch; the V4/V6 family
/// is folded into [`SocketRow::laddr`]/[`SocketRow::raddr`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proto {
    /// TCP (`/proc/net/tcp` + `/proc/net/tcp6`).
    Tcp,
    /// UDP (`/proc/net/udp` + `/proc/net/udp6`).
    Udp,
}

/// Socket state (E15 §5 `TcpState`). UDP rows carry [`SocketState::Udp`]
/// — the `st` column the kernel prints in the UDP tables is TCP-state
/// noise (`07`/CLOSE for idle sockets, host-verified); connected vs
/// idle UDP is told by the remote endpoint instead (§5: "Udp:
/// Connected/Idle" maps onto `raddr.is_some()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SocketState {
    /// `01` — connection established.
    Established,
    /// `02` — SYN sent, waiting for the reply.
    SynSent,
    /// `03` — SYN received (half-open).
    SynRecv,
    /// `04` — FIN wait 1.
    FinWait1,
    /// `05` — FIN wait 2.
    FinWait2,
    /// `06` — time wait (the r2 churn-demo row).
    TimeWait,
    /// `07` — closed.
    Close,
    /// `08` — close wait.
    CloseWait,
    /// `09` — last ack.
    LastAck,
    /// `0A` — listening (no remote endpoint).
    Listen,
    /// `0B` — closing.
    Closing,
    /// A `/proc/net/udp{,6}` row (no meaningful state column).
    Udp,
    /// A two-hex-digit `st` code outside the canonical `01`–`0B` set —
    /// the row stays, the state degrades (E10 rule 1).
    Unknown,
}

/// One socket-table row (E15 §5 sketch, GN1 scope: no geo columns —
/// GN2 layers those over the table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketRow {
    /// TCP or UDP.
    pub proto: Proto,
    /// Local address — the address family is folded in (`V4`/`V6`).
    pub laddr: IpAddr,
    /// Local port (host order — the kernel prints it pre-`ntohs`).
    pub lport: u16,
    /// Remote address; `None` for LISTEN rows and unconnected UDP (the
    /// kernel prints `0.0.0.0:0`/`:::0` — the unspecified-remote rule).
    pub raddr: Option<IpAddr>,
    /// Remote port; `None` exactly when [`SocketRow::raddr`] is `None`.
    pub rport: Option<u16>,
    /// TCP state code, or [`SocketState::Udp`]/[`SocketState::Unknown`].
    pub state: SocketState,
    /// Owning uid from the kernel table; `None` when unparseable or
    /// unattributed (the mock's cross-user rows).
    pub uid: Option<u32>,
    /// Owning pid via the own-user fd walk; `None` = another user /
    /// kernel / `hidepid` (E15 §4 — renders `—`, never escalated).
    pub pid: Option<u32>,
    /// `/proc/<pid>/comm` of the owning process; `None` when the pid is
    /// unresolved (the r2 ledger's `—` process column).
    pub proc_name: Option<String>,
}

/// Honest caveat on pid attribution across a table (E15 §4): the fd
/// walk only resolves our own processes' sockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerCoverage {
    /// Every row resolved to an owning pid — vacuously true for an
    /// empty table (nothing to caveat).
    Full,
    /// Mixed: some rows resolved, some not (other users / `hidepid`) —
    /// the UI dims a `PARTIAL-OWNERSHIP` chip (E15 §4 puts the chip
    /// trigger at >30 % of ESTABLISHED unresolved; the ratio is the
    /// UI's call from these rows).
    Partial,
    /// Rows exist but none resolved (fd walk impossible — `/proc`
    /// unreadable or fully `hidepid`).
    None,
}

/// Derive [`OwnerCoverage`] from a row set — resolved means
/// `pid.is_some()`; the mock's 15/18 split yields [`OwnerCoverage::Partial`]
/// exactly as the r2 header chip demands.
pub fn owner_coverage(rows: &[SocketRow]) -> OwnerCoverage {
    let resolved = rows.iter().filter(|r| r.pid.is_some()).count();
    match resolved {
        0 if rows.is_empty() => OwnerCoverage::Full,
        0 => OwnerCoverage::None,
        n if n == rows.len() => OwnerCoverage::Full,
        _ => OwnerCoverage::Partial,
    }
}

/// One poll's `Added`/`Closed` churn events (E15 §2.5) — the map/globe
/// arc fade-in/out feed and the "connections in last 60 s" counter
/// input (the counter itself is a UI-layer concern).
#[derive(Debug, Clone, Default)]
pub struct SocketDiff {
    /// Rows present in the new sample but not the previous one.
    pub added: Vec<SocketRow>,
    /// Rows present in the previous sample but not the new one.
    pub closed: Vec<SocketRow>,
}

/// Stateful churn engine: diffs consecutive [`SocketRow`] samples
/// (GN1 seam; the GN6 surface drives it at the 1–2 Hz cadence of
/// E15 §2.5).
///
/// Row identity key (E15 §2.5): `(proto, family, laddr, lport, raddr,
/// rport, state, pid)` — family folded into [`IpAddr`]. Pinned
/// consequences: a state transition (EST → TIME_WAIT) and a pid
/// attribution change each emit `Added` + `Closed` for the endpoints —
/// the row's identity did change, and the arc animation gets the
/// honest cross-fade.
#[derive(Debug, Default)]
pub struct SocketChurnTracker {
    prev: Vec<SocketRow>,
}

impl SocketChurnTracker {
    /// New empty tracker — the first `observe` reports every row as
    /// `added` (the baseline starts empty; like
    /// [`crate::disk_io::DiskIoTracker`]'s first feed, there is simply
    /// no previous window to diff against).
    pub fn new() -> Self {
        Self::default()
    }

    /// Diff `rows` against the previous sample and store `rows` as the
    /// new baseline.
    pub fn observe(&mut self, rows: &[SocketRow]) -> SocketDiff {
        let prev_keys: HashSet<SocketKey> = self.prev.iter().map(row_key).collect();
        let next_keys: HashSet<SocketKey> = rows.iter().map(row_key).collect();
        let added = rows
            .iter()
            .filter(|r| !prev_keys.contains(&row_key(r)))
            .cloned()
            .collect();
        let closed = self
            .prev
            .iter()
            .filter(|r| !next_keys.contains(&row_key(r)))
            .cloned()
            .collect();
        self.prev = rows.to_vec();
        SocketDiff { added, closed }
    }
}

/// Row identity for the churn diff (E15 §2.5 key; family folded into
/// the address fields). Internal — the tracker owns it; also the
/// deterministic sample ordering key (see [`sort_socket_rows`]).
type SocketKey = (
    Proto,
    IpAddr,
    u16,
    Option<IpAddr>,
    Option<u16>,
    SocketState,
    Option<u32>,
);

/// The E15 §2.5 identity key of one row.
fn row_key(row: &SocketRow) -> SocketKey {
    (
        row.proto, row.laddr, row.lport, row.raddr, row.rport, row.state, row.pid,
    )
}

/// Deterministic sample ordering: sort by the churn key (the kernel's
/// row order is stable per boot but not contractual — E15 §2.5).
pub(crate) fn sort_socket_rows(rows: &mut [SocketRow]) {
    rows.sort_by_key(row_key);
}

/// Source of the socket table (GN1 seam; GN3/GN6 wire the ledger and
/// the map/globe lenses to it).
///
/// Implementations must be cheap enough for a 1–2 Hz poll tick
/// (E15 §2.5: four sub-ms `/proc/net` reads + a few-ms fd walk);
/// blocking work belongs on the caller's thread. Default: no sockets
/// (the non-Linux / container seam — the ledger renders empty).
pub trait SocketProvider: Send {
    /// Fresh socket rows, sorted by the churn key; empty when the
    /// tables are unreadable.
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        Vec::new()
    }
}

/// GN6: one Global Network tick's payload — the socket rows, their
/// per-row geo hits (parallel to [`rows`](Self::rows); rows without a
/// remote endpoint carry the honest empty hit) and the geo layer's load
/// state the surface chips report. The app layer feeds one of these into
/// its shared surface state per cadence tick; providers own the geo
/// backend so the app never branches on provider kind.
#[derive(Debug, Clone, PartialEq)]
pub struct SocketTable {
    /// Fresh socket rows (provider-sorted, churn-key order).
    pub rows: Vec<SocketRow>,
    /// Geo hits parallel to [`rows`](Self::rows).
    pub hits: Vec<crate::geoip::GeoHit>,
    /// The resolver's load state (`GEO LOADED` / `GEO-OFFLINE` chip).
    pub geo: crate::geoip::GeoStatus,
}

impl SocketTable {
    /// The empty table: no rows, GEO-OFFLINE — the surface's honest zero
    /// state (the container / non-Linux seam, E15 §3.4 per-field degrade).
    pub fn empty() -> Self {
        Self {
            rows: Vec::new(),
            hits: Vec::new(),
            geo: crate::geoip::GeoStatus::Missing,
        }
    }
}

/// GN6: the host label of the Global Network surface header — the
/// zero-shell `/proc/sys/kernel/hostname` read, the `HOSTNAME` env as
/// fallback, `"localhost"` last (honest, never a shell-out; resolved
/// once per process by the app layer).
pub fn surface_host() -> String {
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    std::env::var("HOSTNAME").unwrap_or_else(|_| "localhost".to_owned())
}

/// GN6: the user label of the Global Network surface header — `USER`
/// (Unix) / `USERNAME` (Windows) from the environment, the ledger's
/// unresolved token `"—"` when neither is set (never an elevation
/// prompt — E15 §4's honesty contract).
pub fn surface_user() -> String {
    ["USER", "USERNAME"]
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "—".to_owned())
}

#[cfg(test)]
mod macos_tests;
#[cfg(test)]
mod procfs_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod win32_tests;
