//! WF2 `b1` right column: the CHANNEL RADAR card (per-channel busy% bars
//! from `GET_SURVEY`, `DRIVER-DEPENDENT` chip, never a fake zero) and the
//! NEIGHBOR BSS card (the kernel scan-cache ledger with its `CACHE · <age>`
//! freshness chip + the `TRIGGER LOCKED` chip — OTT never fires an active
//! scan). Signal bars ride a grayscale ramp; `#c40606` never fires here.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::net_wifi::{WifiNeighbor, WifiRadio};

use super::panels::security_label;
use super::{label_node, theme, CAP_H, PAD_X};
use crate::widgets::detail_shell::{chip_rect, paint_annunciator_chip, ChipTone};

/// Channel-radar row pitch.
const RADAR_ROW_H: f32 = 22.0;
/// Neighbor ledger row pitch.
const NEIGHBOR_ROW_H: f32 = 20.0;
/// Grayscale-ramp floor (dBm): anything at or below reads as the dim stop.
const RAMP_FLOOR_DBM: f32 = -90.0;
/// Grayscale-ramp ceiling (dBm): anything at or above reads as full ink.
const RAMP_CEIL_DBM: f32 = -30.0;

/// The card frame: 1px `#444444` rect stroke (the `b1` card grammar).
fn paint_panel(ui: &mut egui::Ui, rect: Rect) {
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        egui::StrokeKind::Inside,
    );
}

/// The caption row: micro-caps title + right-anchored quiet chips + the
/// 1px rule under it. Returns the y of the first content row.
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
        let chip_rect = Rect::from_min_size(
            Pos2::new(x, rect.min.y + CAP_H / 2.0 - 9.0),
            Vec2::new(w, 18.0),
        );
        paint_annunciator_chip(ui.painter(), chip_rect, chip, ChipTone::Quiet, false);
        x -= 8.0;
    }
    ui.painter().hline(
        (rect.min.x + 1.0)..=(rect.max.x - 1.0),
        rect.min.y + CAP_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    rect.min.y + CAP_H
}

/// The cache-age label for the `CACHE · <age>` chip: the oldest entry's
/// age (conservative staleness), compact `s` / `m` / `h` grammar.
pub(super) fn cache_age_label(radio: &WifiRadio) -> String {
    let Some(age_ms) = radio.neighbors.iter().filter_map(|n| n.seen_ms_ago).max() else {
        return "CACHE · UNKNOWN".to_owned();
    };
    let s = age_ms / 1000;
    if s < 60 {
        format!("CACHE · {s} s")
    } else if s < 3_600 {
        format!("CACHE · {} m", s / 60)
    } else {
        format!("CACHE · {} h", s / 3_600)
    }
}

/// The neighbor ledger order: signal strongest → weakest, `None` last
/// (stable within a rank — the sample order).
pub(super) fn neighbors_sorted(radio: &WifiRadio) -> Vec<&WifiNeighbor> {
    let mut rows: Vec<&WifiNeighbor> = radio.neighbors.iter().collect();
    rows.sort_by(|a, b| {
        let ka = a.signal_dbm.map(|s| -(s as i32));
        let kb = b.signal_dbm.map(|s| -(s as i32));
        ka.cmp(&kb)
    });
    rows
}

/// The grayscale ramp ink for one signal (the `b1` signal-ramp rule:
/// weak = dim, strong = bright; the own-BSS row rides full ink).
fn ramp_ink(signal_dbm: Option<i8>, own: bool) -> eframe::egui::Color32 {
    if own {
        return theme::INK_PRIMARY;
    }
    let Some(s) = signal_dbm else {
        return theme::INK_DIM;
    };
    let frac = ((s as f32 - RAMP_FLOOR_DBM) / (RAMP_CEIL_DBM - RAMP_FLOOR_DBM)).clamp(0.0, 1.0);
    crate::widgets::processes::over(theme::BG, 0.25 + 0.75 * frac)
}

