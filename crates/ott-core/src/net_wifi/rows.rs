//! WF1: the four nl80211 dump-row parsers (WIFI_FEASIBILITY §1.2 —
//! `GET_INTERFACE` / `GET_STATION` / `GET_SURVEY` / `GET_SCAN`). Pure
//! byte-slice functions over the canned buffers of `parse_tests` — every
//! kernel field lands as an honest `Option`, malformed rows drop, never
//! panic. The nl80211 command/attribute constants below were read off
//! the host headers (`/usr/include/linux/nl80211.h`, 2026-12-27).
//!
//! WF2: only the Linux `nl80211` lane calls the row parsers, so off
//! Linux the module carries the platform-module dead-code allowance (the
//! `net_sockets/procfs` precedent).

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::net_wifi::channel::{channel_from_mhz, channel_width_from_nl80211};
use crate::net_wifi::parse::{
    attr_i32, attr_mac, attr_s8, attr_u16, attr_u32, attr_u64, mbm_to_dbm, security_from_ies,
    ssid_from_ies, AttrIter, GENL_HDRLEN,
};
use crate::net_wifi::types::{
    WifiAssociation, WifiChannelWidth, WifiIfType, WifiNeighbor, WifiSecurity, WifiStationStats,
    WifiSurveyEntry,
};

/// `NL80211_CMD_GET_INTERFACE` (dumpable, unprivileged).
pub const CMD_GET_INTERFACE: u8 = 5;
/// `NL80211_CMD_GET_STATION` (dumpable, unprivileged).
pub const CMD_GET_STATION: u8 = 17;
/// `NL80211_CMD_GET_SCAN` (dump = cache read, unprivileged; the
/// `TRIGGER_SCAN` neighbour stays untouched — CAP_NET_ADMIN).
pub const CMD_GET_SCAN: u8 = 32;
/// `NL80211_CMD_GET_SURVEY` (dump, unprivileged).
pub const CMD_GET_SURVEY: u8 = 50;

/// `NL80211_ATTR_IFINDEX`.
pub const ATTR_IFINDEX: u16 = 3;
/// `NL80211_ATTR_IFNAME`.
pub const ATTR_IFNAME: u16 = 4;
/// `NL80211_ATTR_IFTYPE`.
pub const ATTR_IFTYPE: u16 = 5;
/// `NL80211_ATTR_MAC`.
pub const ATTR_MAC: u16 = 6;
/// `NL80211_ATTR_WIPHY_FREQ`.
pub const ATTR_WIPHY_FREQ: u16 = 38;
/// `NL80211_ATTR_BSS` (nested wrapper of one scan-cache BSS).
pub const ATTR_BSS: u16 = 47;
/// `NL80211_ATTR_SSID`.
pub const ATTR_SSID: u16 = 52;
/// `NL80211_ATTR_CHANNEL_WIDTH`.
pub const ATTR_CHANNEL_WIDTH: u16 = 159;

/// `NL80211_STA_INFO_SIGNAL` (u8 wrapping s8 dBm).
pub const STA_SIGNAL: u16 = 7;
/// `NL80211_STA_INFO_TX_BITRATE` (nested rate info).
pub const STA_TX_BITRATE: u16 = 8;
/// `NL80211_STA_INFO_TX_RETRIES`.
pub const STA_TX_RETRIES: u16 = 11;
/// `NL80211_STA_INFO_TX_FAILED`.
pub const STA_TX_FAILED: u16 = 12;
/// `NL80211_STA_INFO_SIGNAL_AVG`.
pub const STA_SIGNAL_AVG: u16 = 13;
/// `NL80211_STA_INFO_RX_BITRATE` (nested rate info).
pub const STA_RX_BITRATE: u16 = 14;
/// `NL80211_STA_INFO_CONNECTED_TIME` (ms).
pub const STA_CONNECTED_TIME: u16 = 16;
/// `NL80211_STA_INFO_BEACON_LOSS`.
pub const STA_BEACON_LOSS: u16 = 18;
/// `NL80211_STA_INFO_RX_BYTES64`.
pub const STA_RX_BYTES64: u16 = 23;
/// `NL80211_STA_INFO_TX_BYTES64`.
pub const STA_TX_BYTES64: u16 = 24;

