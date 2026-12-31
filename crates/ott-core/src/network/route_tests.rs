//! M3 macOS routing-table parser tests: the pure `NET_RT_DUMP` parser is
//! pinned here with hand-built messages whose byte layout is the verified
//! XNU wire format (see `super::route` module docs), so every OS runs the
//! contract — including the 0.0.0.0/1-override, `RTF_UP` and garbage-tail
//! regression pins. F6b §4.9 extends every default-route pin with its
//! `RTA_GATEWAY` half (and the unreadable-gateway degrade). The literals
//! below are deliberately independent of the production constants: a drift
//! there must fail these tests.

use std::net::Ipv4Addr;

use super::route::parse_default_route_index;

/// The gateway every `default_sas` fixture row carries (`192.168.1.1`).
const GW: Option<Ipv4Addr> = Some(Ipv4Addr::new(192, 168, 1, 1));

// Verified wire layout (XNU bsd/net/route.h + rtsock.c; 2026-12-30):
const OFF_MSGLEN: usize = 0; // u16 LE total length
const OFF_TYPE: usize = 3; // u8 message type
const OFF_INDEX: usize = 4; // u16 LE interface index
const OFF_FLAGS: usize = 8; // i32 LE route flags
const OFF_ADDRS: usize = 12; // i32 LE sockaddr bitmask
const HDR_LEN: usize = 92; // sizeof(struct rt_msghdr) = 0x5c

const RTM_GET: u8 = 0x4;
const RTM_ADD: u8 = 0x1;
const RTF_UP: u32 = 0x1;
const RTA_DST: u32 = 0x1;
const RTA_GATEWAY: u32 = 0x2;
const RTA_NETMASK: u32 = 0x4;
const AF_INET: u8 = 2;

