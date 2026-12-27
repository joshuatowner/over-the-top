//! WF2 `b1` Wi-Fi tab unit tests: the pure layout (three non-overlapping
//! columns clamping on degenerate rects), the sparkline geometry, the
//! derived SNR / AVG / cache-age / neighbor-order helpers and the persona
//! seam's data contract. Pure data + layout — no host, no GPU.

use std::collections::VecDeque;

use eframe::egui::{Pos2, Rect, Vec2};
use ott_core::net_wifi::{MockWifiProvider, WifiProvider as _, WifiSample, WifiSecurity};

use super::{panels, radar, signal, wifi_layout, WifiTabData, COL_GAP, FOOT_H};

/// The persona sweep (the WF1 mock's byte-stable `b1` frame).
fn persona() -> WifiTabData {
    let sample = MockWifiProvider::standard().sample();
    WifiTabData::from_snapshot(sample, VecDeque::new())
}

// ── Layout ──────────────────────────────────────────────────────────────────

/// The three columns stack inside the body rect (minus the pinned footer
/// band) with [`COL_GAP`] between them; every card stays inside its column.
#[test]
fn wifi_layout_stacks_three_columns() {
    let rect = Rect::from_min_size(Pos2::new(20.0, 100.0), Vec2::new(1240.0, 600.0));
    let l = wifi_layout(rect);
    let body_max_y = rect.max.y - FOOT_H;
    for card in [
        l.assoc,
        l.signal,
        l.rate,
        l.counters,
        l.contract,
        l.radar,
        l.neighbors,
    ] {
        assert!(card.min.x >= rect.min.x && card.max.x <= rect.max.x);
        assert!(card.min.y >= rect.min.y && card.max.y <= body_max_y + 0.01);
    }
    // Column x-bands are disjoint and ordered left → right.
    assert!(l.assoc.max.x <= l.rate.min.x);
    assert!(l.rate.max.x <= l.radar.min.x);
    assert!((l.rate.min.x - l.assoc.max.x - COL_GAP).abs() < 0.01);
    // Per-column stacks are monotonic.
    assert!(l.assoc.max.y <= l.signal.min.y);
    assert!(l.rate.max.y <= l.counters.min.y);
    assert!(l.counters.max.y <= l.contract.min.y);
    assert!(l.radar.max.y <= l.neighbors.min.y);
    // The association caption rule leaves room for the rows.
    assert!(l.assoc.height() > 20.0 + 4.0 * 21.0 - 1.0);
}

/// Degenerate rects clamp instead of inverting (every card stays inside
/// the frame).
#[test]
fn wifi_layout_clamps_degenerate_rects() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 40.0));
    let l = wifi_layout(rect);
    for card in [
        l.assoc,
        l.signal,
        l.rate,
        l.counters,
        l.contract,
        l.radar,
        l.neighbors,
    ] {
        assert!(card.max.y >= card.min.y, "no inverted rect: {card:?}");
        assert!(card.min.x <= rect.max.x && card.max.x <= rect.max.x + 0.01);
    }
}

// ── Sparkline + derived helpers ─────────────────────────────────────────────

/// The SNR grammar: signal minus noise; a missing side is `None`, never a
/// fabricated number.
#[test]
fn snr_is_signal_minus_noise_or_none() {
    assert_eq!(signal::snr_dbm(Some(-52), Some(-93)), Some(41));
    assert_eq!(signal::snr_dbm(Some(-52), None), None);
    assert_eq!(signal::snr_dbm(None, Some(-93)), None);
}

/// The ring mean degrades to `None` on an empty ring (never 0.0).
#[test]
fn history_avg_is_none_when_empty() {
    assert_eq!(signal::history_avg(&VecDeque::new()), None);
    let ring: VecDeque<i8> = [-50, -52, -54].into_iter().collect();
    assert!((signal::history_avg(&ring).unwrap() - (-52.0)).abs() < 1e-9);
}

