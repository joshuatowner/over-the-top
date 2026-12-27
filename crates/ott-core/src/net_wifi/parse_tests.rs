//! WF1 netlink parser tests: canned netlink byte buffers (no socket, no
//! radio) pin the whole attribute surface — wire framing, the four dump
//! parsers, the IE SSID/security parse and the rate/unit math. The
//! buffers mirror the kernel's wire order (little-endian, 4-byte
//! aligned) exactly as the host headers specify.

use crate::net_wifi::parse::{
    attr_mac, find_ie, mbm_to_dbm, security_from_ies, ssid_from_ies, AttrIter, MsgIter, NlAttr,
    NlMsghdr,
};
use crate::net_wifi::rows::{
    association_of, parse_interface, parse_scan, parse_station, parse_survey, rate_mbps, ATTR_BSS,
    ATTR_CHANNEL_WIDTH, ATTR_IFINDEX, ATTR_IFNAME, ATTR_IFTYPE, ATTR_MAC, ATTR_SSID,
    ATTR_WIPHY_FREQ, BSS_BSSID, BSS_FREQUENCY, BSS_INFORMATION_ELEMENTS, BSS_SEEN_MS_AGO,
    BSS_SIGNAL_MBM, RATE_BITRATE, RATE_BITRATE32, STA_CONNECTED_TIME, STA_SIGNAL, STA_SIGNAL_AVG,
    STA_TX_BITRATE, STA_TX_RETRIES, SURVEY_FREQUENCY, SURVEY_IN_USE, SURVEY_NOISE, SURVEY_TIME,
    SURVEY_TIME_BUSY,
};
use crate::net_wifi::types::{WifiBand, WifiIfType, WifiSecurity};

/// One aligned netlink attribute.
fn attr(ty: u16, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(4 + payload.len() + 3);
    v.extend_from_slice(&((4 + payload.len()) as u16).to_ne_bytes());
    v.extend_from_slice(&ty.to_ne_bytes());
    v.extend_from_slice(payload);
    while v.len() % 4 != 0 {
        v.push(0);
    }
    v
}

/// One genl message body (`genlmsghdr` + attributes) — the payload the
/// parsers consume (the `nlmsghdr` rides only on the wire).
fn genl(attrs: &[u8]) -> Vec<u8> {
    let mut v = vec![5, 1, 0, 0]; // cmd=GET_INTERFACE, version 1, reserved
    v.extend_from_slice(attrs);
    v
}

/// One full wire message: `nlmsghdr` + genl body.
fn msg(attrs: &[u8]) -> Vec<u8> {
    let body = genl(attrs);
    let mut v = Vec::new();
    let len = 16 + body.len();
    v.extend_from_slice(&(len as u32).to_ne_bytes());
    v.extend_from_slice(&43u16.to_ne_bytes()); // family id (dynamic on host)
    v.extend_from_slice(&1u16.to_ne_bytes()); // NLM_F_REQUEST
    v.extend_from_slice(&7u32.to_ne_bytes()); // seq
    v.extend_from_slice(&0u32.to_ne_bytes()); // pid
    v.extend_from_slice(&body);
    v
}

fn u32_bytes(v: u32) -> [u8; 4] {
    v.to_ne_bytes()
}

fn u64_bytes(v: u64) -> [u8; 8] {
    v.to_ne_bytes()
}

/// An associated-interface row: wlan0 / ifindex 2 / station / MAC /
/// SSID / 5180 MHz / 80 MHz.
fn interface_row() -> Vec<u8> {
    let mut attrs = attr(ATTR_IFNAME, b"wlan0\0");
    attrs.extend(attr(ATTR_IFINDEX, &u32_bytes(2)));
    attrs.extend(attr(ATTR_IFTYPE, &[2]));
    attrs.extend(attr(ATTR_MAC, &[0x02, 0, 0, 0, 0, 1]));
    attrs.extend(attr(ATTR_SSID, b"PERSONA-5G"));
    attrs.extend(attr(ATTR_WIPHY_FREQ, &u32_bytes(5180)));
    attrs.extend(attr(ATTR_CHANNEL_WIDTH, &3u16.to_ne_bytes()));
    genl(&attrs)
}

