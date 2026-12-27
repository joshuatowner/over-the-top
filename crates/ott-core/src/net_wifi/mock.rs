//! WF1 deterministic mock Wi-Fi sweep (the `b1` persona contract,
//! `net_panel_b1_tabs_wifi_1280x760.png`): one associated `wlan0` on
//! 5 GHz ch 36 (PERSONA-5G, 80 MHz), -52 dBm signal with -54 dBm avg,
//! 1200.9 Mbit/s TX/RX, 1284 retries / 12 failed / 0 beacon loss,
//! 3 h 12 m connected; eight survey channels with the `b1` busy% set;
//! six cached neighbors with the `b1` ledger rows (WPA3 / WPA2 / OPEN);
//! one unblocked Wi-Fi rfkill switch (`rfkill 0/0`). Byte-stable:
//! sampling never advances state (the `MockSocketProvider` precedent).
//!
//! The security classes ride real RSN IEs (tag 48, OUI 00-50-f2 AKM
//! selectors) so WF2's SEC column exercises the production parser, not
//! a mock-only path.

use crate::net_wifi::parse::AKM_OUI;
use crate::net_wifi::types::{
    RfkillEntry, RfkillKind, WifiAssociation, WifiBand, WifiChannel, WifiChannelWidth, WifiIfType,
    WifiNeighbor, WifiRadio, WifiSecurity, WifiSnapshot, WifiStationStats, WifiSurveyEntry,
};
use crate::net_wifi::{WifiProvider, WifiSample};

/// Deterministic [`WifiProvider`] handing out the fixed `b1` persona —
/// tests, `--demo` and the WF2 renders all see the same radio.
#[derive(Debug, Clone, Copy)]
pub struct MockWifiProvider {
    standard: bool,
}

impl MockWifiProvider {
    /// The `b1` persona sweep (the approved mock's numbers).
    pub fn standard() -> Self {
        Self { standard: true }
    }

    /// The container seam: no radios, no switches (the tab hides).
    pub fn empty() -> Self {
        Self { standard: false }
    }
}

impl WifiProvider for MockWifiProvider {
    fn sample(&mut self) -> WifiSample {
        if !self.standard {
            return WifiSample::Data(WifiSnapshot::empty());
        }
        WifiSample::Data(standard_snapshot())
    }
}

/// The persona BSSID (the `b1` ASSOCIATION row).
const BSSID: [u8; 6] = [0x02, 0x00, 0x00, 0xaa, 0xbb, 0xcc];
/// The persona interface index.
const IFINDEX: u32 = 2;

/// Build an 802.11 RSN IE (tag 48) carrying the given AKM selectors.
fn rsn_ie(akms: &[u8]) -> Vec<u8> {
    let mut ie = vec![48];
    let mut body = vec![0x01, 0x00]; // version 1
    body.extend_from_slice(&[0x00, 0x50, 0xf2, 0x04]); // group cipher (CCMP)
    body.extend_from_slice(&[0x01, 0x00]); // 1 pairwise suite
    body.extend_from_slice(&AKM_OUI);
    body.push(2); // PSK pairwise
    body.push(akms.len() as u8);
    body.push(0x00); // 0 AKM suites high byte
    for akm in akms {
        body.extend_from_slice(&AKM_OUI);
        body.push(*akm);
    }
    ie.push(body.len() as u8);
    ie.extend_from_slice(&body);
    ie
}

/// Build an SSID IE (tag 0).
fn ssid_ie(ssid: &str) -> Vec<u8> {
    let mut ie = vec![0, ssid.len() as u8];
    ie.extend_from_slice(ssid.as_bytes());
    ie
}

/// One survey row: `freq` + noise + busy fraction of a 100 s window.
fn survey(freq: u32, noise: i8, busy_pct: u64, in_use: bool) -> WifiSurveyEntry {
    WifiSurveyEntry {
        freq_mhz: freq,
        channel: crate::net_wifi::channel::channel_from_mhz(freq),
        noise_dbm: Some(noise),
        in_use,
        time_ms: Some(100_000),
        time_busy_ms: Some(busy_pct * 1000),
        time_ext_busy_ms: Some(0),
        time_rx_ms: Some(busy_pct * 400),
        time_tx_ms: Some(busy_pct * 100),
        time_scan_ms: Some(0),
    }
}

/// One cached neighbor's persona row: BSSID, SSID, MHz, dBm, seen-age,
/// AKM selectors (empty = open).
type NeighborRow = ([u8; 6], &'static str, u32, i8, u32, &'static [u8]);

