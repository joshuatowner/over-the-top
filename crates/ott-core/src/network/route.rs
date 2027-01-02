//! M3: macOS default-route resolution — BSD routing-table dump →
//! interface index (+ the F6b `RTA_GATEWAY` IPv4) → interface name
//! (zero shell, zero new crates).
//!
//! `sysinfo`'s [`Networks`](sysinfo::Networks) lists interfaces but never
//! says which one carries the default route; on macOS the kernel routing
//! table is the only honest source. This module reads it with one `sysctl`
//! call and maps the raw dump onto an interface name.
//!
//! # Wire format (verified against XNU + Apple netstat, 2026-12-30)
//!
//! The sysctl mib is `{CTL_NET, PF_ROUTE, 0, AF_INET, NET_RT_DUMP, 0}`:
//! XNU `bsd/sys/socket.h` documents the layout ("Fourth: address family,
//! 0 is wildcard; Fifth: type of info; Sixth: flag(s)"), and
//! `bsd/net/rtsock.c::sysctl_rtsock` filters the per-family radix tables
//! by it. Constants: `CTL_NET` = 4 (`bsd/sys/sysctl.h`), `PF_ROUTE` =
//! `AF_ROUTE` = 17, `AF_INET` = 2 (`bsd/sys/socket.h`), `NET_RT_DUMP` = 1.
//!
//! The dump is a sequence of `rt_msghdr` messages (`bsd/net/route.h`;
//! size 0x5c = 92 bytes, independently pinned by Go's `x/net/route`
//! cgo-generated constants):
//!
//! | offset | field            | meaning                                   |
//! |--------|------------------|-------------------------------------------|
//! | 0      | `rtm_msglen` u16 | total message length (the walk stride)    |
//! | 3      | `rtm_type` u8    | route entries are `RTM_GET` (0x4)         |
//! | 4      | `rtm_index` u16  | interface index (`rt->rt_ifp->if_index`)  |
//! | 8      | `rtm_flags` i32  | route flags; `RTF_UP` (0x1) = usable      |
//! | 12     | `rtm_addrs` i32  | bitmask of the sockaddrs that follow      |
//! | 92     | sockaddrs        | RTA bit order, each `ROUNDUP32(sa_len)`   |
//!
//! `rtsock.c::sysctl_dumpentry` fills every dumped entry with
//! `rtm_flags = rt->rt_flags`, `rtm_index = rt->rt_ifp->if_index` and
//! `rtm_addrs = DST|GATEWAY|NETMASK(|IFA)`. A message is the IPv4 default
//! route when its `RTA_DST` sockaddr is `AF_INET` `0.0.0.0` and its
//! netmask — when present — is zero- or empty-length: the same predicate
//! Apple's own `netstat` (`netstat.tproj/route.c::p_sockaddr`) prints as
//! `default`, which also keeps 0.0.0.0/1 override routes out.
//!
//! The parser is pure over the dump bytes, so Linux tests pin it (the
//! `battery/macos.rs` pattern); only the `sysctl` / `if_indextoname`
//! glue is target-gated.

// Off-macOS the pure parser has no production caller (the fixture tests
// are its only consumer) — the scoped allow keeps `clippy -D warnings`
// green without gating the helpers out of cross-platform test runs (the
// `battery/macos.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::net::Ipv4Addr;

/// `rtm_msglen`, `u16` LE at offset 0 — the total message length.
const OFF_MSGLEN: usize = 0;
/// `rtm_type`, `u8` at offset 3 — the message type.
const OFF_TYPE: usize = 3;
/// `rtm_index`, `u16` LE at offset 4 — the interface index.
const OFF_INDEX: usize = 4;
/// `rtm_flags`, `i32` LE at offset 8 — the route flags (`RTF_*`).
const OFF_FLAGS: usize = 8;
/// `rtm_addrs`, `i32` LE at offset 12 — the sockaddr bitmask (`RTA_*`).
const OFF_ADDRS: usize = 12;
/// `sizeof(struct rt_msghdr)` = 0x5c; the sockaddr array starts here.
const RT_MSGHDR_LEN: usize = 92;
/// `RTM_GET` (0x4) — the type `NET_RT_DUMP` route entries carry.
const RTM_GET: u8 = 0x4;
/// `RTF_UP` (0x1) — "route usable" (`bsd/net/route.h`).
const RTF_UP: u32 = 0x1;
/// `RTF_IFSCOPE` (0x0100_0000) — interface-scoped route (`bsd/net/route.h`);
/// macOS emits scoped default routes alongside the primary unscoped default
/// route, so an unscoped default route with a real gateway always wins.
const RTF_IFSCOPE: u32 = 0x0100_0000;
/// `RTA_DST` (0x1) — the destination sockaddr bitmask bit (`route.h`);
/// the netmask slot is `RTA_NETMASK` (0x4) = bit 2, walked by position
/// in [`default_route_in_msg`].
const RTA_DST: u32 = 0x1;
/// `AF_INET` (2) (`bsd/sys/socket.h`).
const AF_INET: u8 = 2;