/// One dump message: the 92-byte header + the given sockaddrs in RTA-bit
/// order, each `sa_len` bytes padded to 4 (`ROUNDUP32`). `sas` pairs carry
/// the `RTA_*` bitmask values (not bit indices).
fn route_msg(rtm_type: u8, index: u16, flags: u32, sas: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut addrs = 0u32;
    let mut body = Vec::new();
    for (mask, sa) in sas {
        addrs |= mask;
        body.extend_from_slice(sa);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    let total = HDR_LEN + body.len();
    let mut msg = vec![0u8; total];
    msg[OFF_MSGLEN..OFF_MSGLEN + 2].copy_from_slice(&(total as u16).to_le_bytes());
    msg[OFF_TYPE] = rtm_type;
    msg[OFF_INDEX..OFF_INDEX + 2].copy_from_slice(&index.to_le_bytes());
    msg[OFF_FLAGS..OFF_FLAGS + 4].copy_from_slice(&flags.to_le_bytes());
    msg[OFF_ADDRS..OFF_ADDRS + 4].copy_from_slice(&addrs.to_le_bytes());
    msg[HDR_LEN..].copy_from_slice(&body);
    msg
}

/// A 16-byte `AF_INET` sockaddr carrying the given 4 address bytes.
fn sa_in(addr: [u8; 4]) -> Vec<u8> {
    let mut sa = vec![0u8; 16];
    sa[0] = 16; // sa_len
    sa[1] = AF_INET;
    sa[4..8].copy_from_slice(&addr);
    sa
}

/// The full trio a real dump entry carries: DST + GATEWAY + NETMASK.
fn default_sas(gw: [u8; 4], mask: [u8; 4]) -> Vec<(u32, Vec<u8>)> {
    vec![
        (RTA_DST, sa_in([0, 0, 0, 0])),
        (RTA_GATEWAY, sa_in(gw)),
        (RTA_NETMASK, sa_in(mask)),
    ]
}

#[test]
fn finds_the_ipv4_default_route() {
    // A textbook `netstat -rn` default row: 0.0.0.0 via 192.168.1.1 on
    // interface index 4, UP.
    let msg = route_msg(
        RTM_GET,
        4,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    assert_eq!(parse_default_route_index(&msg), Some((4, GW)));
    // Non-default rows first, the default row second: first match wins.
    let host = route_msg(RTM_GET, 7, RTF_UP, &[(RTA_DST, sa_in([10, 0, 0, 0]))]);
    let dump = [&host[..], &msg[..]].concat();
    assert_eq!(parse_default_route_index(&dump), Some((4, GW)));
}

#[test]
fn no_default_route_yields_none() {
    // Connected-subnet rows only (what a machine without a gateway has).
    let dump = route_msg(RTM_GET, 7, RTF_UP, &[(RTA_DST, sa_in([192, 168, 1, 0]))]);
    assert_eq!(parse_default_route_index(&dump), None);
    // Empty table / shorter than one header.
    assert_eq!(parse_default_route_index(&[]), None);
    assert_eq!(parse_default_route_index(&[0u8; HDR_LEN - 1]), None);
}

#[test]
fn zero_dot_zero_overrides_are_not_the_default() {
    // The 0.0.0.0/1 + 128.0.0.0/1 pair VPNs install to override the
    // default route: dst 0.0.0.0 but a real netmask → not `default`
    // (netstat's mask predicate).
    let override_msg = route_msg(
        RTM_GET,
        9,
        RTF_UP,
        &default_sas([10, 8, 0, 1], [128, 0, 0, 0]),
    );
    assert_eq!(parse_default_route_index(&override_msg), None);
    // …but the real default behind them still resolves.
    let real = route_msg(
        RTM_GET,
        4,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    let dump = [&override_msg[..], &real[..]].concat();
    assert_eq!(parse_default_route_index(&dump), Some((4, GW)));
}

#[test]
fn a_down_route_is_not_the_default() {
    // RTF_UP cleared: the route sits in the table but carries nothing.
    let msg = route_msg(RTM_GET, 4, 0, &default_sas([192, 168, 1, 1], [0, 0, 0, 0]));
    assert_eq!(parse_default_route_index(&msg), None);
    // The UP twin of the same row resolves.
    let up = route_msg(
        RTM_GET,
        4,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    assert_eq!(parse_default_route_index(&up), Some((4, GW)));
}

#[test]
fn non_get_message_types_are_skipped() {
    // The dump only carries RTM_GET, but the parser stays defensive:
    // an RTM_ADD row is skipped, a later RTM_GET default resolves.
    let add = route_msg(
        RTM_ADD,
        4,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    let get = route_msg(
        RTM_GET,
        5,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    let dump = [&add[..], &get[..]].concat();
    assert_eq!(parse_default_route_index(&dump), Some((5, GW)));
}

#[test]
fn variable_length_sockaddrs_walk_correctly() {
    // A short (sa_len = 8) gateway sockaddr and a zero-length netmask:
    // the ROUNDUP32 walk must still land on the netmask slot.
    let mut gw = vec![0u8; 8];
    gw[0] = 8; // sa_len
    gw[1] = AF_INET;
    gw[4..8].copy_from_slice(&[192, 168, 1, 1]);
    let mut empty_mask = vec![0u8; 4];
    empty_mask[1] = AF_INET; // sa_len = 0 → counts as a zero mask
    let sas = vec![
        (RTA_DST, sa_in([0, 0, 0, 0])),
        (RTA_GATEWAY, gw),
        (RTA_NETMASK, empty_mask),
    ];
    let msg = route_msg(RTM_GET, 6, RTF_UP, &sas);
    assert_eq!(parse_default_route_index(&msg), Some((6, GW)));
}

#[test]
fn a_missing_netmask_slot_counts_as_default() {
    // DST-only row (no gateway, no netmask): 0.0.0.0 with an implicit
    // zero mask is the default route — and no gateway slot rides it.
    let msg = route_msg(RTM_GET, 3, RTF_UP, &[(RTA_DST, sa_in([0, 0, 0, 0]))]);
    assert_eq!(parse_default_route_index(&msg), Some((3, None)));
    // …and without the RTA_DST bit there is no destination to judge.
    let no_dst = route_msg(RTM_GET, 3, RTF_UP, &[(RTA_GATEWAY, sa_in([0, 0, 0, 0]))]);
    assert_eq!(parse_default_route_index(&no_dst), None);
}

/// F6b §4.9: the default route still resolves when its gateway is
/// unreadable — a missing `RTA_GATEWAY` bit (on-link) and a gateway
/// sockaddr too short to hold `sin_addr` both yield the index with a
/// `None` gateway, never a fabricated next hop.
#[test]
fn an_unreadable_gateway_yields_the_index_without_one() {
    // DST + NETMASK only: no RTA_GATEWAY bit in the message at all.
    let onlink = route_msg(
        RTM_GET,
        4,
        RTF_UP,
        &[
            (RTA_DST, sa_in([0, 0, 0, 0])),
            (RTA_NETMASK, sa_in([0, 0, 0, 0])),
        ],
    );
    assert_eq!(parse_default_route_index(&onlink), Some((4, None)));
    // A gateway sockaddr too short to hold sin_addr (sa_len = 4).
    let mut short_gw = vec![0u8; 4];
    short_gw[0] = 4; // sa_len
    short_gw[1] = AF_INET;
    let msg = route_msg(
        RTM_GET,
        5,
        RTF_UP,
        &[(RTA_DST, sa_in([0, 0, 0, 0])), (RTA_GATEWAY, short_gw)],
    );
    assert_eq!(parse_default_route_index(&msg), Some((5, None)));
}

#[test]
fn truncated_or_short_sockaddrs_never_match() {
    // A dst sockaddr too short to hold sin_addr (sa_len = 4): cannot be
    // verified as 0.0.0.0 → not the default, and no panic.
    let mut short = vec![0u8; 4];
    short[1] = AF_INET;
    let msg = route_msg(RTM_GET, 4, RTF_UP, &[(RTA_DST, short)]);
    assert_eq!(parse_default_route_index(&msg), None);
    // A non-IPv4 dst family is never the IPv4 default either.
    let mut v6 = vec![0u8; 16];
    v6[0] = 16;
    v6[1] = 30; // AF_INET6
    let msg = route_msg(RTM_GET, 4, RTF_UP, &[(RTA_DST, v6)]);
    assert_eq!(parse_default_route_index(&msg), None);
}

#[test]
fn garbage_tails_stop_the_walk_without_looping() {
    let good = route_msg(
        RTM_GET,
        4,
        RTF_UP,
        &default_sas([192, 168, 1, 1], [0, 0, 0, 0]),
    );
    // A trailing message claiming more bytes than the dump holds: the
    // valid part still parses (the walk stops at the garbage).
    let mut tail = [0u8; HDR_LEN + 8];
    tail[OFF_MSGLEN..OFF_MSGLEN + 2].copy_from_slice(&500u16.to_le_bytes());
    let dump = [&good[..], &tail[..]].concat();
    assert_eq!(parse_default_route_index(&dump), Some((4, GW)));
    // msglen = 0 and msglen < header: the walk breaks instead of
    // spinning or reading past the buffer.
    let zero = route_msg(RTM_GET, 4, RTF_UP, &default_sas([1, 1, 1, 1], [0, 0, 0, 0]));
    let mut zero_msg = zero.clone();
    zero_msg[OFF_MSGLEN..OFF_MSGLEN + 2].copy_from_slice(&0u16.to_le_bytes());
    assert_eq!(parse_default_route_index(&zero_msg), None);
    let mut short_msg = zero;
    short_msg.truncate(HDR_LEN - 1);
    assert_eq!(parse_default_route_index(&short_msg), None);
}

#[test]
fn the_index_is_read_from_the_header() {
    // Index 300 exercises the u16 LE read at offset 4 (and a value that
    // would truncate badly if read as u8).
    let msg = route_msg(
        RTM_GET,
        300,
        RTF_UP,
        &default_sas([10, 0, 0, 1], [0, 0, 0, 0]),
    );
    assert_eq!(
        parse_default_route_index(&msg),
        Some((300, Some(Ipv4Addr::new(10, 0, 0, 1))))
    );
}