/// An unassociated-interface row: no SSID, no frequency.
fn unassociated_row() -> Vec<u8> {
    let mut attrs = attr(ATTR_IFNAME, b"wlan0\0");
    attrs.extend(attr(ATTR_IFINDEX, &u32_bytes(2)));
    attrs.extend(attr(ATTR_IFTYPE, &[2]));
    genl(&attrs)
}

/// An RSN IE (tag 48) carrying the given AKM selectors.
fn rsn_ie(akms: &[u8]) -> Vec<u8> {
    let mut body = vec![0x01, 0x00];
    body.extend_from_slice(&[0x00, 0x50, 0xf2, 0x04]);
    body.extend_from_slice(&[0x01, 0x00, 0x00, 0x50, 0xf2, 0x02]);
    body.push(akms.len() as u8);
    body.push(0);
    for a in akms {
        body.extend_from_slice(&[0x00, 0x50, 0xf2, *a]);
    }
    let mut ie = vec![48, body.len() as u8];
    ie.extend_from_slice(&body);
    ie
}

/// An SSID IE (tag 0).
fn ssid_ie(ssid: &str) -> Vec<u8> {
    let mut ie = vec![0, ssid.len() as u8];
    ie.extend_from_slice(ssid.as_bytes());
    ie
}

/// The message iterator walks a multi-message datagram and stops on a
/// malformed row (defensive, E15 §2.1).
#[test]
fn msg_iter_walks_and_stops() {
    let mut buf = msg(&attr(ATTR_IFNAME, b"wlan0\0"));
    buf.extend(msg(&attr(ATTR_IFNAME, b"wlan1\0")));
    let mut iter = MsgIter::new(&buf);
    let first = iter.next().expect("first message");
    assert_eq!(first.hdr.nlmsg_seq, 7);
    assert!(iter.next().is_some());
    assert!(iter.next().is_none());
    // A truncated trailing header ends the iteration, never panics.
    let truncated = &buf[..buf.len() - 4];
    let mut iter = MsgIter::new(truncated);
    assert!(iter.next().is_some());
    let _ = iter.next();
}

/// Attribute types mask the `NLA_F_NESTED` bit; overlong lengths end the
/// iteration.
#[test]
fn attr_iter_masks_and_stops() {
    let mut attrs = attr(ATTR_IFNAME | (1 << 15), b"wlan0\0"); // NLA_F_NESTED
    attrs.extend(attr(ATTR_IFINDEX, &u32_bytes(2)));
    let mut iter = AttrIter::new(&attrs);
    let (ty, val) = iter.next().expect("nested-masked attr");
    assert_eq!(ty, ATTR_IFNAME);
    assert_eq!(val, b"wlan0\0");
    // A length beyond the buffer ends the walk.
    let bogus = attr(ATTR_IFNAME, &[]);
    let bogus: Vec<u8> = bogus
        .iter()
        .enumerate()
        .map(|(i, b)| if i == 0 { 250 } else { *b })
        .collect();
    let mut iter = AttrIter::new(&bogus);
    assert!(iter.next().is_none());
}

/// `GET_INTERFACE` rows resolve to identity + association (channel 36,
/// 5 GHz, 80 MHz); unassociated rows carry no association.
#[test]
fn interface_rows_resolve() {
    let info = parse_interface(&interface_row()).expect("associated row");
    assert_eq!(info.name, "wlan0");
    assert_eq!(info.ifindex, 2);
    assert_eq!(info.iftype, WifiIfType::Station);
    assert_eq!(info.mac, Some([0x02, 0, 0, 0, 0, 1]));
    assert_eq!(info.ssid.as_deref(), Some("PERSONA-5G"));
    assert_eq!(info.freq_mhz, Some(5180));
    let assoc = association_of(&info).expect("association present");
    assert_eq!(assoc.freq_mhz, Some(5180));
    let channel = assoc.channel.expect("channel resolved");
    assert_eq!(channel.number, 36);
    assert_eq!(channel.band, WifiBand::Ghz5);
    assert_eq!(assoc.width.map(|w| w.mhz()), Some(80));

    let plain = parse_interface(&unassociated_row()).expect("unassociated row");
    assert!(association_of(&plain).is_none());
}

