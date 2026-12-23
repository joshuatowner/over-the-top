//! macOS socket enumeration via the libproc fd walk (CG5,
//! `XPLAT_COLLECTORS.md` §5) — `lsof -i`'s data source without the
//! subprocess: `proc_listallpids` → `proc_pidinfo(PROC_PIDLISTFDS)` →
//! `proc_pidfdinfo(PROC_PIDFDSOCKETINFO)`, all libSystem (zero shell,
//! zero new crates — the records are declared against `proc_info.h`
//! and the walk runs on libc's own declarations).
//!
//! Richer than CG3 assumed (§9 correction): `socket_info` carries the
//! real TCP state (`tcpsi_state`) and the remote addresses — the
//! "state only via sysctl pcblist" claim in XPLAT §5 was wrong. Rows
//! follow the wireshark `process_lookup-macos.c` consumption pattern
//! (the battle-tested reference):
//!
//! - filter `soi_family` ∈ {`AF_INET`, `AF_INET6`};
//! - `soi_kind == SOCKINFO_TCP` → `pri_tcp` (state from `tcpsi_state`);
//!   `soi_kind == SOCKINFO_IN && soi_protocol == IPPROTO_UDP` →
//!   `pri_in` (state [`SocketState::Udp`]); everything else skips;
//! - ports are network-order ints → `u16::from_be` of the low 16 bits;
//!   addresses decode via `insi_vflag` (`INI_IPV6` first; the v4 octets
//!   sit at the `in4in6_addr` union's offset 12, pinned against it);
//! - `insi_lport == 0` (unbound) drops the row; TCP remotes use the
//!   unspecified-remote rule, UDP remotes exist ⟺ `insi_fport != 0`.
//!
//! Ownership honesty (E15 §4, same contract as Linux): `proc_pidinfo`
//! on another user's process fails `EPERM` → those sockets are
//! invisible (`OwnerCoverage::Partial`, never an elevation prompt);
//! unreadable pid lists degrade to an empty sample (the container
//! seam). Cost: one `proc_*` call per fd per tick (~1 Hz) — the order
//! of `lsof -i`; the per-pid name cache keeps `proc_pidpath` to one
//! call per owning process.

// Off-macOS the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::procfs::is_unspecified;
#[cfg(target_os = "macos")]
use super::{sort_socket_rows, SocketProvider};
use super::{Proto, SocketRow, SocketState};

/// `proc_info.h` constants (all pinned against the XNU header).
const PROC_PIDLISTFDS: i32 = 1;
const PROC_PIDFDSOCKETINFO: i32 = 3;
const PROX_FDTYPE_SOCKET: u32 = 2;
const SOCKINFO_IN: i32 = 1;
const SOCKINFO_TCP: i32 = 2;
/// Darwin `sys/socket.h` address families (macOS diverges from Linux:
/// `AF_INET6` is 30 here, not 10).
const AF_INET: i32 = 2;
const AF_INET6: i32 = 30;
const IPPROTO_UDP: i32 = 17;
/// `insi_vflag` bits — wireshark tests `INI_IPV6` first, then `INI_IPV4`.
const INI_IPV4: u8 = 0x1;
const INI_IPV6: u8 = 0x2;
/// `proc_pidpath` buffer: `PROC_PIDPATHINFO_MAXSIZE` = 4 × `MAXPATHLEN`.
const PIDPATH_BUF: usize = 4 * 1024;

/// One `proc_fdinfo` record (`proc_info.h`): an fd number + its type
/// tag; only [`PROX_FDTYPE_SOCKET`] fds open a `socket_fdinfo`.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct ProcFdInfo {
    pub proc_fd: i32,
    pub proc_fdtype: u32,
}

/// The IPv4/IPv6 address pair of `in_sockinfo`'s unions: `ina_46`
/// carries 12 pad bytes before the 4 network-order octets (the
/// `in4in6_addr` layout, pinned); `ina_6` is the raw 16-byte image.
/// (Unions can't derive `Default`/`Debug` — the zeroed `ina_6` view
/// is the hand-rolled default.)
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union InAddrUnion {
    pub ina_46: In4in6Addr,
    pub ina_6: [u8; 16],
}

