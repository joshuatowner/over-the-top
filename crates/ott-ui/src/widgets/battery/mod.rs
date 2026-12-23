//! BA3: the compact battery header — the top readout of the
//! `03_battery_r2` horizon card (`battery_r2_horizon_420x120.png`).
//!
//! Two rectilinear rows inside the panel's 12px inset: an identity strip
//! (state-tinted bolt + `BATTERY / <STATE>`, the `AC ON/OFF` indicator and
//! the live signed `±W` rate hugging the right edge) over the hero row
//! (SoC% hero, `ETA`/`FULL IN` readout, the sharp `CHG`/`DIS`/`LOW` state
//! chip and `HEALTH`). The BA4 horizon sparkline paints below
//! [`HEADER_BAND_H`]; BA5 wires the widget into the var_c layout.
//!
//! Contracts:
//! - **Smoothed, never raw (E06 §3):** the rate and ETA prefer the BA2
//!   history's EWMA / least-squares estimates and fall back to the raw
//!   driver values before the first history samples land.
//! - **Red discipline:** `#c40606` fires *only* on the `LOW` state chip
//!   (`soc < LOW_SOC_PCT` → [`ChipTone::Critical`]) — never on the hero,
//!   the rate or the bolt.
//! - **Hard zero-gap collapse (E06 §4):** a `None` input paints *nothing* —
//!   no frame, no border, no separator, no empty header (the desktop
//!   auto-hide; BA5 reserves 0px for it).
//! - **Hidden rows, never blanks:** every optional read (rate, ETA, AC,
//!   HEALTH) drops its slot when the driver exposes no source.

use eframe::egui::accesskit;
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use ott_core::{BatteryHistory, BatterySnapshot, BatteryState, LOW_SOC_PCT};

use crate::{
    format, theme,
    widgets::{
        detail_shell::{chip_rect, paint_annunciator_chip, ChipTone},
        processes,
    },
};

/// BA4: the stepped 2h discharge-rate horizon sparkline band.
pub mod horizon;

/// Side inset of the header content — the r2 card's 12px inset (the BA4
/// horizon band shares the same inset).
pub(crate) const PAD_X: f32 = 12.0;
/// Identity row centerline (r2: bolt + `BAT0 / DISCHARGING` + `AC OFF` +
/// `DIS -14.2 W`).
const IDENTITY_CY: f32 = 12.0;
/// Hero row centerline (r2: `46%` + `ETA 3h 05m` + `HEALTH 94%`).
const HERO_CY: f32 = 34.0;
/// Vertical band the header occupies; BA4's horizon starts below it.
pub const HEADER_BAND_H: f32 = 46.0;
/// Bolt icon footprint (the r2 bolt path at scale 0.9 ≈ 6.12×10.8).
const BOLT_W: f32 = 6.12;
const BOLT_H: f32 = 10.8;
/// Gap between the bolt and the identity label.
const BOLT_GAP: f32 = 6.0;
/// Gap between the SoC hero and the ETA readout.
const ETA_GAP: f32 = 8.0;
/// Clear gap the state chip keeps from the HEALTH readout / content edge.
const CHIP_GAP: f32 = 8.0;
/// Gap between the live rate and the `AC ON/OFF` indicator.
const AC_GAP: f32 = 10.0;
/// Clear gap the `AC ON/OFF` indicator keeps from the identity label.
const ROW_GAP: f32 = 8.0;

/// One frame's battery inputs for the compact header (BA3): the live BA1
/// snapshot plus the optional BA2 self-recorded history. When the history
/// carries samples the header shows the smoothed rate/ETA (E06 §3); the
/// raw snapshot values are the fallback before the first samples land.
#[derive(Debug, Clone, Copy)]
pub struct BatteryHeader<'a> {
    /// Live aggregated battery snapshot (BA1).
    pub snapshot: &'a BatterySnapshot,
    /// Self-recorded history (BA2); `None` until the first sample lands.
    pub history: Option<&'a BatteryHistory>,
}

impl<'a> BatteryHeader<'a> {
    /// Header input without history (raw driver values only).
    pub fn new(snapshot: &'a BatterySnapshot) -> Self {
        Self {
            snapshot,
            history: None,
        }
    }
}

/// Resolved header layout (measure-then-paint): every anchor the painter
/// consumes, with the narrow-rect drop guards already applied — the painter
/// stays dumb and the layout contract stays unit-testable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderLayout {
    /// `LEFT_CENTER` anchor of the identity label (the bolt sits left).
    pub identity: Pos2,
    /// `RIGHT_CENTER` anchor of the live rate readout (`None` → no source).
    pub rate: Option<Pos2>,
    /// `RIGHT_CENTER` anchor of the `AC ON/OFF` indicator (`None` → hidden
    /// or dropped: no room beside the identity label).
    pub ac: Option<Pos2>,
    /// `LEFT_CENTER` anchor of the SoC hero.
    pub soc: Pos2,
    /// `LEFT_CENTER` anchor of the ETA readout (`None` → dropped: no room).
    pub eta: Option<Pos2>,
    /// Sharp chip rect for the state annunciator (`None` → dropped: no room).
    pub chip: Option<Rect>,
    /// `RIGHT_CENTER` anchor of the HEALTH readout (`None` → no source).
    pub health: Option<Pos2>,
}