/// `NL80211_RATE_INFO_BITRATE` (u16, 100 kbit/s).
pub const RATE_BITRATE: u16 = 1;
/// `NL80211_RATE_INFO_BITRATE32` (u32, 100 kbit/s).
pub const RATE_BITRATE32: u16 = 5;

/// `NL80211_SURVEY_INFO_FREQUENCY`.
pub const SURVEY_FREQUENCY: u16 = 1;
/// `NL80211_SURVEY_INFO_NOISE` (u8 wrapping s8 dBm).
pub const SURVEY_NOISE: u16 = 2;
/// `NL80211_SURVEY_INFO_IN_USE` (flag attribute).
pub const SURVEY_IN_USE: u16 = 3;
/// `NL80211_SURVEY_INFO_TIME` (ms).
pub const SURVEY_TIME: u16 = 4;
/// `NL80211_SURVEY_INFO_TIME_BUSY` (ms).
pub const SURVEY_TIME_BUSY: u16 = 5;
/// `NL80211_SURVEY_INFO_TIME_EXT_BUSY` (ms).
pub const SURVEY_TIME_EXT_BUSY: u16 = 6;
/// `NL80211_SURVEY_INFO_TIME_RX` (ms).
pub const SURVEY_TIME_RX: u16 = 7;
/// `NL80211_SURVEY_INFO_TIME_TX` (ms).
pub const SURVEY_TIME_TX: u16 = 8;
/// `NL80211_SURVEY_INFO_TIME_SCAN` (ms).
pub const SURVEY_TIME_SCAN: u16 = 9;

/// `NL80211_BSS_BSSID`.
pub const BSS_BSSID: u16 = 1;
/// `NL80211_BSS_FREQUENCY`.
pub const BSS_FREQUENCY: u16 = 2;
/// `NL80211_BSS_INFORMATION_ELEMENTS`.
pub const BSS_INFORMATION_ELEMENTS: u16 = 6;
/// `NL80211_BSS_SIGNAL_MBM` (s32, mBm = 100 × dBm).
pub const BSS_SIGNAL_MBM: u16 = 7;
/// `NL80211_BSS_SEEN_MS_AGO`.
pub const BSS_SEEN_MS_AGO: u16 = 10;

/// The attribute region of a genl message payload.
fn genl_region(payload: &[u8]) -> &[u8] {
    if payload.len() >= GENL_HDRLEN {
        &payload[GENL_HDRLEN..]
    } else {
        payload
    }
}

/// The current unicast rate of a nested `rate_info` attribute, in Mbps
/// (`RATE_INFO` rides 100 kbit/s units → ÷10; `BITRATE32` wins when
/// both ride).
pub fn rate_mbps(nested: &[u8]) -> Option<f64> {
    let mut raw16 = None;
    let mut raw32 = None;
    for (ty, val) in AttrIter::new(nested) {
        match ty {
            RATE_BITRATE32 => raw32 = attr_u32(val),
            RATE_BITRATE => raw16 = attr_u16(val),
            _ => {}
        }
    }
    let raw = raw32.map(u64::from).or_else(|| raw16.map(u64::from))?;
    Some(raw as f64 / 10.0)
}

/// The interface identity of one `GET_INTERFACE` reply row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfaceInfo {
    /// Interface name.
    pub name: String,
    /// Kernel ifindex.
    pub ifindex: u32,
    /// Interface kind.
    pub iftype: WifiIfType,
    /// The interface's own MAC.
    pub mac: Option<[u8; 6]>,
    /// Connected SSID (association-only attribute).
    pub ssid: Option<String>,
    /// Center frequency in MHz (association-only attribute).
    pub freq_mhz: Option<u32>,
    /// Channel width (802.11n+).
    pub width: Option<WifiChannelWidth>,
}

