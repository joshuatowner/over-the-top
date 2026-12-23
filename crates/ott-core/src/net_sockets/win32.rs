//! Windows socket enumeration via the IP helper API (CG5,
//! `XPLAT_COLLECTORS.md` §5): `GetExtendedTcpTable` /
//! `GetExtendedUdpTable` with the owner-PID classes, v4 + v6, joined
//! to process names via `QueryFullProcessImageNameW` — `netstat -ano`'s
//! data source without the subprocess (zero shell, zero new crates,
//! raw iphlpapi/kernel32 FFI).
//!
//! Facts pinned against the wine mirrors of `tcpmib.h`/`udpmib.h`/
//! `iphlpapi.h` + MSDN:
//!
//! - `TCP_TABLE_OWNER_PID_ALL` (5) / `UDP_TABLE_OWNER_PID` (1); there
//!   is **no** `UDP6_TABLE_CLASS` — the v6 UDP table uses the same
//!   owner-PID class with `AF_INET6`.
//! - The two-call pattern: NULL probe → `ERROR_INSUFFICIENT_BUFFER`
//!   (122) → allocate → refetch; any other failure degrades that one
//!   family table to empty (the container seam).
//! - Ports are network-order u16s in the low 16 bits of a DWORD →
//!   `u16::from_be`; IPv4 addresses are network-order DWORDs (the
//!   `to_ne_bytes` image *is* the octet sequence); IPv6 rows carry
//!   the raw 16-byte images. Scope IDs are ignored (the ledger keys on
//!   address + port, like Linux).
//! - `dwOwningPid == 0` (kernel/system sockets) → `pid: None`;
//!   protected processes fail `OpenProcess` → `proc_name: None` with
//!   the pid kept (E15 §4 honesty — renders `—`, never escalated).
//! - **UDP divergence from Linux (documented):** `MIB_UDPROW_OWNER_PID`
//!   carries no remote fields, so Windows UDP rows always render
//!   `None` remotes — unlike `/proc/net/udp`, connected datagram
//!   sockets are indistinguishable here. The churn key and the ledger
//!   treat them as unconnected (honest, never fabricated).
//! - `uid: None` on every row — the MIB tables carry no uid column.

// Off-Windows the pure mapping has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helpers out of cross-platform test
// runs (the `sysfs.rs` pattern).
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::procfs::is_unspecified;
#[cfg(target_os = "windows")]
use super::{sort_socket_rows, SocketProvider};
use super::{Proto, SocketRow, SocketState};

/// `iphlpapi.h` table classes + address families (wine mirrors, pinned).
const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
const UDP_TABLE_OWNER_PID: u32 = 1;
const AF_INET: u32 = 2;
const AF_INET6: u32 = 23; // Windows diverges from Linux: 23, not 10
const ERROR_SUCCESS: u32 = 0;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

/// `MIB_TCPROW_OWNER_PID` (wine `tcpmib.h`): state + v4 local/remote
/// address-port pairs + owning pid. Ports are network-order u16s in
/// the low 16 bits of the DWORDs.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct MibTcpRowOwnerPid {
    pub dw_state: u32,
    pub dw_local_addr: u32,
    pub dw_local_port: u32,
    pub dw_remote_addr: u32,
    pub dw_remote_port: u32,
    pub dw_owning_pid: u32,
}

/// `MIB_TCP6ROW_OWNER_PID` (wine `tcpmib.h`): 16-byte address images,
/// scope IDs (ignored by the ledger), then state + owning pid.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct MibTcp6RowOwnerPid {
    pub uc_local_addr: [u8; 16],
    pub dw_local_scope_id: u32,
    pub dw_local_port: u32,
    pub uc_remote_addr: [u8; 16],
    pub dw_remote_scope_id: u32,
    pub dw_remote_port: u32,
    pub dw_state: u32,
    pub dw_owning_pid: u32,
}

/// `MIB_UDPROW_OWNER_PID` (wine `udpmib.h`): local endpoint + pid only
/// — no remote fields exist in the MIB (the documented UDP divergence).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct MibUdpRowOwnerPid {
    pub dw_local_addr: u32,
    pub dw_local_port: u32,
    pub dw_owning_pid: u32,
}