impl Default for InAddrUnion {
    fn default() -> Self {
        Self { ina_6: [0; 16] }
    }
}

/// `struct in4in6_addr` (`proc_info.h`): the v4 octets live at offset
/// 12 — reading them at offset 0 (the tempting shortcut) yields pad.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct In4in6Addr {
    pub i46a_pad32: [u32; 3],
    pub i46a_addr4: u32,
}

/// `struct in_sockinfo` (`proc_info.h`) — the endpoint record shared
/// by TCP (`tcpsi_ini`) and UDP (`pri_in`). `insi_v4`/`insi_v6` are
/// trailing option structs; declared for layout fidelity, never read.
/// (No `Debug` — the address union has none to delegate to.)
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct InSockInfo {
    pub insi_fport: i32,
    pub insi_lport: i32,
    pub insi_gencnt: u64,
    pub insi_flags: u32,
    pub insi_flow: u32,
    pub insi_vflag: u8,
    pub insi_ip_ttl: u8,
    pub rfu_1: u32,
    pub insi_faddr: InAddrUnion,
    pub insi_laddr: InAddrUnion,
    pub insi_v4: In4Tos,
    pub insi_v6: In6Extra,
}

/// `insi_v4` (`struct { u_char in4_tos; }`) — layout-only.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct In4Tos {
    pub in4_tos: u8,
}

/// `insi_v6` (hlim/cksum/ifindex/hops) — layout-only.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct In6Extra {
    pub in6_hlim: u8,
    pub in6_cksum: i32,
    pub in6_ifindex: u16,
    pub in6_hops: i16,
}

/// Pure: one inet-family endpoint record + its kind/protocol/state →
/// one [`SocketRow`] (the fd walk's whole decode, fixture-testable on
/// every OS). `None` when the kind is not TCP/UDP-inet or the socket
/// is unbound (`insi_lport == 0` — wireshark's skip rule). Unparseable
/// addresses degrade the remote to `None` (E10 rule 1: the row stays);
/// `proc_name` stays `None` — the provider joins it per owning pid.
pub(super) fn row_from_inet(
    ini: &InSockInfo,
    kind: i32,
    protocol: i32,
    tcp_state: i32,
    pid: u32,
) -> Option<SocketRow> {
    let (proto, state) = match kind {
        SOCKINFO_TCP => (Proto::Tcp, tcp_state_from_tsi(tcp_state)),
        SOCKINFO_IN if protocol == IPPROTO_UDP => (Proto::Udp, SocketState::Udp),
        _ => return None,
    };
    let lport = host_port(ini.insi_lport);
    if lport == 0 {
        return None; // unbound — no local endpoint to ledger
    }
    let laddr = address(ini.insi_vflag, &ini.insi_laddr)?;
    let remote = remote_endpoint(proto, ini);
    Some(SocketRow {
        proto,
        laddr,
        lport,
        raddr: remote.map(|(addr, _)| addr),
        rport: remote.map(|(_, port)| port),
        state,
        // The fd walk carries no uid (unlike `/proc/net`) — honest None.
        uid: None,
        pid: (pid != 0).then_some(pid),
        proc_name: None,
    })
}

/// Remote endpoint per proto: TCP applies the unspecified-remote rule
/// (listeners/idle carry `0.0.0.0:0`/`:::0` → `None`, the E15 §5
/// contract Linux shares); UDP is connected ⟺ `insi_fport != 0`
/// (wireshark's rule — an unconnected datagram socket has no remote).
fn remote_endpoint(proto: Proto, ini: &InSockInfo) -> Option<(IpAddr, u16)> {
    let fport = host_port(ini.insi_fport);
    match proto {
        Proto::Tcp => address(ini.insi_vflag, &ini.insi_faddr)
            .filter(|faddr| !is_unspecified(*faddr, fport))
            .map(|faddr| (faddr, fport)),
        Proto::Udp => (fport != 0)
            .then(|| address(ini.insi_vflag, &ini.insi_faddr))
            .flatten()
            .map(|faddr| (faddr, fport)),
    }
}

