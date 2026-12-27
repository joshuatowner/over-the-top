//! WF1: netlink wire framing + 802.11 information-element parsing
//! (WIFI_FEASIBILITY §1.2/§1.6 — the hand-rolled genl client's pure
//! half). **Zero socket, zero shell:** every function here is a
//! byte-slice operation over canned netlink buffers, so the whole wire
//! surface is unit-testable without a radio (the `net_sockets/procfs`
//! defensive-parse precedent: malformed rows drop, never panic; every
//! kernel field lands as an honest `Option`).
//!
//! The nl80211 row parsers live in [`super::rows`]; this module is the
//! framing/attribute/IE vocabulary they are built from. Wire structs are
//! `#[repr(C)]` mirrors of the kernel uapi ABI
//! (`include/uapi/linux/{netlink,genetlink}.h` — every constant was read
//! off the host headers, 2026-12-27); size asserts pin the layout at
//! compile time.
//!
//! WF2: only the Linux `nl80211` lane calls the wire framing, so off
//! Linux the module carries the platform-module dead-code allowance (the
//! `net_sockets/procfs` precedent) — the IE/security vocabulary the mock
//! exercises stays live everywhere.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::net_wifi::types::WifiSecurity;

/// `NLMSG_ERROR` — payload is `nlmsgerr { int error; nlmsghdr; attrs }`.
pub const NLMSG_ERROR: u16 = 2;
/// `NLMSG_DONE` — end of a dump.
pub const NLMSG_DONE: u16 = 3;
/// Netlink/NLA alignment (bytes).
pub const NLMSG_ALIGNTO: usize = 4;
/// `genlmsghdr` size (`cmd u8 + version u8 + reserved u16`).
pub const GENL_HDRLEN: usize = 4;
/// Attribute-type mask (strips `NLA_F_NESTED` / byteorder bits).
pub const NLA_TYPE_MASK: u16 = 0x3fff;

/// 802.11 information-element tag: SSID.
pub const IE_SSID: u8 = 0;
/// 802.11 information-element tag: RSN.
pub const IE_RSN: u8 = 48;
/// 802.11 information-element tag: WPA (OUI 00-50-f2 vendor IE).
pub const IE_WPA: u8 = 221;
/// The OUI prefix of WPA/RSN AKM suites (00-50-f2).
pub const AKM_OUI: [u8; 3] = [0x00, 0x50, 0xf2];
/// AKM selector 00-50-f2:1 — 802.1X (WPA/WPA2-Enterprise).
pub const AKM_8021X: u8 = 1;
/// AKM selector 00-50-f2:2 — PSK (WPA/WPA2-Personal).
pub const AKM_PSK: u8 = 2;
/// AKM selector 00-50-f2:8 — SAE (WPA3-Personal).
pub const AKM_SAE: u8 = 8;

// ── Wire structs (kernel uapi ABI, layout-asserted below) ─────────────────

/// `struct nlmsghdr` (16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NlMsghdr {
    /// Total message length, aligned.
    pub nlmsg_len: u32,
    /// Multicast group id / genl family id.
    pub nlmsg_type: u16,
    /// `NLM_F_*` flags.
    pub nlmsg_flags: u16,
    /// Sequence number (echoed by the kernel).
    pub nlmsg_seq: u32,
    /// Sender port id (0 = kernel).
    pub nlmsg_pid: u32,
}

/// `struct nlattr` (4-byte header, payload follows, 4-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NlAttr {
    /// Header + payload length, aligned.
    pub nla_len: u16,
    /// Attribute type (+ `NLA_F_NESTED`/byteorder bits).
    pub nla_type: u16,
}

/// `struct sockaddr_nl` (12 bytes; bind address for netlink sockets).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SockaddrNl {
    /// `AF_NETLINK`.
    pub nl_family: u16,
    /// Kernel padding.
    pub nl_pad: u16,
    /// Port id (0 = auto-assign).
    pub nl_pid: u32,
    /// Multicast groups mask.
    pub nl_groups: u32,
}

const _: () = assert!(std::mem::size_of::<NlMsghdr>() == 16);
const _: () = assert!(std::mem::size_of::<NlAttr>() == 4);
const _: () = assert!(std::mem::size_of::<SockaddrNl>() == 12);

/// Round `len` up to the netlink/NLA alignment.
pub fn nl_align(len: usize) -> usize {
    (len + NLMSG_ALIGNTO - 1) & !(NLMSG_ALIGNTO - 1)
}