/// `MIB_UDP6ROW_OWNER_PID` (wine `udpmib.h`): the v6 local image +
/// scope id + port + pid.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct MibUdp6RowOwnerPid {
    pub uc_local_addr: [u8; 16],
    pub dw_local_scope_id: u32,
    pub dw_local_port: u32,
    pub dw_owning_pid: u32,
}

/// Pure: `MIB_TCPROW_OWNER_PID` → [`SocketRow`] (`proc_name` is the
/// provider's per-pid cache hit — it is dropped when the pid is 0, so
/// an inconsistent fixture can never fabricate an owner).
pub(super) fn row_from_tcp_v4(row: &MibTcpRowOwnerPid, proc_name: Option<String>) -> SocketRow {
    let (pid, proc_name) = owner(row.dw_owning_pid, proc_name);
    let laddr = IpAddr::V4(Ipv4Addr::from(row.dw_local_addr.to_ne_bytes()));
    let remote = remote_v4(row.dw_remote_addr, row.dw_remote_port);
    SocketRow {
        proto: Proto::Tcp,
        laddr,
        lport: host_port(row.dw_local_port),
        raddr: remote.map(|(addr, _)| addr),
        rport: remote.map(|(_, port)| port),
        state: tcp_state_from_mib(row.dw_state),
        uid: None,
        pid,
        proc_name,
    }
}

/// Pure: `MIB_TCP6ROW_OWNER_PID` → [`SocketRow`]. Scope IDs ignored —
/// the ledger keys on address + port (the Linux parity rule).
pub(super) fn row_from_tcp_v6(row: &MibTcp6RowOwnerPid, proc_name: Option<String>) -> SocketRow {
    let (pid, proc_name) = owner(row.dw_owning_pid, proc_name);
    let laddr = IpAddr::V6(Ipv6Addr::from(row.uc_local_addr));
    let remote = remote_v6(row.uc_remote_addr, row.dw_remote_port);
    SocketRow {
        proto: Proto::Tcp,
        laddr,
        lport: host_port(row.dw_local_port),
        raddr: remote.map(|(addr, _)| addr),
        rport: remote.map(|(_, port)| port),
        state: tcp_state_from_mib(row.dw_state),
        uid: None,
        pid,
        proc_name,
    }
}

/// Pure: `MIB_UDPROW_OWNER_PID` → [`SocketRow`]. State is
/// [`SocketState::Udp`]; the remote is always `None` — the MIB row
/// carries no remote fields (the documented divergence from
/// `/proc/net/udp`, which does).
pub(super) fn row_from_udp_v4(row: &MibUdpRowOwnerPid, proc_name: Option<String>) -> SocketRow {
    let (pid, proc_name) = owner(row.dw_owning_pid, proc_name);
    SocketRow {
        proto: Proto::Udp,
        laddr: IpAddr::V4(Ipv4Addr::from(row.dw_local_addr.to_ne_bytes())),
        lport: host_port(row.dw_local_port),
        raddr: None,
        rport: None,
        state: SocketState::Udp,
        uid: None,
        pid,
        proc_name,
    }
}

/// Pure: `MIB_UDP6ROW_OWNER_PID` → [`SocketRow`] (same UDP contract).
pub(super) fn row_from_udp_v6(row: &MibUdp6RowOwnerPid, proc_name: Option<String>) -> SocketRow {
    let (pid, proc_name) = owner(row.dw_owning_pid, proc_name);
    SocketRow {
        proto: Proto::Udp,
        laddr: IpAddr::V6(Ipv6Addr::from(row.uc_local_addr)),
        lport: host_port(row.dw_local_port),
        raddr: None,
        rport: None,
        state: SocketState::Udp,
        uid: None,
        pid,
        proc_name,
    }
}

/// pid 0 = kernel/system-owned → `None` (the Linux `hidepid`
/// posture: unresolved, never escalated); the name only survives a
/// resolved pid (an owner without a name still renders `—`).
fn owner(pid: u32, proc_name: Option<String>) -> (Option<u32>, Option<String>) {
    let pid = (pid != 0).then_some(pid);
    (pid, pid.and(proc_name))
}

/// Network-order u16 port in a DWORD's low 16 bits → host order
/// (MSDN: the MIB ports are big-endian).
fn host_port(field: u32) -> u16 {
    u16::from_be(field as u16)
}