/// vflag-gated address decode (wireshark's order: `INI_IPV6` first).
/// The v4 octets' native byte image *is* the network-order sequence,
/// so `to_ne_bytes` is endian-agnostic (the procfs parser's rule).
fn address(vflag: u8, union: &InAddrUnion) -> Option<IpAddr> {
    // SAFETY: both union members are plain-data records (no padding
    // bytes beyond the declared ones, no invalid bit patterns), so
    // reading either is sound whichever the kernel wrote — the vflag
    // selects the member the kernel filled (they share the same 16
    // bytes: `ina_46` is pad + the v4 image, `ina_6` the full image).
    if vflag & INI_IPV6 != 0 {
        Some(IpAddr::V6(Ipv6Addr::from(unsafe { union.ina_6 })))
    } else if vflag & INI_IPV4 != 0 {
        Some(IpAddr::V4(Ipv4Addr::from(
            unsafe { union.ina_46 }.i46a_addr4.to_ne_bytes(),
        )))
    } else {
        None
    }
}

/// The kernel stores ports network-order in an `int` (wireshark's
/// comment, verbatim: "The ports are in network byte order, in an
/// int") → swap the low 16 bits back to host order.
fn host_port(field: i32) -> u16 {
    u16::from_be(field as u16)
}

/// TSI state code (`tcpsi_state`, `TSI_S_*` in `netinet/tcp.h`) →
/// [`SocketState`]; reserved/future codes degrade ([`SocketState::Unknown`],
/// E10 rule 1 — the row stays, the state degrades).
fn tcp_state_from_tsi(code: i32) -> SocketState {
    match code {
        0 => SocketState::Close,       // TSI_S_CLOSED
        1 => SocketState::Listen,      // TSI_S_LISTEN
        2 => SocketState::SynSent,     // TSI_S_SYN_SENT
        3 => SocketState::SynRecv,     // TSI_S_SYN_RECEIVED
        4 => SocketState::Established, // TSI_S_ESTABLISHED
        5 => SocketState::CloseWait,   // TSI_S_CLOSE_WAIT
        6 => SocketState::FinWait1,    // TSI_S_FIN_WAIT_1
        7 => SocketState::Closing,     // TSI_S_CLOSING
        8 => SocketState::LastAck,     // TSI_S_LAST_ACK
        9 => SocketState::FinWait2,    // TSI_S_FIN_WAIT_2
        10 => SocketState::TimeWait,   // TSI_S_TIME_WAIT
        _ => SocketState::Unknown,     // TSI_S_RESERVED (11) and beyond
    }
}

// --- macOS-only: the live libproc walk -------------------------------------

/// The `socket_fdinfo` records the walk reads — declared in full
/// (field-for-field against `proc_info.h`) so the kernel's
/// buffer-size check passes and every field it reads exists. The
/// `soi_proto` union declares its three largest members; `un_sockinfo`
/// (526 B) dominates the union size either way.
#[cfg(target_os = "macos")]
mod abi {
    use super::{InSockInfo, SockStat};

