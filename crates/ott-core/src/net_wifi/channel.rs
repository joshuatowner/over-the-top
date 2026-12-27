//! WF1: center-frequency → channel/band math (WIFI_FEASIBILITY §1.2:
//! "frequency MHz → channel + band `2.4 / 5 / 6 GHz`"). Pure integer
//! math over the published 802.11 channel plans — no driver strings,
//! no tables to drift:
//!
//! - 2.4 GHz: ch 1 = 2412 MHz, 5 MHz steps to ch 13 (2472); ch 14 =
//!   2484 MHz (Japan, 802.11b/g legacy only).
//! - 5 GHz: ch = (MHz − 5000) / 5 (ch 36 = 5180 … ch 177 = 5885).
//! - 6 GHz: ch = (MHz − 5950) / 5 (ch 1 = 5955 … ch 233 = 7115).
//!
//! A frequency outside a plan (or off its 5 MHz grid) resolves to
//! `None` — the UI hides the channel row, never invents a number.
//!
//! WF2: the nl80211 width table only feeds the Linux row lane, so off
//! Linux the module carries the platform-module dead-code allowance
//! (the `net_sockets/procfs` precedent) — the band math stays live.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::net_wifi::types::{WifiBand, WifiChannel};

/// 2.4 GHz plan: channel 1 center (MHz).
const GHZ24_CH1_MHZ: u32 = 2412;
/// 2.4 GHz plan: channel 13 center (MHz) — ch 14 (2484) is the Japan
/// outlier handled separately.
const GHZ24_CH13_MHZ: u32 = 2472;
/// The Japan 2.4 GHz channel 14 center (MHz).
const GHZ24_CH14_MHZ: u32 = 2484;
/// 5 GHz plan: channel-number origin (ch 36 = 5180 MHz → −5000/5).
const GHZ5_ORIGIN_MHZ: u32 = 5000;
/// 5 GHz plan: highest channel center (ch 177 = 5885 MHz).
const GHZ5_MAX_MHZ: u32 = 5885;
/// 6 GHz plan: channel-number origin (ch 1 = 5955 MHz → −5950/5).
const GHZ6_ORIGIN_MHZ: u32 = 5950;
/// 6 GHz plan: highest channel center (ch 233 = 7115 MHz).
const GHZ6_MAX_MHZ: u32 = 7115;
/// The 5/6 GHz band split (6 GHz starts at 5925 MHz).
const GHZ6_START_MHZ: u32 = 5925;
/// The 2.4 GHz band ceiling (2400–2500 MHz).
const GHZ24_CEIL_MHZ: u32 = 2500;

/// Resolve the band a center frequency falls in, or `None` outside
/// every published plan (the honest degrade — never a guess).
pub fn band_from_mhz(mhz: u32) -> Option<WifiBand> {
    if (2400..=GHZ24_CEIL_MHZ).contains(&mhz) {
        Some(WifiBand::Ghz2_4)
    } else if (GHZ5_ORIGIN_MHZ..GHZ6_START_MHZ).contains(&mhz) {
        Some(WifiBand::Ghz5)
    } else if (GHZ6_START_MHZ..=GHZ6_MAX_MHZ).contains(&mhz) {
        Some(WifiBand::Ghz6)
    } else {
        None
    }
}

/// Resolve one 2.4 GHz channel number from its center frequency
/// (ch 1–13 on the 5 MHz grid, ch 14 = 2484), or `None`.
fn channel_24(mhz: u32) -> Option<u32> {
    if mhz == GHZ24_CH14_MHZ {
        return Some(14);
    }
    if (GHZ24_CH1_MHZ..=GHZ24_CH13_MHZ).contains(&mhz) && (mhz - GHZ24_CH1_MHZ).is_multiple_of(5) {
        Some((mhz - GHZ24_CH1_MHZ) / 5 + 1)
    } else {
        None
    }
}

/// Resolve one 5 GHz / 6 GHz channel number from its center frequency
/// on the 5 MHz grid, or `None`.
fn channel_wide(mhz: u32, origin: u32, max: u32) -> Option<u32> {
    if (origin..=max).contains(&mhz) && (mhz - origin).is_multiple_of(5) {
        Some((mhz - origin) / 5)
    } else {
        None
    }
}

/// Resolve a center frequency to its 802.11 channel (number + band),
/// or `None` when the frequency is outside every published plan or off
/// its grid (the UI hides the row — never invents a channel).
pub fn channel_from_mhz(mhz: u32) -> Option<WifiChannel> {
    let band = band_from_mhz(mhz)?;
    let number = match band {
        WifiBand::Ghz2_4 => channel_24(mhz)?,
        WifiBand::Ghz5 => channel_wide(mhz, GHZ5_ORIGIN_MHZ, GHZ5_MAX_MHZ)?,
        WifiBand::Ghz6 => channel_wide(mhz, GHZ6_ORIGIN_MHZ, GHZ6_MAX_MHZ)?,
    };
    Some(WifiChannel { number, band })
}

/// Map an `nl80211_chan_width` enum value to a [`WifiChannelWidth`],
/// or `None` for the sub-20 MHz 802.11p widths the hub does not label
/// (and unknown values).
pub fn channel_width_from_nl80211(value: u8) -> Option<crate::net_wifi::types::WifiChannelWidth> {
    use crate::net_wifi::types::WifiChannelWidth;
    match value {
        // NL80211_CHAN_WIDTH_20_NOHT / _20
        0 | 1 => Some(WifiChannelWidth::Mhz20),
        // NL80211_CHAN_WIDTH_40
        2 => Some(WifiChannelWidth::Mhz40),
        // NL80211_CHAN_WIDTH_80
        3 => Some(WifiChannelWidth::Mhz80),
        // NL80211_CHAN_WIDTH_80P80 (treated as 160 upstream) / _160
        4 | 5 => Some(WifiChannelWidth::Mhz160),
        // NL80211_CHAN_WIDTH_320
        13 => Some(WifiChannelWidth::Mhz320),
        // NL80211_CHAN_WIDTH_5 / _10
        6 => Some(WifiChannelWidth::Mhz5),
        7 => Some(WifiChannelWidth::Mhz10),
        _ => None,
    }
}