/// Rows without the identity attributes drop (never guessed).
#[test]
fn interface_row_without_identity_drops() {
    assert!(parse_interface(&genl(&attr(ATTR_IFNAME, b"wlan0\0"))).is_none());
    assert!(parse_interface(&genl(&[])).is_none());
}

/// `GET_STATION` rows: u8-wrapped s8 dBm, nested rate info in Mbps,
/// retries/failed/connected-time/bytes counters.
#[test]
fn station_row_resolves() {
    let mut rate = attr(RATE_BITRATE, &12009u16.to_ne_bytes());
    rate.extend(attr(RATE_BITRATE32, &12009u32.to_ne_bytes()));
    let mut attrs = attr(ATTR_MAC, &[0x02, 0, 0, 0xaa, 0xbb, 0xcc]);
    attrs.extend(attr(STA_SIGNAL, &[0xcc])); // -52 dBm wrapped in u8
    attrs.extend(attr(STA_SIGNAL_AVG, &[0xcc - 2])); // -54 dBm
    attrs.extend(attr(STA_TX_BITRATE, &rate));
    attrs.extend(attr(STA_TX_RETRIES, &u32_bytes(1284)));
    attrs.extend(attr(STA_CONNECTED_TIME, &u64_bytes(11_520_000)));
    let stats = parse_station(&genl(&attrs)).expect("station row");
    assert_eq!(stats.bssid, Some([0x02, 0, 0, 0xaa, 0xbb, 0xcc]));
    assert_eq!(stats.signal_dbm, Some(-52));
    assert_eq!(stats.signal_avg_dbm, Some(-54));
    assert_eq!(stats.tx_bitrate_mbps, Some(1200.9));
    assert_eq!(stats.tx_retries, Some(1284));
    assert_eq!(stats.connected_time_ms, Some(11_520_000));
    // A row without any recognized attribute is dropped, not zeroed.
    assert!(parse_station(&genl(&attr(0x999, &[1]))).is_none());
}

/// The wide (32-bit) rate attribute wins over the 16-bit one; raw rides
/// 100 kbit/s units, so ÷10 lands Mbps.
#[test]
fn rate_bitrate32_wins() {
    let mut nested = attr(RATE_BITRATE, &100u16.to_ne_bytes());
    nested.extend(attr(RATE_BITRATE32, &7u32.to_ne_bytes()));
    assert_eq!(rate_mbps(&nested), Some(0.7));
    let only16 = attr(RATE_BITRATE, &12009u16.to_ne_bytes());
    assert_eq!(rate_mbps(&only16), Some(1200.9));
    assert_eq!(rate_mbps(&attr(0x999, &[1])), None);
}

/// `GET_SURVEY` rows: noise dBm, in-use flag, busy fraction from the
/// cumulative counters; a row without a frequency drops.
#[test]
fn survey_row_resolves() {
    let mut attrs = attr(SURVEY_FREQUENCY, &u32_bytes(5180));
    attrs.extend(attr(SURVEY_NOISE, &[0xa3])); // -93 dBm wrapped
    attrs.extend(attr(SURVEY_IN_USE, &[]));
    attrs.extend(attr(SURVEY_TIME, &u64_bytes(100_000)));
    attrs.extend(attr(SURVEY_TIME_BUSY, &u64_bytes(12_000)));
    let entry = parse_survey(&genl(&attrs)).expect("survey row");
    assert_eq!(entry.freq_mhz, 5180);
    assert_eq!(entry.channel.map(|c| c.number), Some(36));
    assert_eq!(entry.noise_dbm, Some(-93));
    assert!(entry.in_use);
    assert!((entry.busy_fraction().expect("busy") - 0.12).abs() < 1e-9);
    // No frequency → dropped.
    assert!(parse_survey(&genl(&attr(SURVEY_NOISE, &[0xa3]))).is_none());
    // Zero total time → honest None busy fraction, never 0.
    let zero = parse_survey(&genl(
        &[
            attr(SURVEY_FREQUENCY, &u32_bytes(5180)),
            attr(SURVEY_TIME, &u64_bytes(0)),
            attr(SURVEY_TIME_BUSY, &u64_bytes(0)),
        ]
        .concat(),
    ))
    .expect("zero-time row");
    assert_eq!(zero.busy_fraction(), None);
}

