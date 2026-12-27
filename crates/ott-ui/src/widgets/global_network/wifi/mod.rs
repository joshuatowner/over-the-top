//! WF2: the approved `b1` Wi-Fi tab body (`net_panel_b1_tabs_wifi_1280x760`)
//! — the radio's own state over the WF1 [`ott_core::net_wifi`] sweep:
//! association + signal sparkline (left), link rate + frame counters +
//! unit/degrade contract (middle), channel busy% radar + cached neighbor
//! BSS ledger (right).
//!
//! Contract (the `b1` sheet's honesty grammar + SYNTHESIS §4/§5):
//!
//! - **True dBm / Mbps / cumulative counters:** every number is a real
//!   collector reading; a field the driver did not report is **hidden**,
//!   never a zero, never a placeholder (WIFI_FEASIBILITY §0 iron rule 1).
//! - **Survey honesty:** the radar renders only rows whose driver filled
//!   `TIME_BUSY`/`TIME`; an absent survey lane is `NO SURVEY DATA` — never
//!   a fake zero, and the caption carries the `DRIVER-DEPENDENT` chip.
//! - **Scan cache only:** the neighbor ledger reads the kernel's scan
//!   cache and carries its age (`CACHE · <age>` chip); `TRIGGER_SCAN`
//!   needs `CAP_NET_ADMIN` and is never sent — `TRIGGER LOCKED` chip.
//! - **rfkill is display-only:** blocked radios dim the chip, never red.
//! - **Monochrome discipline:** `#c40606` never fires in this lane.
//! - **Auto-hide is the hub's job** (SYNTHESIS §4): this body only renders
//!   when the radio sweep confirmed an 802.11 interface; an `Unavailable`
//!   sweep degrades to a single dim capability note, never a fake frame.

use std::collections::VecDeque;

use eframe::egui::{self, Align2, Pos2, Rect, Vec2};
use ott_core::net_wifi::{RfkillEntry, RfkillKind, WifiRadio, WifiSample};

use super::label_node;
use crate::theme;

mod panels;
mod radar;
mod signal;
#[cfg(test)]
mod tests;

/// The pinned footer note band height (the DIAG/PORTS sibling grammar).
pub const FOOT_H: f32 = 20.0;
/// Column gap between the three `b1` columns.
pub const COL_GAP: f32 = 12.0;
/// Panel gap inside a column.
pub const PANEL_GAP: f32 = 12.0;
/// Text inset inside a panel.
pub const PAD_X: f32 = 12.0;
/// Caption-row height inside a panel.
pub const CAP_H: f32 = 20.0;

/// The `WI-FI` tab's per-frame inputs: the latest honest sweep + the
/// app-fed 60-sample signal ring (oldest → newest). The app layer drives
/// [`ott_core::net_wifi::WifiProvider`] at ~1 Hz while the shell is open;
/// the v3 preview seeds the deterministic `b1` persona.
#[derive(Debug, Clone)]
pub struct WifiTabData {
    /// The latest sweep outcome (real data or the capability state).
    pub sample: WifiSample,
    /// The signal dBm history ring (the sparkline's 60 s window).
    pub signal_history: VecDeque<i8>,
}

impl WifiTabData {
    /// The honest pre-first-sample frame: a capability state, never a fake.
    pub fn empty() -> Self {
        Self {
            sample: WifiSample::Unavailable {
                reason: "WI-FI SWEEP NOT RUN YET".to_owned(),
            },
            signal_history: VecDeque::new(),
        }
    }

    /// Build from a committed sweep + its history ring.
    pub fn from_snapshot(sample: WifiSample, signal_history: VecDeque<i8>) -> Self {
        Self {
            sample,
            signal_history,
        }
    }

    /// The radio this tab describes: the primary associated station when
    /// there is one, else the first enumerated radio (an unassociated
    /// radio still earns the association/rfkill/scan-cache rows — its
    /// station-dependent rows hide per-field).
    pub fn radio(&self) -> Option<&WifiRadio> {
        let WifiSample::Data(snapshot) = &self.sample else {
            return None;
        };
        snapshot
            .primary_station()
            .or_else(|| snapshot.radios.first())
    }

    /// The Wi-Fi rfkill switch (the `RADIO UP/BLOCKED` chip input).
    pub fn rfkill_wlan(&self) -> Option<&RfkillEntry> {
        let WifiSample::Data(snapshot) = &self.sample else {
            return None;
        };
        snapshot.rfkill.iter().find(|e| e.kind == RfkillKind::Wifi)
    }
}

/// The resolved three-column `b1` layout for one body rect (measure-free:
/// fixed panel heads, slack to the growing panel of each column).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WifiLayout {
    /// Left column: ASSOCIATION card (fixed head) + SIGNAL card (slack).
    pub assoc: Rect,
    pub signal: Rect,
    /// Middle column: LINK RATE + FRAME COUNTERS (fixed heads) + the
    /// UNIT & DEGRADE CONTRACT card (slack).
    pub rate: Rect,
    pub counters: Rect,
    pub contract: Rect,
    /// Right column: CHANNEL RADAR (majority head) + NEIGHBOR BSS (slack).
    pub radar: Rect,
    pub neighbors: Rect,
}