/// `(interface index, IPv4 gateway)` of the IPv4 default route in a
/// `NET_RT_DUMP` byte stream, or `None` when the dump holds no usable
/// default route (empty table, garbage tail, or only non-default / down
/// routes). F6b §4.9: the gateway half reads the `RTA_GATEWAY` sockaddr
/// when the message carries one — `None` for on-link / unreadable rows.
/// First match wins — the same policy as the Linux `/proc/net/route`
/// parser. Pure over the bytes; see the module docs for the wire format.
pub(super) fn parse_default_route_index(dump: &[u8]) -> Option<(u16, Option<Ipv4Addr>)> {
    let mut best: Option<(u8, (u16, Option<Ipv4Addr>))> = None;
    let mut off = 0usize;
    while off + RT_MSGHDR_LEN <= dump.len() {
        let msglen = le_u16(dump, off + OFF_MSGLEN) as usize;
        // A message shorter than the header (or running past the buffer)
        // is garbage: stop instead of resyncing on noise.
        if msglen < RT_MSGHDR_LEN || off + msglen > dump.len() {
            break;
        }
        let msg = &dump[off..off + msglen];
        off += msglen;
        let flags = le_u32(msg, OFF_FLAGS);
        if msg[OFF_TYPE] != RTM_GET || flags & RTF_UP == 0 {
            continue;
        }
        let addrs = le_u32(msg, OFF_ADDRS);
        if addrs & RTA_DST == 0 {
            continue;
        }
        if let Some(found) = default_route_in_msg(msg, addrs) {
            // Rank: unscoped + real gateway (3) > scoped + real gateway (2)
            // > unscoped on-link (1) > scoped on-link (0). First tie wins.
            let unscoped = flags & RTF_IFSCOPE == 0;
            let has_gw = found.1.is_some();
            let rank = match (unscoped, has_gw) {
                (true, true) => 3,
                (false, true) => 2,
                (true, false) => 1,
                (false, false) => 0,
            };
            if best.is_none_or(|(best_rank, _)| rank > best_rank) {
                best = Some((rank, found));
                if rank == 3 {
                    break;
                }
            }
        }
    }
    best.map(|(_, found)| found)
}

/// Little-endian `u16` read at `off` (the caller bounds-checks the
/// message first — these never panic on a well-formed walk).
fn le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

/// Little-endian `u32` read at `off` (same contract as [`le_u16`]).
fn le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// `(index, gateway)` when one message carries the IPv4 default route:
/// an `AF_INET` `0.0.0.0` destination whose netmask (when present) is
/// zero or empty — netstat's `default` predicate, minus 0.0.0.0/1
/// overrides. F6b §4.9: the `RTA_GATEWAY` slot (bit 1) is now read into
/// the gateway half (the old walk only stepped past it).
fn default_route_in_msg(msg: &[u8], addrs: u32) -> Option<(u16, Option<Ipv4Addr>)> {
    let mut pos = RT_MSGHDR_LEN;
    let mut dst_seen = false;
    let mut dst_default = false;
    // No netmask slot in the message == a zero mask (the default route).
    let mut mask_default = true;
    // F6b §4.9: the gateway half — `None` until bit 1 reads a valid slot.
    let mut gateway = None;
    // Bits 0/1/2 = RTA_DST / RTA_GATEWAY / RTA_NETMASK (XNU route.h).
    for bit in 0..3u32 {
        if addrs & (1 << bit) == 0 {
            continue;
        }
        // sa_len (u8) + sa_family (u8) must both sit inside the message.
        if pos + 2 > msg.len() {
            break;
        }
        let sa_len = msg[pos] as usize;
        let family = msg[pos + 1];
        if bit == 0 {
            dst_seen = true;
            dst_default = is_zero_v4(msg, pos, sa_len, family);
        } else if bit == 1 {
            gateway = v4_at(msg, pos, sa_len, family);
        } else if bit == 2 {
            mask_default = sa_len == 0 || is_zero_v4(msg, pos, sa_len, family);
        }
        // ROUNDUP32(sa_len): sockaddrs are padded to 4 bytes (XNU
        // rtsock.c / netstat's get_rtaddrs advance identically).
        let step = if sa_len > 0 { (sa_len - 1) | 3 } else { 3 };
        pos += step + 1;
        if pos > msg.len() {
            break;
        }
    }
    if dst_seen && dst_default && mask_default {
        Some((le_u16(msg, OFF_INDEX), gateway))
    } else {
        None
    }
}