/// One netlink message of a received datagram: header + payload (the
/// bytes after the 16-byte `nlmsghdr` — `genlmsghdr` + attributes).
#[derive(Debug, Clone, Copy)]
pub struct NlMsg<'a> {
    /// The message header.
    pub hdr: NlMsghdr,
    /// Payload after the header (may be empty).
    pub payload: &'a [u8],
}

impl<'a> NlMsg<'a> {
    /// The bytes after the `genlmsghdr` (empty when the payload is too
    /// short to hold the header — defensive).
    pub fn attr_region(&self) -> &[u8] {
        if self.payload.len() >= GENL_HDRLEN {
            &self.payload[GENL_HDRLEN..]
        } else {
            &self.payload[..0]
        }
    }
}

/// Iterate the netlink messages packed in one received datagram.
/// Malformed/truncated rows end the iteration (defensive, E15 §2.1).
pub struct MsgIter<'a> {
    buf: &'a [u8],
    off: usize,
}

impl<'a> MsgIter<'a> {
    /// New iterator over a received datagram.
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, off: 0 }
    }

    /// The next message, or `None` at the end / on a malformed row.
    pub fn next(&mut self) -> Option<NlMsg<'a>> {
        let hdr = read_nlmsghdr(&self.buf[self.off.min(self.buf.len())..])?;
        let len = hdr.nlmsg_len as usize;
        if len < std::mem::size_of::<NlMsghdr>() || self.off + len > self.buf.len() {
            return None;
        }
        let msg = NlMsg {
            hdr,
            payload: &self.buf[self.off + std::mem::size_of::<NlMsghdr>()..self.off + len],
        };
        self.off += nl_align(len);
        Some(msg)
    }
}

/// Read one `nlmsghdr` from a slice (bounds-checked).
fn read_nlmsghdr(buf: &[u8]) -> Option<NlMsghdr> {
    if buf.len() < std::mem::size_of::<NlMsghdr>() {
        return None;
    }
    Some(NlMsghdr {
        nlmsg_len: u32::from_ne_bytes(buf[0..4].try_into().ok()?),
        nlmsg_type: u16::from_ne_bytes(buf[4..6].try_into().ok()?),
        nlmsg_flags: u16::from_ne_bytes(buf[6..8].try_into().ok()?),
        nlmsg_seq: u32::from_ne_bytes(buf[8..12].try_into().ok()?),
        nlmsg_pid: u32::from_ne_bytes(buf[12..16].try_into().ok()?),
    })
}

/// Iterate the netlink attributes of one payload region.
pub struct AttrIter<'a> {
    buf: &'a [u8],
    off: usize,
}

impl<'a> AttrIter<'a> {
    /// New iterator over an attribute region.
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, off: 0 }
    }

    /// The next `(type, payload)` pair; `NLA_F_NESTED`/byteorder bits are
    /// masked off the type. Malformed rows end the iteration.
    pub fn next_attr(&mut self) -> Option<(u16, &'a [u8])> {
        if self.off + std::mem::size_of::<NlAttr>() > self.buf.len() {
            return None;
        }
        let head = &self.buf[self.off..self.off + std::mem::size_of::<NlAttr>()];
        let len = u16::from_ne_bytes(head[0..2].try_into().ok()?) as usize;
        let ty = u16::from_ne_bytes(head[2..4].try_into().ok()?) & NLA_TYPE_MASK;
        if len < std::mem::size_of::<NlAttr>() || self.off + len > self.buf.len() {
            return None;
        }
        let payload = &self.buf[self.off + std::mem::size_of::<NlAttr>()..self.off + len];
        self.off += nl_align(len);
        Some((ty, payload))
    }

    /// The payload of the first attribute of type `want` (scans the
    /// whole region).
    pub fn get(&mut self, want: u16) -> Option<&'a [u8]> {
        while let Some((ty, val)) = self.next_attr() {
            if ty == want {
                return Some(val);
            }
        }
        None
    }
}

impl<'a> Iterator for AttrIter<'a> {
    type Item = (u16, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        self.next_attr()
    }
}

// ── Scalar readers (bounds-checked, native-endian = kernel wire order) ────

/// Read a `u16` attribute payload.
pub fn attr_u16(val: &[u8]) -> Option<u16> {
    if val.len() >= 2 {
        Some(u16::from_ne_bytes(val[0..2].try_into().ok()?))
    } else {
        None
    }
}

/// Read a `u32` attribute payload.
pub fn attr_u32(val: &[u8]) -> Option<u32> {
    if val.len() >= 4 {
        Some(u32::from_ne_bytes(val[0..4].try_into().ok()?))
    } else {
        None
    }
}