    /// `struct proc_fileinfo` — `off_t` is 64-bit on macOS.
    #[repr(C)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct ProcFileinfo {
        pub fi_openflags: u32,
        pub fi_status: u32,
        pub fi_offset: i64,
        pub fi_type: i32,
        pub fi_guardflags: u32,
    }

    /// `struct sockbuf_info`.
    #[repr(C)]
    #[derive(Debug, Default, Clone, Copy)]
    pub struct SockbufInfo {
        pub sbi_cc: u32,
        pub sbi_hiwat: u32,
        pub sbi_mbcnt: u32,
        pub sbi_mbmax: u32,
        pub sbi_lowat: u32,
        pub sbi_flags: i16,
        pub sbi_timeo: i16,
    }

    /// `struct tcp_sockinfo`. (No `Debug` — `InSockInfo` has none.)
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct TcpSockInfo {
        pub tcpsi_ini: InSockInfo,
        pub tcpsi_state: i32,
        pub tcpsi_timer: [i32; 4],
        pub tcpsi_mss: i32,
        pub tcpsi_flags: u32,
        pub rfu_1: u32,
        pub tcpsi_tp: u64,
    }

    /// `struct un_sockinfo` — the two `SOCK_MAXADDRLEN` (255) buffers
    /// keep the union at its true size (the kernel checks it). No
    /// `Default` (arrays that long have none) — the record is only
    /// ever kernel-filled, never constructed here.
    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    pub struct UnSockInfo {
        pub unsi_conn_so: u64,
        pub unsi_conn_pcb: u64,
        pub unsi_addr: [u8; 255],
        pub unsi_caddr: [u8; 255],
    }

    /// The `soi_proto` union (largest members only — the size is
    /// `un_sockinfo`'s 526 B regardless).
    #[repr(C)]
    pub union SockProtoUnion {
        pub pri_in: InSockInfo,
        pub pri_tcp: TcpSockInfo,
        pub pri_un: UnSockInfo,
    }

    /// `struct socket_info` — the head is libc's `vinfo_stat` (the
    /// `cfg(unix)` libc widening exists for exactly this record; it is
    /// not `Copy`, so these records stay reference-only).
    #[repr(C)]
    pub struct SocketInfo {
        pub soi_stat: SockStat,
        pub soi_so: u64,
        pub soi_pcb: u64,
        pub soi_type: i32,
        pub soi_protocol: i32,
        pub soi_family: i32,
        pub soi_options: i16,
        pub soi_linger: i16,
        pub soi_state: i16,
        pub soi_qlen: i16,
        pub soi_incqlen: i16,
        pub soi_qlimit: i16,
        pub soi_timeo: i16,
        pub soi_error: u16,
        pub soi_oobmark: u32,
        pub soi_rcv: SockbufInfo,
        pub soi_snd: SockbufInfo,
        pub soi_kind: i32,
        pub rfu_1: u32,
        pub soi_proto: SockProtoUnion,
    }

    /// `struct socket_fdinfo` — what `PROC_PIDFDSOCKETINFO` fills
    /// (zeroed by the caller; no derives — `SocketInfo` has none).
    #[repr(C)]
    pub struct SocketFdInfo {
        pub pfi: ProcFileinfo,
        pub psi: SocketInfo,
    }
}

/// libc's `vinfo_stat` on macOS (the `socket_info` head record).
#[cfg(target_os = "macos")]
type SockStat = libc::vinfo_stat;

/// Socket table backed by the libproc fd walk (CG5).
///
/// Zero shell, zero new crates. Other users' processes fail `EPERM`
/// and contribute no rows (the E15 §4 honesty contract — the ledger
/// renders the `PARTIAL-OWNERSHIP` chip via [`OwnerCoverage`]).
pub struct MacOsNetSockets;

#[cfg(target_os = "macos")]
impl SocketProvider for MacOsNetSockets {
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        use std::collections::HashMap;
        let mut rows: Vec<SocketRow> = Vec::new();
        let mut names: HashMap<u32, Option<String>> = HashMap::new();
        for pid in all_pids() {
            if pid <= 0 {
                continue;
            }
            for fd in list_fds(pid) {
                if fd.proc_fdtype != PROX_FDTYPE_SOCKET {
                    continue;
                }
                // SAFETY: passed by address with its own size as the
                // bound; zeroed so a short write degrades, never garbage.
                let mut sfi: abi::SocketFdInfo = unsafe { std::mem::zeroed() };
                let written = unsafe {
                    libc::proc_pidfdinfo(
                        pid,
                        fd.proc_fd,
                        PROC_PIDFDSOCKETINFO,
                        std::ptr::addr_of_mut!(sfi).cast::<std::ffi::c_void>(),
                        std::mem::size_of::<abi::SocketFdInfo>() as std::ffi::c_int,
                    )
                };
                if written <= 0 {
                    continue; // EPERM (other user) / vanished fd — skip
                }
                // The wireshark family gate: only inet rows ledger.
                if sfi.psi.soi_family != AF_INET && sfi.psi.soi_family != AF_INET6 {
                    continue;
                }
                let (ini, kind, protocol, tcp_state) = socket_parts(&sfi);
                let pid_u32 = pid as u32;
                if let Some(mut row) = row_from_inet(ini, kind, protocol, tcp_state, pid_u32) {
                    row.proc_name = names
                        .entry(pid_u32)
                        .or_insert_with(|| process_name(pid))
                        .clone();
                    rows.push(row);
                }
            }
        }
        sort_socket_rows(&mut rows);
        rows
    }
}