/// `GET_SCAN` rows: nested BSS wrapper, mBm→dBm, seen age, IE-derived
/// SSID + WPA3 security.
#[test]
fn scan_row_resolves() {
    let mut ies = ssid_ie("PERSONA-5G");
    ies.extend(rsn_ie(&[8])); // SAE only → WPA3
    let mut bss = attr(BSS_BSSID, &[0x02, 0, 0, 0xaa, 0xbb, 0xcc]);
    bss.extend(attr(BSS_FREQUENCY, &u32_bytes(5180)));
    bss.extend(attr(BSS_SIGNAL_MBM, &(-5200i32).to_ne_bytes()));
    bss.extend(attr(BSS_SEEN_MS_AGO, &u32_bytes(42_000)));
    bss.extend(attr(BSS_INFORMATION_ELEMENTS, &ies));
    let row = parse_scan(&genl(&attr(ATTR_BSS, &bss))).expect("scan row");
    assert_eq!(row.bssid, [0x02, 0, 0, 0xaa, 0xbb, 0xcc]);
    assert_eq!(row.ssid.as_deref(), Some("PERSONA-5G"));
    assert_eq!(row.channel.map(|c| c.number), Some(36));
    assert_eq!(row.signal_dbm, Some(-52));
    assert_eq!(row.seen_ms_ago, Some(42_000));
    assert_eq!(row.security, WifiSecurity::Wpa3);
    // No BSS wrapper → dropped.
    assert!(parse_scan(&genl(&attr(ATTR_IFNAME, b"x\0"))).is_none());
}

/// The security grid: SAE-only → WPA3, PSK → WPA2, both → transition,
/// legacy WPA IE, open, and unknown without IEs.
#[test]
fn security_grid() {
    let wpa3 = rsn_ie(&[8]);
    let wpa2 = rsn_ie(&[2]);
    let mixed = rsn_ie(&[2, 8]);
    let wpa_ie = vec![221, 6, 0x00, 0x50, 0xf2, 0x01, 0x01, 0x00];
    assert_eq!(security_from_ies(&wpa3), WifiSecurity::Wpa3);
    assert_eq!(security_from_ies(&wpa2), WifiSecurity::Wpa2);
    assert_eq!(security_from_ies(&mixed), WifiSecurity::Wpa2Wpa3);
    assert_eq!(security_from_ies(&wpa_ie), WifiSecurity::Wpa);
    assert_eq!(security_from_ies(&ssid_ie("X")), WifiSecurity::Open);
    assert_eq!(security_from_ies(&[]), WifiSecurity::Open);
}

/// IE walking: SSID present/hidden, malformed blobs end the walk.
#[test]
fn ie_walk() {
    assert_eq!(
        ssid_from_ies(&ssid_ie("LAB-24G-07")).as_deref(),
        Some("LAB-24G-07")
    );
    assert_eq!(ssid_from_ies(&rsn_ie(&[8])), None); // no SSID IE
    assert_eq!(
        find_ie(&[0, 3, b'a', b'b', b'c', 48, 0], 48),
        Some(&[] as &[u8])
    );
    // A length running past the blob ends the walk (never panics).
    assert_eq!(find_ie(&[0, 9, b'a'], 0), None);
}

/// mBm → dBm truncates toward zero and clamps to the i8 range.
#[test]
fn mbm_conversion() {
    assert_eq!(mbm_to_dbm(-5200), -52);
    assert_eq!(mbm_to_dbm(-5250), -52);
    assert_eq!(mbm_to_dbm(-40000), -128);
    assert_eq!(mbm_to_dbm(40000), 127);
}

/// The scalar readers bound-check (short payloads → None, never panic).
#[test]
fn scalar_readers_bound_check() {
    assert_eq!(attr_mac(&[1, 2, 3]), None);
    assert_eq!(attr_mac(&[1, 2, 3, 4, 5, 6, 7]), Some([1, 2, 3, 4, 5, 6]));
    let hdr = NlMsghdr {
        nlmsg_len: 16,
        nlmsg_type: 0,
        nlmsg_flags: 0,
        nlmsg_seq: 0,
        nlmsg_pid: 0,
    };
    assert_eq!(hdr.nlmsg_len, 16);
    let a = NlAttr {
        nla_len: 4,
        nla_type: 1,
    };
    assert_eq!(a.nla_len, 4);
}