/// LISTEN/idle remote rule (the E15 §5 contract Linux shares):
/// `0.0.0.0:0` → `None`. The DWORD's native byte image *is* the
/// network-order octet sequence (`to_ne_bytes` is endian-agnostic).
fn remote_v4(addr: u32, port: u32) -> Option<(IpAddr, u16)> {
    let ip = IpAddr::V4(Ipv4Addr::from(addr.to_ne_bytes()));
    let port = host_port(port);
    (!is_unspecified(ip, port)).then_some((ip, port))
}

/// The v6 flavour of [`remote_v4`]: the 16-byte image is already the
/// network-order address; all-zero + port 0 → `None`.
fn remote_v6(addr: [u8; 16], port: u32) -> Option<(IpAddr, u16)> {
    let ip = IpAddr::V6(Ipv6Addr::from(addr));
    let port = host_port(port);
    (!is_unspecified(ip, port)).then_some((ip, port))
}

/// `MIB_TCP_STATE` (wine `tcpmib.h`) → [`SocketState`]; `DELETE_TCB`
/// (12) and any future code degrade to [`SocketState::Unknown`]
/// (E10 rule 1 — the row stays, the state degrades).
fn tcp_state_from_mib(code: u32) -> SocketState {
    match code {
        1 => SocketState::Close,       // MIB_TCP_STATE_CLOSED
        2 => SocketState::Listen,      // MIB_TCP_STATE_LISTEN
        3 => SocketState::SynSent,     // MIB_TCP_STATE_SYN_SENT
        4 => SocketState::SynRecv,     // MIB_TCP_STATE_SYN_RCVD
        5 => SocketState::Established, // MIB_TCP_STATE_ESTAB
        6 => SocketState::FinWait1,    // MIB_TCP_STATE_FIN_WAIT1
        7 => SocketState::FinWait2,    // MIB_TCP_STATE_FIN_WAIT2
        8 => SocketState::CloseWait,   // MIB_TCP_STATE_CLOSE_WAIT
        9 => SocketState::Closing,     // MIB_TCP_STATE_CLOSING
        10 => SocketState::LastAck,    // MIB_TCP_STATE_LAST_ACK
        11 => SocketState::TimeWait,   // MIB_TCP_STATE_TIME_WAIT
        _ => SocketState::Unknown,     // 12 (DELETE_TCB) and beyond
    }
}

// --- Windows-only: the live IP-helper path ----------------------------------

#[cfg(target_os = "windows")]
type Handle = *mut std::ffi::c_void;

/// The shared shape of both table queries (iphlpapi):
/// `(table, size, order, af, class, reserved) -> DWORD`.
#[cfg(target_os = "windows")]
type TableQuery =
    unsafe extern "system" fn(*mut std::ffi::c_void, *mut u32, i32, u32, u32, u32) -> u32;

#[cfg(target_os = "windows")]
#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetExtendedTcpTable(
        table: *mut std::ffi::c_void,
        size: *mut u32,
        order: i32,
        af: u32,
        class: u32,
        reserved: u32,
    ) -> u32;
    fn GetExtendedUdpTable(
        table: *mut std::ffi::c_void,
        size: *mut u32,
        order: i32,
        af: u32,
        class: u32,
        reserved: u32,
    ) -> u32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

/// `PROCESS_QUERY_LIMITED_INFORMATION` — the query-only right that
/// survives on most processes (protected ones still fail → `None`).
#[cfg(target_os = "windows")]
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

/// Socket table backed by the IP-helper owner-PID tables (CG5).
///
/// Zero shell, zero new crates. Each family table degrades independently
/// (a failed query → empty rows for that family, the rest still render).
pub struct Win32NetSockets;