/// True when the sockaddr at `pos` is an `AF_INET` address of `0.0.0.0`
/// (`sin_addr` sits at sockaddr offset 4, XNU `bsd/netinet/in.h`).
fn is_zero_v4(msg: &[u8], pos: usize, sa_len: usize, family: u8) -> bool {
    family == AF_INET
        && sa_len >= 8
        && pos + 8 <= msg.len()
        && msg[pos + 4..pos + 8] == [0, 0, 0, 0]
}

/// F6b §4.9: the `AF_INET` `sin_addr` of the sockaddr at `pos` (same
/// layout as [`is_zero_v4`]: `sa_len >= 8`, address bytes at offset 4);
/// any other family/shape degrades to `None` (the gateway half).
fn v4_at(msg: &[u8], pos: usize, sa_len: usize, family: u8) -> Option<Ipv4Addr> {
    if family == AF_INET && sa_len >= 8 && pos + 8 <= msg.len() {
        Some(Ipv4Addr::new(
            msg[pos + 4],
            msg[pos + 5],
            msg[pos + 6],
            msg[pos + 7],
        ))
    } else {
        None
    }
}

/// The interface carrying the IPv4 default route, or `None` when the
/// routing table is unreadable, empty, or names an interface that no
/// longer resolves — the caller degrades to the fallback picker.
#[cfg(target_os = "macos")]
pub(super) fn default_route_interface() -> Option<String> {
    default_route_v4().map(|(iface, _)| iface)
}

/// macOS live IPv4 default route: `(interface_name, gateway)` from one
/// `NET_RT_DUMP` sysctl walk (used by both the throughput picker and
/// `net_diag::live_default_route_v4`).
#[cfg(target_os = "macos")]
pub(crate) fn default_route_v4() -> Option<(String, Option<Ipv4Addr>)> {
    let dump = route_table_dump()?;
    let (index, gateway) = parse_default_route_index(&dump)?;
    let iface = interface_name(index)?;
    Some((iface, gateway))
}

/// `sysctl({CTL_NET, PF_ROUTE, 0, AF_INET, NET_RT_DUMP, 0})` — the IPv4
/// routing table as a stream of `rt_msghdr` messages. Two-pass (size,
/// then fill) with retries when the table grows between the calls (the
/// kernel answers `ENOMEM`; the pattern Apple's `netstat` uses).
/// F6b §4.9: `pub(super)` — the sibling gateway collector reads the
/// same dump for its `RTA_GATEWAY` half.
#[cfg(target_os = "macos")]
pub(super) fn route_table_dump() -> Option<Vec<u8>> {
    let mib: [libc::c_int; 6] = [
        libc::CTL_NET,
        libc::PF_ROUTE,
        0,
        libc::AF_INET,
        libc::NET_RT_DUMP,
        0,
    ];
    for _ in 0..3 {
        // Pass 1: ask the kernel how big the dump is (oldp = NULL).
        let mut len: libc::size_t = 0;
        let rc = unsafe {
            libc::sysctl(
                mib.as_ptr() as *mut libc::c_int,
                6,
                std::ptr::null_mut(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || len == 0 {
            return None;
        }
        // Pass 2: fill the buffer; ENOMEM means the table grew mid-read.
        let mut buf = vec![0u8; len];
        let mut cur = len;
        let rc = unsafe {
            libc::sysctl(
                mib.as_ptr() as *mut libc::c_int,
                6,
                buf.as_mut_ptr() as *mut libc::c_void,
                &mut cur,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc == 0 {
            buf.truncate(cur);
            return Some(buf);
        }
    }
    None
}

/// `if_indextoname(3)` (XNU `bsd/net/if.h`: `char *if_indextoname(
/// unsigned int, char *)`, `IFNAMSIZ` = 16): the interface name for a
/// routing-table index; `None` when the index is stale or the name empty.
#[cfg(target_os = "macos")]
fn interface_name(index: u16) -> Option<String> {
    let mut name = [0i8; libc::IFNAMSIZ];
    let ptr = unsafe { libc::if_indextoname(index as libc::c_uint, name.as_mut_ptr()) };
    if ptr.is_null() {
        return None;
    }
    let name = unsafe { std::ffi::CStr::from_ptr(ptr as *const libc::c_char) }.to_string_lossy();
    if name.is_empty() {
        None
    } else {
        Some(name.into_owned())
    }
}