/// Read a `u64` attribute payload.
pub fn attr_u64(val: &[u8]) -> Option<u64> {
    if val.len() >= 8 {
        Some(u64::from_ne_bytes(val[0..8].try_into().ok()?))
    } else {
        None
    }
}

/// Read an `i32` attribute payload (mBm signals).
pub fn attr_i32(val: &[u8]) -> Option<i32> {
    if val.len() >= 4 {
        Some(i32::from_ne_bytes(val[0..4].try_into().ok()?))
    } else {
        None
    }
}

/// Read a `u8` attribute payload wrapped as s8 (the kernel sends dBm as
/// u8 wrapping s8 — WIFI_FEASIBILITY §1.2).
pub fn attr_s8(val: &[u8]) -> Option<i8> {
    Some(val.first().copied()? as i8)
}

/// Read a 6-byte MAC address.
pub fn attr_mac(val: &[u8]) -> Option<[u8; 6]> {
    if val.len() >= 6 {
        Some(val[0..6].try_into().ok()?)
    } else {
        None
    }
}

/// Convert an mBm signal (100 × dBm) to integer dBm (truncating toward
/// zero, clamped to the i8 range — the honest coarse dBm chip).
pub fn mbm_to_dbm(mbm: i32) -> i8 {
    (mbm / 100).clamp(i8::MIN as i32, i8::MAX as i32) as i8
}

// ── Information elements (SSID + security from raw beacon/probe IEs) ─────

/// The payload of the first 802.11 information element with tag `tag`,
/// or `None` when the IE blob is absent/malformed.
pub fn find_ie(ies: &[u8], tag: u8) -> Option<&[u8]> {
    let mut off = 0;
    while off + 2 <= ies.len() {
        let ie_tag = ies[off];
        let ie_len = ies[off + 1] as usize;
        if off + 2 + ie_len > ies.len() {
            return None;
        }
        if ie_tag == tag {
            return Some(&ies[off + 2..off + 2 + ie_len]);
        }
        off += 2 + ie_len;
    }
    None
}

/// The SSID from an IE blob (tag 0); `None` when hidden/malformed.
pub fn ssid_from_ies(ies: &[u8]) -> Option<String> {
    let ssid = find_ie(ies, IE_SSID)?;
    if ssid.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(ssid).into_owned())
    }
}

/// The AKM selectors (OUI 00-50-f2) of an RSN IE payload.
fn rsn_akms(rsn: &[u8]) -> Vec<u8> {
    // version u16le · group cipher u32le · pairwise cnt u16le ·
    // pairwise[cnt]·4 · akm cnt u16le · akm[cnt]·4
    let mut off = 6;
    let pairwise = match attr_u16(rsn.get(off..).unwrap_or(&[])) {
        Some(v) => v,
        None => return Vec::new(),
    };
    off += 2 + pairwise as usize * 4;
    let count = match attr_u16(rsn.get(off..).unwrap_or(&[])) {
        Some(v) => v as usize,
        None => return Vec::new(),
    };
    off += 2;
    let mut akms = Vec::new();
    for i in 0..count {
        if let Some(a) = rsn.get(off + i * 4..) {
            if a.len() >= 4 && a[0..3] == AKM_OUI {
                akms.push(a[3]);
            }
        }
    }
    akms
}

/// Classify an RSN IE into the conservative [`WifiSecurity`] grid.
fn classify_rsn(rsn: &[u8]) -> WifiSecurity {
    let akms = rsn_akms(rsn);
    let sae = akms.contains(&AKM_SAE);
    let classic = akms.contains(&AKM_8021X) || akms.contains(&AKM_PSK);
    match (sae, classic) {
        (true, false) => WifiSecurity::Wpa3,
        (true, true) => WifiSecurity::Wpa2Wpa3,
        (false, true) => WifiSecurity::Wpa2,
        (false, false) => WifiSecurity::RsnOther,
    }
}

/// The conservative security class of an IE blob (RSN tag 48 first, then
/// the legacy WPA IE tag 221; no IEs at all is the caller's `Unknown`).
pub fn security_from_ies(ies: &[u8]) -> WifiSecurity {
    if let Some(rsn) = find_ie(ies, IE_RSN) {
        return classify_rsn(rsn);
    }
    if find_ie(ies, IE_WPA).is_some_and(|wpa| wpa.starts_with(&AKM_OUI)) {
        return WifiSecurity::Wpa;
    }
    WifiSecurity::Open
}