/// Identity label: `BATTERY / <STATE>` in HUD caps. The snapshot aggregates
/// every pack (E06 §2) and carries no sysfs supply name, so the honest
/// identity is the system battery, not a single `BAT0`.
pub fn identity_label(snap: &BatterySnapshot) -> String {
    format!("BATTERY / {}", state_word(snap.state))
}

/// `BatteryState` → HUD caps word (identity strip).
fn state_word(state: BatteryState) -> &'static str {
    match state {
        BatteryState::Charging => "CHARGING",
        BatteryState::Discharging => "DISCHARGING",
        BatteryState::Full => "FULL",
        BatteryState::Unknown => "UNKNOWN",
    }
}

/// `AC ON/OFF` indicator (r2 header): on AC while charging or full, off
/// while discharging; `None` when the driver reports no usable state (the
/// slot hides rather than guessing).
pub fn ac_label(snap: &BatterySnapshot) -> Option<&'static str> {
    match snap.state {
        BatteryState::Charging | BatteryState::Full => Some("AC ON"),
        BatteryState::Discharging => Some("AC OFF"),
        BatteryState::Unknown => None,
    }
}

/// Live signed rate readout — `DIS -14.2 W` / `CHG +34.0 W` (the r2
/// convention: negative = discharging, positive = charging, explicit sign).
/// Prefers the EWMA-smoothed history power (E06 §3), falls back to the raw
/// driver value; `None` (slot hidden) when neither source exists.
pub fn rate_readout(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> Option<String> {
    let watts = history
        .and_then(|h| h.smoothed_power_w())
        .or(snap.power_w)?;
    Some(format!("{} {watts:+.1} W", rate_prefix(snap.state, watts)))
}

/// Rate prefix: the charge state when decisive, the sign of the reading as
/// the fallback (a `Full` pack trickling +0.5 W still reads `CHG`).
fn rate_prefix(state: BatteryState, watts: f32) -> &'static str {
    match state {
        BatteryState::Charging => "CHG",
        BatteryState::Discharging => "DIS",
        BatteryState::Full | BatteryState::Unknown => {
            if watts > 0.0 {
                "CHG"
            } else {
                "DIS"
            }
        }
    }
}