#[cfg(target_os = "windows")]
impl SocketProvider for Win32NetSockets {
    fn sample_sockets(&mut self) -> Vec<SocketRow> {
        use std::collections::HashMap;
        let mut names: HashMap<u32, Option<String>> = HashMap::new();
        let mut rows: Vec<SocketRow> = Vec::new();
        for row in table_rows::<MibTcpRowOwnerPid>(&fetch_table(
            GetExtendedTcpTable as TableQuery,
            AF_INET,
            TCP_TABLE_OWNER_PID_ALL,
        )) {
            let name = names
                .entry(row.dw_owning_pid)
                .or_insert_with(|| process_image_name(row.dw_owning_pid))
                .clone();
            rows.push(row_from_tcp_v4(row, name));
        }
        for row in table_rows::<MibTcp6RowOwnerPid>(&fetch_table(
            GetExtendedTcpTable as TableQuery,
            AF_INET6,
            TCP_TABLE_OWNER_PID_ALL,
        )) {
            let name = names
                .entry(row.dw_owning_pid)
                .or_insert_with(|| process_image_name(row.dw_owning_pid))
                .clone();
            rows.push(row_from_tcp_v6(row, name));
        }
        for row in table_rows::<MibUdpRowOwnerPid>(&fetch_table(
            GetExtendedUdpTable as TableQuery,
            AF_INET,
            UDP_TABLE_OWNER_PID,
        )) {
            let name = names
                .entry(row.dw_owning_pid)
                .or_insert_with(|| process_image_name(row.dw_owning_pid))
                .clone();
            rows.push(row_from_udp_v4(row, name));
        }
        // No UDP6_TABLE_CLASS exists — the v6 UDP table uses the
        // owner-PID class with AF_INET6 (the pinned iphlpapi fact).
        for row in table_rows::<MibUdp6RowOwnerPid>(&fetch_table(
            GetExtendedUdpTable as TableQuery,
            AF_INET6,
            UDP_TABLE_OWNER_PID,
        )) {
            let name = names
                .entry(row.dw_owning_pid)
                .or_insert_with(|| process_image_name(row.dw_owning_pid))
                .clone();
            rows.push(row_from_udp_v6(row, name));
        }
        sort_socket_rows(&mut rows);
        rows
    }
}

/// The two-call table fetch: NULL probe for the size, allocate,
/// refetch. Any failure (including a size that grew between the calls
/// — new connections landing mid-tick) → empty rows for that family;
/// the next tick retries.
#[cfg(target_os = "windows")]
fn fetch_table(query: TableQuery, af: u32, class: u32) -> Vec<u8> {
    let mut size: u32 = 0;
    let probe = unsafe { query(std::ptr::null_mut(), &mut size, 0, af, class, 0) };
    if probe != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; size as usize];
    let ret = unsafe {
        query(
            buf.as_mut_ptr().cast::<std::ffi::c_void>(),
            &mut size,
            0,
            af,
            class,
            0,
        )
    };
    if ret != ERROR_SUCCESS {
        return Vec::new();
    }
    buf.truncate(size as usize);
    buf
}

/// The row array of a fetched table: the `DWORD dwNumEntries` header
/// followed by `count` records of `T`. The header count is clamped to
/// the buffer's capacity (a torn fetch can never over-read).
#[cfg(target_os = "windows")]
fn table_rows<T>(buf: &[u8]) -> &[T] {
    let header = std::mem::size_of::<u32>();
    if buf.len() < header {
        return &[];
    }
    let capacity = (buf.len() - header) / std::mem::size_of::<T>();
    let count =
        (u32::from_ne_bytes(buf[..header].try_into().expect("header fits")) as usize).min(capacity);
    // SAFETY: the query wrote `count` T-records after the header (the
    // clamp keeps the slice inside the buffer); the system allocator's
    // 16-B alignment covers every MIB row's ≤ 8-B alignment, and the
    // row array starts at the header's 4-B offset.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().add(header).cast::<T>(), count) }
}

/// One process's image basename via `OpenProcess` +
/// `QueryFullProcessImageNameW` (the `netstat -ano` join). Protected
/// processes / vanished pids / pid 0 → `None` (the ledger renders
/// `—`, E15 §4 — never escalated).
#[cfg(target_os = "windows")]
fn process_image_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        // `len` is the copied length in characters (NUL included or
        // not — the scan handles both); slice to the first NUL.
        let len = (len as usize).min(buf.len());
        let end = buf[..len].iter().position(|&c| c == 0).unwrap_or(len);
        let path = String::from_utf16_lossy(&buf[..end]);
        let base = path
            .rsplit(|c| c == '\\' || c == '/')
            .next()
            .filter(|name| !name.is_empty())?;
        Some(base.to_owned())
    }
}