/// The `b1` NEIGHBOR ledger rows (signal order = the mock's layout).
const NEIGHBOR_ROWS: &[NeighborRow] = &[
    (BSSID, "PERSONA-5G", 5180, -52, 12_000, &[8]),
    (
        [0x02, 0x00, 0x00, 0x00, 0x00, 0x02],
        "GRID-4F2A",
        5220,
        -67,
        33_000,
        &[8],
    ),
    (
        [0x02, 0x00, 0x00, 0x00, 0x00, 0x03],
        "LAB-24G-07",
        2437,
        -71,
        5_000,
        &[2],
    ),
    (
        [0x02, 0x00, 0x00, 0x00, 0x00, 0x04],
        "OFFICE-GUEST",
        2462,
        -78,
        77_000,
        &[],
    ),
    (
        [0x02, 0x00, 0x00, 0x00, 0x00, 0x05],
        "IOT-HUB-MESH",
        2412,
        -84,
        120_000,
        &[2],
    ),
    (
        [0x02, 0x00, 0x00, 0x00, 0x00, 0x06],
        "MESHLINK-9",
        5785,
        -88,
        42_000,
        &[8],
    ),
];

/// Build one cached neighbor from its persona row (SSID + RSN IEs ride
/// the production security parser).
fn neighbor(row: &NeighborRow) -> WifiNeighbor {
    let (bssid, ssid, freq, dbm, seen_ms, akms) = *row;
    let mut ies = ssid_ie(ssid);
    if !akms.is_empty() {
        ies.extend_from_slice(&rsn_ie(akms));
    }
    WifiNeighbor {
        bssid,
        ssid: Some(ssid.to_owned()),
        freq_mhz: Some(freq),
        channel: crate::net_wifi::channel::channel_from_mhz(freq),
        signal_dbm: Some(dbm),
        seen_ms_ago: Some(seen_ms),
        security: if akms.is_empty() {
            WifiSecurity::Open
        } else {
            crate::net_wifi::parse::security_from_ies(&ies)
        },
    }
}

/// The persona's associated station stats (-52 dBm, 1200.9 Mbit/s,
/// 1284 retries / 12 failed, 3 h 12 m connected).
fn persona_station() -> WifiStationStats {
    WifiStationStats {
        bssid: Some(BSSID),
        signal_dbm: Some(-52),
        signal_avg_dbm: Some(-54),
        tx_bitrate_mbps: Some(1200.9),
        rx_bitrate_mbps: Some(1200.9),
        tx_retries: Some(1284),
        tx_failed: Some(12),
        beacon_loss: Some(0),
        connected_time_ms: Some(11_520_000), // 3 h 12 m
        rx_bytes: Some(1_284_551_424),
        tx_bytes: Some(312_477_696),
    }
}

/// The persona radio: wlan0 associated on PERSONA-5G / 5180 MHz / ch 36
/// / 80 MHz, with the `b1` survey + neighbor lanes.
fn persona_radio() -> WifiRadio {
    WifiRadio {
        name: "wlan0".to_owned(),
        ifindex: IFINDEX,
        iftype: WifiIfType::Station,
        mac: Some([0x02, 0x00, 0x00, 0x00, 0x00, 0x01]),
        association: Some(WifiAssociation {
            ssid: Some("PERSONA-5G".to_owned()),
            freq_mhz: Some(5180),
            channel: Some(WifiChannel {
                number: 36,
                band: WifiBand::Ghz5,
            }),
            width: Some(WifiChannelWidth::Mhz80),
        }),
        station: Some(persona_station()),
        survey: vec![
            survey(5180, -93, 12, true),
            survey(5200, -91, 8, false),
            survey(5220, -95, 23, false),
            survey(5240, -92, 31, false),
            survey(5745, -96, 5, false),
            survey(5765, -94, 3, false),
            survey(5785, -90, 41, false),
            survey(5805, -93, 18, false),
        ],
        neighbors: NEIGHBOR_ROWS.iter().map(neighbor).collect(),
    }
}

/// The `b1` persona sweep (byte-stable).
pub fn standard_snapshot() -> WifiSnapshot {
    WifiSnapshot {
        radios: vec![persona_radio()],
        rfkill: vec![RfkillEntry {
            index: 0,
            kind: RfkillKind::Wifi,
            soft_blocked: false,
            hard_blocked: false,
        }],
    }
}