/// The CHANNEL RADAR card: one busy% bar per surveyed channel (the
/// in-use channel rides full ink), `DRIVER-DEPENDENT` chip, and the
/// honest `NO SURVEY DATA` degrade when the driver filled nothing.
pub(super) fn paint_radar(ui: &mut egui::Ui, rect: Rect, radio: &WifiRadio) {
    paint_panel(ui, rect);
    let mut y = paint_caption(
        ui,
        rect,
        "CHANNEL RADAR — GET_SURVEY · BUSY %",
        &["DRIVER-DEPENDENT"],
    );
    let rows: Vec<_> = radio
        .survey
        .iter()
        .filter(|e| e.busy_fraction().is_some())
        .collect();
    if rows.is_empty() {
        label_node(ui.ctx(), "NO SURVEY DATA — NEVER A FAKE ZERO");
        ui.painter().text(
            Pos2::new(rect.min.x + PAD_X, y + 10.0),
            Align2::LEFT_CENTER,
            "NO SURVEY DATA — NEVER A FAKE ZERO",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    let num_w = 34.0;
    let label_w = 86.0;
    let bar_x = rect.min.x + PAD_X + num_w;
    let bar_max = (rect.width() - PAD_X * 2.0 - num_w - label_w).max(10.0);
    // QW8b/M4: the ladder absorbs the card's slack — the row pitch
    // stretches (capped at 36px) so a tall card distributes its channels
    // down the sheet instead of stopping above a dead band.
    let pitch = ((rect.max.y - y - 6.0) / rows.len() as f32).clamp(RADAR_ROW_H, 36.0);
    for entry in rows {
        if y + pitch > rect.max.y - 4.0 {
            break;
        }
        let busy = entry.busy_fraction().unwrap_or(0.0);
        let num = entry
            .channel
            .map(|c| c.number.to_string())
            .unwrap_or_else(|| "—".to_owned());
        label_node(ui.ctx(), &num);
        ui.painter().text(
            Pos2::new(rect.min.x + PAD_X, y + pitch / 2.0),
            Align2::LEFT_CENTER,
            &num,
            theme::exo(theme::TAG_SIZE),
            if entry.in_use {
                theme::INK_PRIMARY
            } else {
                theme::INK_SUB
            },
        );
        // The busy bar: in-use rides full ink, the rest the gray ramp.
        let ink = if entry.in_use {
            theme::INK_PRIMARY
        } else {
            crate::widgets::processes::over(theme::BG, 0.55)
        };
        let bar_w = (bar_max * busy as f32).max(1.0);
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(bar_x, y + pitch / 2.0 - 4.0),
                Vec2::new(bar_w, 8.0),
            ),
            theme::RADIUS_SHARP,
            ink,
        );
        let noise = entry
            .noise_dbm
            .map(|n| format!("{} % · {n} dB", (busy * 100.0).round() as u32))
            .unwrap_or_else(|| format!("{} %", (busy * 100.0).round() as u32));
        label_node(ui.ctx(), &noise);
        ui.painter().text(
            Pos2::new(rect.max.x - PAD_X, y + pitch / 2.0),
            Align2::RIGHT_CENTER,
            &noise,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        y += pitch;
    }
}

/// The NEIGHBOR BSS card: the scan-cache ledger (SSID · CH · dBm · SIG ·
/// SEC) with the `CACHE · <age>` + `TRIGGER LOCKED` chips; rows beyond
/// the fit get a `+N MORE` note (the ledger drop grammar).
pub(super) fn paint_neighbors(ui: &mut egui::Ui, rect: Rect, radio: &WifiRadio) {
    paint_panel(ui, rect);
    let cache_chip = cache_age_label(radio);
    let chips = [cache_chip.as_str(), "TRIGGER LOCKED"];
    let y0 = paint_caption(ui, rect, "NEIGHBOR BSS — SCAN CACHE", &chips);
    let rows = neighbors_sorted(radio);
    if rows.is_empty() {
        label_node(ui.ctx(), "SCAN CACHE EMPTY — NEVER A LIVE SWEEP");
        ui.painter().text(
            Pos2::new(rect.min.x + PAD_X, y0 + 10.0),
            Align2::LEFT_CENTER,
            "SCAN CACHE EMPTY — NEVER A LIVE SWEEP",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    // Column heads.
    let own = radio.station.as_ref().and_then(|s| s.bssid);
    let heads = [
        (rect.min.x + PAD_X, "SSID", Align2::LEFT_CENTER),
        (rect.min.x + PAD_X + 150.0, "CH", Align2::LEFT_CENTER),
        (rect.min.x + PAD_X + 190.0, "dBm", Align2::RIGHT_CENTER),
        (rect.max.x - PAD_X - 60.0, "SEC", Align2::RIGHT_CENTER),
    ];
    for (x, label, align) in heads {
        label_node(ui.ctx(), label);
        ui.painter().text(
            Pos2::new(x, y0 + 8.0),
            align,
            label,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    let mut y = y0 + 18.0;
    let fit = ((rect.max.y - y - 4.0) / NEIGHBOR_ROW_H).max(0.0) as usize;
    let (visible, extra) = rows.split_at(fit.min(rows.len()));
    for neighbor in visible {
        let own_row = own.is_some() && own == Some(neighbor.bssid);
        paint_neighbor_row(ui, rect, y, neighbor, own_row);
        y += NEIGHBOR_ROW_H;
    }
    if !extra.is_empty() {
        let note = format!("+{} MORE", extra.len());
        label_node(ui.ctx(), &note);
        ui.painter().text(
            Pos2::new(rect.min.x + PAD_X, rect.max.y - 10.0),
            Align2::LEFT_CENTER,
            &note,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
}

/// One ledger row: SSID · CH · dBm · SIG bar · SEC. The signal bar rides
/// the grayscale ramp (own BSS full ink); the column offsets are the
/// card's fixed ledger grammar.
fn paint_neighbor_row(
    ui: &mut egui::Ui,
    rect: Rect,
    y: f32,
    neighbor: &WifiNeighbor,
    own_row: bool,
) {
    let ctx = ui.ctx();
    let cy = y + NEIGHBOR_ROW_H / 2.0;
    let ssid = neighbor.ssid.as_deref().unwrap_or("HIDDEN");
    label_node(ctx, ssid);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, cy),
        Align2::LEFT_CENTER,
        ssid,
        theme::exo(theme::TAG_SIZE),
        if own_row {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    let ch = neighbor
        .channel
        .map(|c| c.number.to_string())
        .unwrap_or_else(|| "—".to_owned());
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X + 150.0, cy),
        Align2::LEFT_CENTER,
        &ch,
        theme::exo(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    let dbm = neighbor
        .signal_dbm
        .map(|s| s.to_string())
        .unwrap_or_else(|| "—".to_owned());
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X + 190.0, cy),
        Align2::RIGHT_CENTER,
        &dbm,
        theme::exo(theme::TAG_SIZE),
        if own_row {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    // The signal bar: grayscale ramp, own BSS full ink.
    let bar_x = rect.min.x + PAD_X + 200.0;
    let bar_max = (rect.width() - 2.0 * PAD_X - 200.0 - 60.0).max(10.0);
    let bar_w = match neighbor.signal_dbm {
        Some(s) => {
            let frac =
                ((s as f32 - RAMP_FLOOR_DBM) / (RAMP_CEIL_DBM - RAMP_FLOOR_DBM)).clamp(0.0, 1.0);
            (bar_max * frac).max(2.0)
        }
        None => 2.0,
    };
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(bar_x, cy - 3.0), Vec2::new(bar_w, 6.0)),
        theme::RADIUS_SHARP,
        ramp_ink(neighbor.signal_dbm, own_row),
    );
    let sec = security_label(neighbor.security);
    ui.painter().text(
        Pos2::new(rect.max.x - PAD_X, cy),
        Align2::RIGHT_CENTER,
        sec,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}