/// The sparkline range always spans ≥10 dBm and pads both ends.
#[test]
fn spark_range_is_padded_and_widened() {
    let ring: VecDeque<i8> = [-52].into_iter().collect();
    let (lo, hi) = signal::spark_range(&ring);
    assert!(hi - lo >= 10.0, "single sample still plots a band");
    let flat: VecDeque<i8> = [-52; 60].into_iter().collect();
    let (lo, hi) = signal::spark_range(&flat);
    assert!(lo < -52.0 && hi > -52.0, "the flat ring pads both ends");
    let jagged: VecDeque<i8> = (-66..=-52).map(|v| v as i8).collect();
    let (lo, hi) = signal::spark_range(&jagged);
    assert!(lo <= -69.0 && hi >= -49.0);
}

/// The x-axis start label never claims a fake 60 s window.
#[test]
fn start_label_reports_the_true_window() {
    assert_eq!(signal::start_label(60), "60 s");
    assert_eq!(signal::start_label(12), "12 SAMPLES");
}

// ── Radar + ledger helpers ──────────────────────────────────────────────────

/// The cache-age chip rides the oldest entry (conservative staleness).
#[test]
fn cache_age_label_takes_the_oldest_entry() {
    let data = persona();
    let radio = data.radio().expect("persona radio");
    // The oldest persona entry is 120 s old → the 2 m chip.
    assert_eq!(radar::cache_age_label(radio), "CACHE · 2 m");
    let mut cleared = data.clone();
    let WifiSample::Data(snapshot) = &mut cleared.sample else {
        panic!("persona is real data");
    };
    snapshot.radios[0].neighbors = Vec::new();
    assert_eq!(
        radar::cache_age_label(&snapshot.radios[0]),
        "CACHE · UNKNOWN"
    );
}

/// The ledger sorts strongest → weakest with `None` signals last.
#[test]
fn neighbors_sort_strongest_first() {
    let data = persona();
    let radio = data.radio().expect("persona radio");
    let rows = radar::neighbors_sorted(radio);
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].signal_dbm, Some(-52));
    assert_eq!(rows.last().unwrap().signal_dbm, Some(-88));
    let signals: Vec<i8> = rows.iter().filter_map(|n| n.signal_dbm).collect();
    assert!(signals.windows(2).all(|w| w[0] >= w[1]));
}

/// The SEC vocabulary is conservative: no IEs is `—`, never `OPEN`.
#[test]
fn security_label_vocabulary() {
    assert_eq!(panels::security_label(WifiSecurity::Open), "OPEN");
    assert_eq!(panels::security_label(WifiSecurity::Wpa2), "WPA2");
    assert_eq!(panels::security_label(WifiSecurity::Wpa3), "WPA3");
    assert_eq!(panels::security_label(WifiSecurity::Unknown), "—");
}

/// The MAC grammar is lower-case colon pairs.
#[test]
fn mac_format_is_colon_pairs() {
    assert_eq!(
        panels::format_mac(&[0x02, 0, 0, 0xaa, 0xbb, 0xcc]),
        "02:00:00:aa:bb:cc"
    );
}

// ── Data seam ───────────────────────────────────────────────────────────────

/// The persona seam resolves the primary station radio + the Wi-Fi rfkill
/// switch; the empty frame degrades to `None` (the tab's honest lanes).
#[test]
fn tab_data_resolves_radio_and_rfkill() {
    let data = persona();
    let radio = data.radio().expect("persona radio");
    assert_eq!(radio.name, "wlan0");
    assert!(radio.associated());
    assert!(data.rfkill_wlan().is_some());
    let empty = WifiTabData::empty();
    assert!(empty.radio().is_none());
    assert!(empty.rfkill_wlan().is_none());
    let WifiSample::Unavailable { reason } = &empty.sample else {
        panic!("the empty frame is a capability state");
    };
    assert!(!reason.is_empty());
}