/// Map an `nl80211_iftype` value.
fn iftype_from(value: u8) -> WifiIfType {
    match value {
        2 => WifiIfType::Station,
        3 => WifiIfType::Ap,
        6 => WifiIfType::Monitor,
        7 => WifiIfType::MeshPoint,
        8..=10 => WifiIfType::P2p,
        other => WifiIfType::Other(other),
    }
}

/// Accumulator for one `GET_INTERFACE` row's attributes.
#[derive(Default)]
struct IfaceAcc {
    name: Option<String>,
    ifindex: Option<u32>,
    iftype: Option<WifiIfType>,
    mac: Option<[u8; 6]>,
    ssid: Option<String>,
    freq_mhz: Option<u32>,
    width: Option<WifiChannelWidth>,
}

impl IfaceAcc {
    /// Feed one attribute row.
    fn feed(&mut self, ty: u16, val: &[u8]) {
        match ty {
            ATTR_IFNAME => {
                self.name = Some(
                    String::from_utf8_lossy(val)
                        .trim_end_matches('\0')
                        .to_owned(),
                )
            }
            ATTR_IFINDEX => self.ifindex = attr_u32(val),
            ATTR_IFTYPE => self.iftype = val.first().map(|v| iftype_from(*v)),
            ATTR_MAC => self.mac = attr_mac(val),
            ATTR_SSID => self.ssid = Some(String::from_utf8_lossy(val).into_owned()),
            ATTR_WIPHY_FREQ => self.freq_mhz = attr_u32(val),
            ATTR_CHANNEL_WIDTH => {
                self.width = attr_u16(val).and_then(|v| channel_width_from_nl80211(v as u8))
            }
            _ => {}
        }
    }
}

/// Parse one `GET_INTERFACE` reply row into an [`IfaceInfo`]; `None`
/// when the row lacks the identity attributes (dropped, never guessed).
pub fn parse_interface(payload: &[u8]) -> Option<IfaceInfo> {
    let mut acc = IfaceAcc::default();
    for (ty, val) in AttrIter::new(genl_region(payload)) {
        acc.feed(ty, val);
    }
    Some(IfaceInfo {
        name: acc.name?,
        ifindex: acc.ifindex?,
        iftype: acc.iftype.unwrap_or(WifiIfType::Other(0)),
        mac: acc.mac,
        ssid: acc.ssid,
        freq_mhz: acc.freq_mhz,
        width: acc.width,
    })
}

/// The association identity of an [`IfaceInfo`]: present exactly when
/// the driver reported an SSID or a frequency (WIFI_FEASIBILITY §1.1
/// rule 4 — unassociated radios carry neither).
pub fn association_of(info: &IfaceInfo) -> Option<WifiAssociation> {
    let freq_mhz = info.freq_mhz.filter(|f| *f > 0);
    if info.ssid.is_none() && freq_mhz.is_none() {
        return None;
    }
    Some(WifiAssociation {
        ssid: info.ssid.clone(),
        freq_mhz,
        channel: freq_mhz.and_then(channel_from_mhz),
        width: info.width,
    })
}

/// Parse one `GET_STATION` reply row (the AP on a managed interface);
/// `None` when the row carries no recognized station attribute.
pub fn parse_station(payload: &[u8]) -> Option<WifiStationStats> {
    let mut stats = WifiStationStats {
        bssid: None,
        signal_dbm: None,
        signal_avg_dbm: None,
        tx_bitrate_mbps: None,
        rx_bitrate_mbps: None,
        tx_retries: None,
        tx_failed: None,
        beacon_loss: None,
        connected_time_ms: None,
        rx_bytes: None,
        tx_bytes: None,
    };
    let mut seen = false;
    for (ty, val) in AttrIter::new(genl_region(payload)) {
        seen |= feed_station(&mut stats, ty, val);
    }
    seen.then_some(stats)
}

