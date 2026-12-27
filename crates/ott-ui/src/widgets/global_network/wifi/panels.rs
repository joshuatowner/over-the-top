//! WF2 `b1` text-panel grammar: the ASSOCIATION / LINK RATE / FRAME
//! COUNTERS / UNIT & DEGRADE CONTRACT cards — caption rule + right-anchored
//! chips + label-left / value-right rows with hairline separators, plus the
//! shared formatting helpers (MAC, security class, channel run).

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::net_wifi::{RfkillEntry, WifiRadio, WifiSecurity};

use super::{label_node, theme, CAP_H, PAD_X};
use crate::format;
use crate::widgets::detail_shell::{chip_rect, paint_annunciator_chip, ChipTone};

/// Row pitch inside a panel's row stack.
pub(super) const ROW_H: f32 = 21.0;

/// The panel frame: 1px `#444444` rect stroke (the `b1` card grammar).
fn paint_panel(ui: &mut egui::Ui, rect: Rect) {
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        egui::StrokeKind::Inside,
    );
}

/// The caption row: micro-caps title + an optional right-anchored quiet
/// chip + the 1px rule under it. Returns the y of the first content row.
fn paint_caption(ui: &mut egui::Ui, rect: Rect, title: &str, chips: &[&str]) -> f32 {
    let ctx = ui.ctx();
    label_node(ctx, title);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, rect.min.y + CAP_H / 2.0),
        Align2::LEFT_CENTER,
        title,
        theme::exo(theme::CAP_SIZE),
        theme::INK_SUB,
    );
    let mut x = rect.max.x - PAD_X;
    for chip in chips.iter().rev() {
        let w = chip_rect(ctx, Pos2::ZERO, chip, false).width();
        x -= w;
        let rect = Rect::from_min_size(
            Pos2::new(x, rect.min.y + CAP_H / 2.0 - 9.0),
            Vec2::new(w, 18.0),
        );
        paint_annunciator_chip(ui.painter(), rect, chip, ChipTone::Quiet, false);
        x -= 8.0;
    }
    ui.painter().hline(
        (rect.min.x + 1.0)..=(rect.max.x - 1.0),
        rect.min.y + CAP_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    rect.min.y + CAP_H
}