/// `(endpoint record, kind, protocol, TCP state)` of one filled
/// `socket_fdinfo` — the provider's only struct→parts hop (the pure
/// decode lives in [`row_from_inet`]).
#[cfg(target_os = "macos")]
fn socket_parts(sfi: &abi::SocketFdInfo) -> (&InSockInfo, i32, i32, i32) {
    let psi = &sfi.psi;
    if psi.soi_kind == SOCKINFO_TCP {
        let tcp = unsafe { &psi.soi_proto.pri_tcp };
        (
            &tcp.tcpsi_ini,
            psi.soi_kind,
            psi.soi_protocol,
            tcp.tcpsi_state,
        )
    } else {
        let ini = unsafe { &psi.soi_proto.pri_in };
        (ini, psi.soi_kind, psi.soi_protocol, 0)
    }
}

/// Every pid in the system (`proc_listallpids`' two-call pattern —
/// wireshark's exact usage). Empty when the list is unreadable.
#[cfg(target_os = "macos")]
fn all_pids() -> Vec<i32> {
    let needed = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return Vec::new();
    }
    let mut buf = vec![0i32; (needed as usize) / std::mem::size_of::<i32>() + 1];
    let written = unsafe {
        libc::proc_listallpids(
            buf.as_mut_ptr().cast::<std::ffi::c_void>(),
            (buf.len() * std::mem::size_of::<i32>()) as std::ffi::c_int,
        )
    };
    if written <= 0 {
        return Vec::new();
    }
    buf.truncate((written as usize) / std::mem::size_of::<i32>());
    buf
}

/// One pid's fd table, socket entries only filtered by the caller.
/// `EPERM` (another user's process) or any failure → empty (the row
/// set simply lacks that pid's sockets — honest, never escalated).
#[cfg(target_os = "macos")]
fn list_fds(pid: i32) -> Vec<ProcFdInfo> {
    let needed = unsafe { libc::proc_pidinfo(pid, PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; needed as usize];
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            PROC_PIDLISTFDS,
            0,
            buf.as_mut_ptr().cast::<std::ffi::c_void>(),
            needed,
        )
    };
    if written <= 0 {
        return Vec::new();
    }
    let count = (written as usize) / std::mem::size_of::<ProcFdInfo>();
    // SAFETY: the kernel wrote `written` bytes of `proc_fdinfo`
    // records; the clamp keeps the slice inside the buffer, and the
    // allocation's alignment (≥ 8 B from the system allocator) covers
    // the record's 4-B alignment.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<ProcFdInfo>(), count) }.to_vec()
}

/// One process's image path basename via `proc_pidpath` (libSystem —
/// no `/proc` on macOS). Failures (EPERM, vanished pid) → `None`;
/// the ledger renders `—` (E15 §4).
#[cfg(target_os = "macos")]
fn process_name(pid: i32) -> Option<String> {
    let mut buf = [0u8; PIDPATH_BUF];
    let copied = unsafe {
        libc::proc_pidpath(
            pid,
            buf.as_mut_ptr().cast::<std::ffi::c_void>(),
            PIDPATH_BUF as u32,
        )
    };
    if copied <= 0 {
        return None;
    }
    let len = (copied as usize).min(buf.len());
    let end = buf[..len].iter().position(|&b| b == 0).unwrap_or(len);
    let path = std::str::from_utf8(&buf[..end]).ok()?;
    let base = path
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .filter(|name| !name.is_empty())?;
    Some(base.to_owned())
}