/// Feed one station attribute; `true` when it was recognized.
fn feed_station(stats: &mut WifiStationStats, ty: u16, val: &[u8]) -> bool {
    match ty {
        ATTR_MAC => stats.bssid = attr_mac(val),
        STA_SIGNAL => stats.signal_dbm = attr_s8(val),
        STA_SIGNAL_AVG => stats.signal_avg_dbm = attr_s8(val),
        STA_TX_BITRATE => stats.tx_bitrate_mbps = rate_mbps(val),
        STA_RX_BITRATE => stats.rx_bitrate_mbps = rate_mbps(val),
        STA_TX_RETRIES => stats.tx_retries = attr_u32(val),
        STA_TX_FAILED => stats.tx_failed = attr_u32(val),
        STA_BEACON_LOSS => stats.beacon_loss = attr_u32(val),
        STA_CONNECTED_TIME => stats.connected_time_ms = attr_u64(val),
        STA_RX_BYTES64 => stats.rx_bytes = attr_u64(val),
        STA_TX_BYTES64 => stats.tx_bytes = attr_u64(val),
        _ => return false,
    }
    true
}

/// Parse one `GET_SURVEY` reply row; `None` without a frequency.
pub fn parse_survey(payload: &[u8]) -> Option<WifiSurveyEntry> {
    let mut freq_mhz = None;
    let mut entry = WifiSurveyEntry {
        freq_mhz: 0,
        channel: None,
        noise_dbm: None,
        in_use: false,
        time_ms: None,
        time_busy_ms: None,
        time_ext_busy_ms: None,
        time_rx_ms: None,
        time_tx_ms: None,
        time_scan_ms: None,
    };
    for (ty, val) in AttrIter::new(genl_region(payload)) {
        match ty {
            SURVEY_FREQUENCY => freq_mhz = attr_u32(val),
            SURVEY_NOISE => entry.noise_dbm = attr_s8(val),
            SURVEY_IN_USE => entry.in_use = true,
            SURVEY_TIME => entry.time_ms = attr_u64(val),
            SURVEY_TIME_BUSY => entry.time_busy_ms = attr_u64(val),
            SURVEY_TIME_EXT_BUSY => entry.time_ext_busy_ms = attr_u64(val),
            SURVEY_TIME_RX => entry.time_rx_ms = attr_u64(val),
            SURVEY_TIME_TX => entry.time_tx_ms = attr_u64(val),
            SURVEY_TIME_SCAN => entry.time_scan_ms = attr_u64(val),
            _ => {}
        }
    }
    entry.freq_mhz = freq_mhz?;
    entry.channel = channel_from_mhz(entry.freq_mhz);
    Some(entry)
}

/// Parse one `GET_SCAN` reply row (the nested `ATTR_BSS` wrapper);
/// `None` without a BSS wrapper or a BSSID.
pub fn parse_scan(payload: &[u8]) -> Option<WifiNeighbor> {
    let bss = AttrIter::new(genl_region(payload)).get(ATTR_BSS)?;
    let mut bssid = None;
    let mut freq_mhz = None;
    let mut signal_dbm = None;
    let mut seen_ms_ago = None;
    let mut ies: &[u8] = &[];
    for (ty, val) in AttrIter::new(bss) {
        match ty {
            BSS_BSSID => bssid = attr_mac(val),
            BSS_FREQUENCY => freq_mhz = attr_u32(val),
            BSS_SIGNAL_MBM => signal_dbm = attr_i32(val).map(mbm_to_dbm),
            BSS_SEEN_MS_AGO => seen_ms_ago = attr_u32(val),
            BSS_INFORMATION_ELEMENTS => ies = val,
            _ => {}
        }
    }
    Some(WifiNeighbor {
        bssid: bssid?,
        ssid: ssid_from_ies(ies),
        freq_mhz,
        channel: freq_mhz.and_then(channel_from_mhz),
        signal_dbm,
        seen_ms_ago,
        security: if ies.is_empty() {
            WifiSecurity::Unknown
        } else {
            security_from_ies(ies)
        },
    })
}