/// One label-left / value-right row with a hairline under it: the `b1`
/// key-value grammar. The value ink dims when the reading is a degrade
/// state rather than live data.
#[allow(clippy::too_many_arguments)]
fn paint_row(ui: &mut egui::Ui, rect: Rect, y: f32, label: &str, value: &str, live: bool) {
    let ctx = ui.ctx();
    label_node(ctx, label);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, y + ROW_H / 2.0),
        Align2::LEFT_CENTER,
        label,
        theme::exo(theme::CAP_SIZE),
        theme::INK_SUB,
    );
    label_node(ctx, value);
    ui.painter().text(
        Pos2::new(rect.max.x - PAD_X, y + ROW_H / 2.0),
        Align2::RIGHT_CENTER,
        value,
        theme::exo(theme::TAG_SIZE),
        if live {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    ui.painter().hline(
        (rect.min.x + PAD_X)..=(rect.max.x - PAD_X),
        y + ROW_H,
        Stroke::new(1.0, theme::GUIDE_TERTIARY),
    );
}

/// `02:00:00:aa:bb:cc` — the ledger MAC grammar.
pub(super) fn format_mac(mac: &[u8; 6]) -> String {
    mac.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// The SEC column vocabulary (conservative classes, never a fake OPEN).
pub(super) fn security_label(sec: WifiSecurity) -> &'static str {
    match sec {
        WifiSecurity::Open => "OPEN",
        WifiSecurity::Wpa => "WPA",
        WifiSecurity::Wpa2 => "WPA2",
        WifiSecurity::Wpa3 => "WPA3",
        WifiSecurity::Wpa2Wpa3 => "WPA2/3",
        WifiSecurity::RsnOther => "RSN",
        WifiSecurity::Unknown => "—",
    }
}

/// The CHANNEL row run: `36 · 5180 MHz · 80 MHz` (each part hidden when
/// the driver reported none; the whole row hides when nothing is known).
fn channel_run(radio: &WifiRadio) -> Option<String> {
    let assoc = radio.association.as_ref()?;
    let mut parts = Vec::new();
    if let Some(ch) = assoc.channel {
        parts.push(ch.number.to_string());
    }
    if let Some(mhz) = assoc.freq_mhz {
        parts.push(format!("{mhz} MHz"));
    }
    if let Some(width) = assoc.width {
        parts.push(format!("{} MHz", width.mhz()));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The rfkill chip label (display-only; a blocked radio dims, never red).
fn rfkill_chip(rfkill: Option<&RfkillEntry>) -> String {
    match rfkill {
        Some(e) if e.soft_blocked || e.hard_blocked => {
            format!(
                "RADIO BLOCKED · rfkill {}/{}/{}",
                e.index,
                u8::from(e.soft_blocked),
                u8::from(e.hard_blocked)
            )
        }
        Some(e) => format!(
            "RADIO UP · rfkill {}/{}/{}",
            e.index,
            u8::from(e.soft_blocked),
            u8::from(e.hard_blocked)
        ),
        None => "rfkill = NO SWITCH".to_owned(),
    }
}

/// The ASSOCIATION card: `GET_INTERFACE`/`GET_STATION` identity rows +
/// the `RADIO UP/BLOCKED` rfkill chip.
pub(super) fn paint_association(
    ui: &mut egui::Ui,
    rect: Rect,
    radio: &WifiRadio,
    rfkill: Option<&RfkillEntry>,
) {
    paint_panel(ui, rect);
    let mut y = paint_caption(
        ui,
        rect,
        "ASSOCIATION — nl80211 GET_INTERFACE / GET_STATION",
        &[],
    );
    let assoc = radio.association.as_ref();
    let ssid = assoc.and_then(|a| a.ssid.as_deref()).unwrap_or("HIDDEN");
    paint_row(ui, rect, y, "SSID", ssid, radio.associated());
    y += ROW_H;
    if y + ROW_H < rect.max.y {
        let bssid = radio
            .station
            .as_ref()
            .and_then(|s| s.bssid)
            .map(|b| format_mac(&b))
            .unwrap_or_else(|| "—".to_owned());
        paint_row(ui, rect, y, "BSSID", &bssid, radio.station.is_some());
        y += ROW_H;
    }
    if y + ROW_H < rect.max.y {
        if let Some(run) = channel_run(radio) {
            paint_row(ui, rect, y, "CHANNEL", &run, true);
            y += ROW_H;
        }
    }
    if y + ROW_H < rect.max.y {
        let state = if radio.associated() {
            format!("ASSOCIATED · {}", radio.name)
        } else {
            format!("NOT ASSOCIATED · {}", radio.name)
        };
        paint_row(ui, rect, y, "STATE", &state, radio.associated());
    }
    let chip = rfkill_chip(rfkill);
    let w = chip_rect(ui.ctx(), Pos2::ZERO, &chip, false).width();
    let chip_rect = Rect::from_min_size(
        Pos2::new(
            rect.max.x - PAD_X - w,
            (rect.max.y - 19.0).max(rect.min.y + CAP_H + 2.0),
        ),
        Vec2::new(w, 18.0),
    );
    paint_annunciator_chip(ui.painter(), chip_rect, &chip, ChipTone::Quiet, false);
}

/// The LINK RATE card: the current unicast TX/RX rates (nested attr);
/// `None` → the dim `NO READING` row (never `0 Mbit/s`).
pub(super) fn paint_link_rate(ui: &mut egui::Ui, rect: Rect, radio: &WifiRadio) {
    paint_panel(ui, rect);
    let mut y = paint_caption(ui, rect, "LINK RATE — CURRENT UNICAST (NESTED ATTR)", &[]);
    let stats = radio.station.as_ref();
    let rows: [(&str, Option<f64>); 2] = [
        ("RX", stats.and_then(|s| s.rx_bitrate_mbps)),
        ("TX", stats.and_then(|s| s.tx_bitrate_mbps)),
    ];
    for (label, mbps) in rows {
        if y + ROW_H >= rect.max.y {
            break;
        }
        match mbps {
            Some(mbps) => paint_row(ui, rect, y, label, &format!("{:.1} Mbit/s", mbps), true),
            None => paint_row(ui, rect, y, label, "NO READING", false),
        }
        y += ROW_H;
    }
}

/// The FRAME COUNTERS card: the cumulative `STA_INFO` counters + the
/// `SINCE CONNECT` chip (the u32-cumulative caveat).
pub(super) fn paint_frame_counters(ui: &mut egui::Ui, rect: Rect, radio: &WifiRadio) {
    paint_panel(ui, rect);
    let mut y = paint_caption(ui, rect, "FRAME COUNTERS — STA_INFO (CUMULATIVE)", &[]);
    let stats = radio.station.as_ref();
    let rows: [(&str, Option<String>); 4] = [
        (
            "TX_RETRIES",
            stats
                .and_then(|s| s.tx_retries)
                .map(|v| format::format_thousands(u64::from(v))),
        ),
        (
            "TX_FAILED",
            stats
                .and_then(|s| s.tx_failed)
                .map(|v| format::format_thousands(u64::from(v))),
        ),
        (
            "BEACON_LOSS",
            stats
                .and_then(|s| s.beacon_loss)
                .map(|v| format::format_thousands(u64::from(v))),
        ),
        (
            "CONNECTED_TIME",
            stats
                .and_then(|s| s.connected_time_ms)
                .map(|ms| format::format_duration_hm((ms / 1000) as u32)),
        ),
    ];
    for (label, value) in rows {
        if y + ROW_H >= rect.max.y {
            break;
        }
        match value {
            Some(value) => paint_row(ui, rect, y, label, &value, true),
            None => paint_row(ui, rect, y, label, "NO READING", false),
        }
        y += ROW_H;
    }
    let chip = "SINCE CONNECT · u32 CUMULATIVE";
    let w = chip_rect(ui.ctx(), Pos2::ZERO, chip, false).width();
    let chip_rect = Rect::from_min_size(
        Pos2::new(
            rect.max.x - PAD_X - w,
            (rect.max.y - 19.0).max(rect.min.y + CAP_H + 2.0),
        ),
        Vec2::new(w, 18.0),
    );
    paint_annunciator_chip(ui.painter(), chip_rect, chip, ChipTone::Quiet, false);
}

/// The UNIT & DEGRADE CONTRACT card: the lane's honesty contract (the
/// `b1` sheet's static notes) + the three discipline chips.
pub(super) fn paint_contract(ui: &mut egui::Ui, rect: Rect) {
    paint_panel(ui, rect);
    let y0 = paint_caption(ui, rect, "UNIT & DEGRADE CONTRACT", &[]);
    let notes = [
        "LINUX: dBm + SURVEY + SCAN CACHE = UNPRIV READS",
        "WIN11 24H2+: SCAN NEEDS LOCATION CONSENT — NEVER PROMPTED IN BACKGROUND",
        "macOS: CACHE + EXPLICIT CLICK-TO-SCAN (BLOCKING)",
        "NO SURVEY DATA ≠ 0 · NO RETRIES ROW WHERE THE DRIVER IS SILENT",
    ];
    let chips = [
        "rfkill = DISPLAY-ONLY (WRITE = ROOT)",
        "RADIO BLOCKED = DIM CHIP, NEVER RED (NPT RULE 5)",
        "SIGNAL RAMP = GRAYSCALE · #c40606 UNUSED IN THIS LANE",
    ];
    let chip_band_h = 3.0 * 20.0 + 4.0;
    let mut y = y0 + 6.0;
    for note in notes {
        if y + 12.0 > rect.max.y - chip_band_h {
            break;
        }
        label_node(ui.ctx(), note);
        ui.painter().text(
            Pos2::new(rect.min.x + PAD_X, y),
            Align2::LEFT_CENTER,
            note,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        y += 14.0;
    }
    let mut cy = rect.max.y - chip_band_h;
    for chip in chips {
        let w = chip_rect(ui.ctx(), Pos2::ZERO, chip, false).width();
        let rect = Rect::from_min_size(Pos2::new(rect.min.x + PAD_X, cy), Vec2::new(w, 18.0));
        paint_annunciator_chip(ui.painter(), rect, chip, ChipTone::Quiet, false);
        cy += 20.0;
    }
}