/// ETA readout — `ETA 3h 05m` while discharging, `FULL IN 1h 42m` while
/// charging (E06 §6). Prefers the smoothed history estimates (least-squares
/// SoC slope, BA2) over the raw jittery driver `time_to_*` (E06 §3); `None`
/// (slot hidden) at rest, without a source, or for `Full`/`Unknown` state.
pub fn eta_readout(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> Option<String> {
    match snap.state {
        BatteryState::Discharging => {
            let secs = history
                .and_then(|h| h.smoothed_time_to_empty_s())
                .or(snap.time_to_empty_s)?;
            Some(format!("ETA {}", format::format_duration_hm(secs)))
        }
        BatteryState::Charging => {
            let secs = history
                .and_then(|h| h.smoothed_time_to_full_s())
                .or(snap.time_to_full_s)?;
            Some(format!("FULL IN {}", format::format_duration_hm(secs)))
        }
        BatteryState::Full | BatteryState::Unknown => None,
    }
}

/// `HEALTH 94%` readout; `None` (slot hidden) without a design capacity.
pub fn health_readout(snap: &BatterySnapshot) -> Option<String> {
    snap.health_pct.map(|health| format!("HEALTH {health}%"))
}

/// The state annunciator: label + P0.1 tone. `LOW` fires the `#c40606`
/// [`ChipTone::Critical`] strictly below [`LOW_SOC_PCT`] (the r2 low-state
/// contract — `12% LOW -18.5W` renders red) and wins over the charge state;
/// `CHG`/`DIS` are [`ChipTone::Live`], `FULL`/`UNKNOWN` degrade to
/// [`ChipTone::Quiet`].
pub fn state_chip(snap: &BatterySnapshot) -> (String, ChipTone) {
    if snap.soc_pct < LOW_SOC_PCT {
        return ("LOW".to_owned(), ChipTone::Critical);
    }
    match snap.state {
        BatteryState::Charging => ("CHG".to_owned(), ChipTone::Live),
        BatteryState::Discharging => ("DIS".to_owned(), ChipTone::Live),
        BatteryState::Full => ("FULL".to_owned(), ChipTone::Quiet),
        BatteryState::Unknown => ("UNKNOWN".to_owned(), ChipTone::Quiet),
    }
}

/// Bolt ink: white while charging (the r2 white-bolt `CHG` convention), dim
/// otherwise — the bolt never carries red (that stays the chip's job).
pub fn bolt_color(snap: &BatterySnapshot) -> Color32 {
    match snap.state {
        BatteryState::Charging => theme::PRIMARY,
        _ => theme::INK_DIM,
    }
}

/// Resolves the full header layout for `rect`: measured anchors with the
/// M3-style non-overlap guards — the `AC` indicator drops beside a crowded
/// identity label, and the ETA + chip drop cleanly when the hero row runs
/// out of room before the HEALTH readout.
pub fn header_layout(
    ctx: &egui::Context,
    rect: Rect,
    snap: &BatterySnapshot,
    history: Option<&BatteryHistory>,
) -> HeaderLayout {
    // Every anchor is rect-relative: the dashboard panel is not guaranteed
    // to sit at y=0 (BA5's var_c slot lands anywhere on the lattice).
    let left = rect.min.x + PAD_X;
    let right = (rect.max.x - PAD_X).max(left);
    let identity_cy = rect.min.y + IDENTITY_CY;
    let hero_cy = rect.min.y + HERO_CY;

    // Identity row: bolt + label left; the rate hugs the right edge and the
    // AC indicator sits left of it, dropped on collision with the label.
    let identity = identity_label(snap);
    let identity_x = left + BOLT_W + BOLT_GAP;
    let identity_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &identity);
    let rate = rate_readout(snap, history);
    let rate_w = rate
        .as_ref()
        .map(|r| processes::measure(ctx, theme::exo_medium(theme::TAG_SIZE), r))
        .unwrap_or(0.0);
    let rate_anchor = rate.is_some().then(|| Pos2::new(right, identity_cy));
    let ac = ac_label(snap);
    let ac_anchor = match (ac.as_ref(), rate.is_some()) {
        (Some(ac), true) => {
            let ac_w = processes::measure(ctx, theme::exo(theme::CAP_SIZE), ac);
            let ac_right = right - rate_w - AC_GAP;
            (ac_right - ac_w >= identity_x + identity_w + ROW_GAP)
                .then(|| Pos2::new(ac_right, identity_cy))
        }
        _ => None,
    };

    // Hero row: SoC hero left, HEALTH right; ETA + chip fill the middle and
    // drop cleanly when the room runs out.
    let soc = format!("{}%", snap.soc_pct);
    let hero_w = processes::measure(ctx, theme::exo_bold(theme::HERO_SIZE), &soc);
    let health = health_readout(snap);
    let health_w = health
        .as_ref()
        .map(|h| processes::measure(ctx, theme::exo(theme::CAP_SIZE), h))
        .unwrap_or(0.0);
    let health_anchor = health.is_some().then(|| Pos2::new(right, hero_cy));
    let bound = if health.is_some() {
        right - health_w - CHIP_GAP
    } else {
        right
    };

    let eta = eta_readout(snap, history);
    let eta_w = eta
        .as_ref()
        .map(|e| processes::measure(ctx, theme::exo(theme::MICRO_SIZE), e))
        .unwrap_or(0.0);
    let eta_x = left + hero_w + ETA_GAP;
    let eta_anchor = (eta.is_some() && eta_x + eta_w <= bound).then(|| Pos2::new(eta_x, hero_cy));

    let (chip_label, _) = state_chip(snap);
    let chip_size = chip_rect(ctx, Pos2::ZERO, &chip_label, true).size();
    let chip_x = if eta_anchor.is_some() {
        eta_x + eta_w + CHIP_GAP
    } else {
        eta_x
    };
    let chip = (chip_x + chip_size.x <= bound)
        .then(|| Rect::from_min_size(Pos2::new(chip_x, hero_cy - chip_size.y / 2.0), chip_size));

    HeaderLayout {
        identity: Pos2::new(identity_x, identity_cy),
        rate: rate_anchor,
        ac: ac_anchor,
        soc: Pos2::new(left, hero_cy),
        eta: eta_anchor,
        chip,
        health: health_anchor,
    }
}