/// Pure `b1` layout: three equal columns over `rect` (minus the pinned
/// footer band), each column stacking its cards with [`PANEL_GAP`];
/// degenerate rects clamp instead of inverting.
pub fn wifi_layout(rect: Rect) -> WifiLayout {
    let body = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - FOOT_H));
    let col_w = ((body.width() - 2.0 * COL_GAP) / 3.0).max(0.0);
    let col = |i: u32| {
        Rect::from_min_size(
            Pos2::new(body.min.x + i as f32 * (col_w + COL_GAP), body.min.y),
            Vec2::new(col_w, body.height()),
        )
    };
    let left = col(0);
    let mid = col(1);
    let right = col(2);
    let split = |col: Rect, head: f32| {
        let head_h = head.min((col.height() - PANEL_GAP).max(0.0));
        let top = Rect::from_min_size(col.min, Vec2::new(col.width(), head_h));
        let bottom = Rect::from_min_size(
            Pos2::new(col.min.x, (top.max.y + PANEL_GAP).min(col.max.y)),
            Vec2::new(col.width(), (col.max.y - top.max.y - PANEL_GAP).max(0.0)),
        );
        (top, bottom)
    };
    let (assoc, signal) = split(left, 196.0);
    // The middle column's three cards: two fixed heads + slack contract.
    let mid_room = (mid.height() - 2.0 * PANEL_GAP).max(0.0);
    let rate_h = (132.0f32).min(mid_room);
    let counters_h = (168.0f32).min((mid_room - rate_h - PANEL_GAP).max(0.0));
    let rate = Rect::from_min_size(mid.min, Vec2::new(mid.width(), rate_h));
    let counters = Rect::from_min_size(
        Pos2::new(mid.min.x, rate.max.y + PANEL_GAP),
        Vec2::new(mid.width(), counters_h),
    );
    let contract = Rect::from_min_size(
        Pos2::new(mid.min.x, (counters.max.y + PANEL_GAP).min(mid.max.y)),
        Vec2::new(
            mid.width(),
            (mid.max.y - counters.max.y - PANEL_GAP).max(0.0),
        ),
    );
    let radar_h = (right.height() * 0.52).min((right.height() - PANEL_GAP).max(0.0));
    let (radar, neighbors) = split(right, radar_h);
    WifiLayout {
        assoc,
        signal,
        rate,
        counters,
        contract,
        radar,
        neighbors,
    }
}

/// Renders the `b1` Wi-Fi tab body into `rect`. An `Unavailable` sweep
/// degrades to one dim centered capability note (never a fake frame); a
/// `Data` sweep with zero radios notes the empty lane honestly.
pub fn render_wifi_tab(ui: &mut egui::Ui, rect: Rect, data: &WifiTabData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    match &data.sample {
        WifiSample::Unavailable { reason } => paint_unavailable(ui, rect, reason),
        WifiSample::Data(_) => {
            let Some(radio) = data.radio() else {
                paint_lane_note(ui, rect, "NO 802.11 RADIO IN SWEEP — NOTHING TO REPORT");
                return;
            };
            let layout = wifi_layout(rect);
            panels::paint_association(ui, layout.assoc, radio, data.rfkill_wlan());
            signal::paint_signal(ui, layout.signal, radio, &data.signal_history);
            panels::paint_link_rate(ui, layout.rate, radio);
            panels::paint_frame_counters(ui, layout.counters, radio);
            panels::paint_contract(ui, layout.contract);
            radar::paint_radar(ui, layout.radar, radio);
            radar::paint_neighbors(ui, layout.neighbors, radio);
            paint_footnote(ui, rect);
        }
    }
}

/// The capability-state degrade: one dim centered note carrying the
/// provider's honest reason — never fabricated radios or zeros.
fn paint_unavailable(ui: &mut egui::Ui, rect: Rect, reason: &str) {
    let note = format!("WI-FI LANE UNAVAILABLE · {reason}");
    label_node(ui.ctx(), &note);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        &note,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// A single dim centered lane note (the honest empty-lane degrade).
pub(super) fn paint_lane_note(ui: &mut egui::Ui, rect: Rect, note: &str) {
    label_node(ui.ctx(), note);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        note,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// The pinned footer band: the tab's honesty contract in one dim line
/// (the DIAG/PORTS sibling grammar).
fn paint_footnote(ui: &mut egui::Ui, rect: Rect) {
    let note = "TRUE dBm THROUGHOUT · SCAN LANE = KERNEL CACHE ONLY — TRIGGER LOCKED (CAP_NET_ADMIN) · rfkill = DISPLAY-ONLY · NO #c40606 IN THIS LANE";
    label_node(ui.ctx(), note);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, rect.max.y - FOOT_H / 2.0),
        Align2::LEFT_CENTER,
        note,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}