/// Paints the compact battery header into `rect` (the panel's top
/// [`HEADER_BAND_H`] band; BA4's horizon paints below it). `None` input is
/// the hard zero-gap collapse (E06 §4): not one shape paints.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    input: Option<BatteryHeader<'_>>,
) {
    let Some(input) = input else { return };
    let snap = input.snapshot;
    let layout = header_layout(ctx, rect, snap, input.history);

    // Identity row: state-tinted bolt + `BATTERY / <STATE>`, then the AC
    // indicator and the live ±W rate hugging the right edge.
    paint_bolt(
        painter,
        Pos2::new(rect.min.x + PAD_X, rect.min.y + IDENTITY_CY - BOLT_H / 2.0),
        bolt_color(snap),
    );
    let identity = identity_label(snap);
    label_node(ctx, &identity);
    painter.text(
        layout.identity,
        Align2::LEFT_CENTER,
        &identity,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    if let Some(rate) = rate_readout(snap, input.history) {
        label_node(ctx, &rate);
        if let Some(anchor) = layout.rate {
            painter.text(
                anchor,
                Align2::RIGHT_CENTER,
                &rate,
                theme::exo_medium(theme::TAG_SIZE),
                theme::PRIMARY,
            );
        }
        if let (Some(ac), Some(anchor)) = (ac_label(snap), layout.ac) {
            label_node(ctx, ac);
            painter.text(
                anchor,
                Align2::RIGHT_CENTER,
                ac,
                theme::exo(theme::CAP_SIZE),
                theme::INK_DIM,
            );
        }
    }

    // Hero row: SoC hero, ETA, state chip, HEALTH.
    let soc = format!("{}%", snap.soc_pct);
    label_node(ctx, &soc);
    painter.text(
        layout.soc,
        Align2::LEFT_CENTER,
        &soc,
        theme::exo_bold(theme::HERO_SIZE),
        theme::PRIMARY,
    );
    if let (Some(eta), Some(anchor)) = (eta_readout(snap, input.history), layout.eta) {
        label_node(ctx, &eta);
        painter.text(
            anchor,
            Align2::LEFT_CENTER,
            &eta,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_SUB,
        );
    }
    if let Some(chip) = layout.chip {
        let (label, tone) = state_chip(snap);
        label_node(ctx, &label);
        paint_annunciator_chip(painter, chip, &label, tone, true);
    }
    if let (Some(health), Some(anchor)) = (health_readout(snap), layout.health) {
        label_node(ctx, &health);
        painter.text(
            anchor,
            Align2::RIGHT_CENTER,
            &health,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
}

/// BA5: the full battery card — the header band on top with the BA4 horizon
/// band filling the remainder (the r2 card's 420×120 grammar, chip-demo row
/// excluded — the state chip lives in the header). `None` input is the hard
/// zero-gap collapse (E06 §4): not one shape paints.
pub fn paint_card(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    input: Option<BatteryHeader<'_>>,
) {
    let Some(input) = input else { return };
    let header_h = HEADER_BAND_H.min(rect.height());
    paint(
        ctx,
        painter,
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h)),
        Some(input),
    );
    let horizon_h = rect.height() - header_h;
    if horizon_h > 0.0 {
        horizon::paint(
            ctx,
            painter,
            Rect::from_min_size(
                eframe::egui::pos2(rect.min.x, rect.min.y + header_h),
                Vec2::new(rect.width(), horizon_h),
            ),
            Some(input),
        );
    }
}

/// The r2 bolt path (`M3.2,0 L0,6.8 L2.6,6.8 L1.2,12 L6.8,4.6 L3.8,4.6
/// L6.8,0 Z` at scale 0.9), tessellated up front: `PathShape::convex_polygon`
/// fan-triangulates, so the non-convex bolt is split into five convex
/// triangles — a pentagon fan from the left tip (B→C→F, B→F→G, B→G→A) plus
/// the blade quad (C→D→E, C→E→F); the shared C→F cut is interior.
const BOLT_VERTS: [[f32; 2]; 7] = [
    [2.88, 0.0],  // A — top-left notch
    [0.0, 6.12],  // B — left tip (fan root)
    [2.34, 6.12], // C — inner notch
    [1.08, 10.8], // D — bottom point
    [6.12, 4.14], // E — right inner
    [3.42, 4.14], // F — upper inner notch
    [6.12, 0.0],  // G — top-right
];
/// Triangle index triples into [`BOLT_VERTS`] (A=0 … G=6).
const BOLT_TRIS: [[usize; 3]; 5] = [
    [1, 2, 5], // B C F
    [1, 5, 6], // B F G
    [1, 6, 0], // B G A
    [2, 3, 4], // C D E
    [2, 4, 5], // C E F
];

/// Paints the bolt icon with its top-left at `top_left`.
fn paint_bolt(painter: &egui::Painter, top_left: Pos2, color: Color32) {
    for tri in BOLT_TRIS {
        let pts: Vec<Pos2> = tri
            .iter()
            .map(|&v| top_left + Vec2::new(BOLT_VERTS[v][0], BOLT_VERTS[v][1]))
            .collect();
        painter.add(PathShape::convex_polygon(pts, color, PathStroke::NONE));
    }
}

/// Register a painter-only string as an `accesskit::Role::Label` node (the
/// `net_status`/`framing` grammar: painter text never reaches the widget
/// tree on its own).
pub(crate) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("battery_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

#[cfg(test)]
mod tests;
