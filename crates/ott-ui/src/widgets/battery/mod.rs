//! BA3/U6: the compact battery header — the top readout of the
//! `03_battery_r2` horizon card (`battery_r2_horizon_420x120.png`).
//!
//! The header rail is the shared cut-out tag rule (U6): the same
//! [`framing::paint_tag_rule_at`] grammar as `MEMORY` / `SWAP` / `DISK` /
//! `GPU` / `GLOBAL NET` — the `BATTERY` title with the live status stat
//! ([`rail_stat`]: SoC% · `AC ON/OFF` · signed `±W` rate, honest drops)
//! cut into the hairline at the rect top. The hero row (state-tinted bolt,
//! SoC% hero, signed `±W` wattage, `ETA`/`FULL IN` readout, the sharp
//! `CHG`/`DIS`/`LOW` chip — dropped at `Full` — and `HEALTH`) starts on
//! [`framing::content_top`] below the rail.
//! The BA4 horizon sparkline paints below [`HEADER_BAND_H`]; BA5 wires the
//! widget into the var_c layout.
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
//! - **Hidden rows, never blanks:** every optional read (rate, wattage,
//!   ETA, AC, HEALTH) drops its slot when the driver exposes no source.

use eframe::egui::accesskit;
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use ott_core::{BatteryHistory, BatterySnapshot, BatteryState, LOW_SOC_PCT};

use crate::{
    format, theme,
    widgets::{
        detail_shell::{chip_rect, paint_annunciator_chip, ChipTone},
        framing, processes,
    },
};

/// BA4: the stepped 2h discharge-rate horizon sparkline band.
pub mod horizon;

/// Side inset of the header content — the r2 card's 12px inset (the BA4
/// horizon band shares the same inset).
pub(crate) const PAD_X: f32 = 12.0;
/// U6/T4: the hero row centerline — the shared title-bar rhythm puts the
/// first content row [`framing::TITLE_CONTENT_GAP`] below the tag rule,
/// and the hero row rides 10px further down (its row half-height) so the
/// rail band breathes like every other tagged panel's.
const HERO_CY: f32 = framing::TITLE_CONTENT_GAP + 10.0;
/// Vertical band the header occupies; BA4's horizon starts below it.
pub const HEADER_BAND_H: f32 = 46.0;
/// Bolt icon footprint (the r2 bolt path at scale 0.9 ≈ 6.12×10.8).
const BOLT_W: f32 = 6.12;
const BOLT_H: f32 = 10.8;
/// Gap between the bolt and the SoC hero.
const BOLT_GAP: f32 = 6.0;
/// Gap between adjacent hero-row reads (SoC → wattage, wattage → ETA).
const READ_GAP: f32 = 8.0;
/// Clear gap the state chip keeps from the HEALTH readout / content edge.
const CHIP_GAP: f32 = 8.0;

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
/// stays dumb and the layout contract stays unit-testable. The identity
/// strip lives on the shared tag rule now (U6): the layout carries the
/// hero row only, starting on [`framing::content_top`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderLayout {
    /// Top-left of the state-tinted bolt (the hero row's left edge).
    pub bolt: Pos2,
    /// `LEFT_CENTER` anchor of the SoC hero (the bolt sits left).
    pub soc: Pos2,
    /// `LEFT_CENTER` anchor of the signed wattage readout (`None` → dropped:
    /// no power source or no room).
    pub wattage: Option<Pos2>,
    /// `LEFT_CENTER` anchor of the ETA readout (`None` → dropped: no room).
    pub eta: Option<Pos2>,
    /// Sharp chip rect for the state annunciator (`None` → dropped: no room).
    pub chip: Option<Rect>,
    /// `RIGHT_CENTER` anchor of the HEALTH readout (`None` → no source).
    pub health: Option<Pos2>,
}

/// U6: the tag rule's live stat — the status readout cut into the shared
/// hairline beside the `BATTERY` title: `{soc}% · {AC ON/OFF} · {rate}`,
/// with the honest drop grammar (an unknown state hides the AC indicator,
/// a source-less driver hides the rate; a stat with nothing but the SoC
/// falls back to the state word — `46% · AC OFF · DIS -14.2 W`,
/// `100% · AC ON`, `46% · UNKNOWN`). The framing M3 guard drops the whole
/// stat cleanly on starved rects.
pub fn rail_stat(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> String {
    let mut parts = vec![format!("{}%", snap.soc_pct)];
    if let Some(ac) = ac_label(snap) {
        parts.push(ac.to_owned());
    }
    if let Some(rate) = rate_readout(snap, history) {
        parts.push(rate);
    }
    if parts.len() == 1 {
        parts.push(state_word(snap.state).to_owned());
    }
    parts.join(" · ")
}

/// `BatteryState` → HUD caps word (rail-stat fallback). The snapshot
/// aggregates every pack (E06 §2) and carries no sysfs supply name.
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

/// The resolved power reading (E06 §3): the EWMA-smoothed history power
/// once samples land, the raw driver value as fallback, `None` when neither
/// source exists.
fn resolved_power_w(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> Option<f32> {
    history.and_then(|h| h.smoothed_power_w()).or(snap.power_w)
}

/// Live signed rate readout — `DIS -14.2 W` / `CHG +34.0 W` (the r2
/// convention: negative = discharging, positive = charging, explicit sign).
/// Prefers the EWMA-smoothed history power (E06 §3), falls back to the raw
/// driver value; `None` (slot hidden) when neither source exists.
pub fn rate_readout(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> Option<String> {
    let watts = resolved_power_w(snap, history)?;
    Some(format!("{} {watts:+.1} W", rate_prefix(snap.state, watts)))
}

/// The hero row's overall-wattage readout — bare signed `-14.2 W` /
/// `+34.0 W` (the same EWMA-smoothed resolution as [`rate_readout`], minus
/// the state prefix the hero's chip already carries); `None` (slot hidden)
/// when the driver exposes no power source.
pub fn wattage_readout(snap: &BatterySnapshot, history: Option<&BatteryHistory>) -> Option<String> {
    resolved_power_w(snap, history).map(|watts| format!("{watts:+.1} W"))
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

/// The state annunciator: label + P0.1 tone — or `None`: **`Full` carries
/// no chip** (a full pack at rest tells its story through the rail's `AC ON`
/// and the 100% hero, not a badge). `LOW` fires the `#c40606`
/// [`ChipTone::Critical`] strictly below [`LOW_SOC_PCT`] (the r2 low-state
/// contract — `12% LOW -18.5W` renders red) and wins over the charge state;
/// `CHG`/`DIS` are [`ChipTone::Live`], `UNKNOWN` degrades to
/// [`ChipTone::Quiet`].
pub fn state_chip(snap: &BatterySnapshot) -> Option<(String, ChipTone)> {
    if snap.soc_pct < LOW_SOC_PCT {
        return Some(("LOW".to_owned(), ChipTone::Critical));
    }
    match snap.state {
        BatteryState::Charging => Some(("CHG".to_owned(), ChipTone::Live)),
        BatteryState::Discharging => Some(("DIS".to_owned(), ChipTone::Live)),
        BatteryState::Full => None,
        BatteryState::Unknown => Some(("UNKNOWN".to_owned(), ChipTone::Quiet)),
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
/// M3-style non-overlap guards — the wattage, ETA + chip drop cleanly when
/// the hero row runs out of room before the HEALTH readout. The hero row is
/// the first content row: it starts on the shared [`framing::content_top`]
/// rhythm below the tag rule (U6).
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
    let hero_cy = rect.min.y + HERO_CY;

    // Hero row: bolt + SoC hero left, HEALTH right; the wattage, ETA + chip
    // fill the middle and drop cleanly when the room runs out.
    let soc = format!("{}%", snap.soc_pct);
    let hero_w = processes::measure(ctx, theme::exo_bold(theme::HERO_SIZE), &soc);
    let soc_x = left + BOLT_W + BOLT_GAP;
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

    let watt = wattage_readout(snap, history);
    let watt_w = watt
        .as_ref()
        .map(|w| processes::measure(ctx, theme::exo(theme::MICRO_SIZE), w))
        .unwrap_or(0.0);
    let watt_x = soc_x + hero_w + READ_GAP;
    let watt_anchor =
        (watt.is_some() && watt_x + watt_w <= bound).then(|| Pos2::new(watt_x, hero_cy));

    let eta = eta_readout(snap, history);
    let eta_w = eta
        .as_ref()
        .map(|e| processes::measure(ctx, theme::exo(theme::MICRO_SIZE), e))
        .unwrap_or(0.0);
    let eta_x = if watt_anchor.is_some() {
        watt_x + watt_w + READ_GAP
    } else {
        soc_x + hero_w + READ_GAP
    };
    let eta_anchor = (eta.is_some() && eta_x + eta_w <= bound).then(|| Pos2::new(eta_x, hero_cy));

    let chip = state_chip(snap).and_then(|(chip_label, _)| {
        let chip_size = chip_rect(ctx, Pos2::ZERO, &chip_label, true).size();
        let chip_x = match (eta_anchor, watt_anchor) {
            (Some(_), _) => eta_x + eta_w + CHIP_GAP,
            (None, Some(_)) => watt_x + watt_w + CHIP_GAP,
            (None, None) => eta_x,
        };
        (chip_x + chip_size.x <= bound)
            .then(|| Rect::from_min_size(Pos2::new(chip_x, hero_cy - chip_size.y / 2.0), chip_size))
    });

    HeaderLayout {
        bolt: Pos2::new(left, hero_cy - BOLT_H / 2.0),
        soc: Pos2::new(soc_x, hero_cy),
        wattage: watt_anchor,
        eta: eta_anchor,
        chip,
        health: health_anchor,
    }
}

/// U6: the tag rule's title — the `BATTERY` section identity riding the
/// shared cut-out rail (the stat beside it is [`rail_stat`]).
pub const RAIL_TITLE: &str = "BATTERY";

/// Paints the compact battery header into `rect` (the panel's top
/// [`HEADER_BAND_H`] band; BA4's horizon paints below it): the shared
/// cut-out tag rule at the rect top + the hero row on
/// [`framing::content_top`] below it. `None` input is the hard zero-gap
/// collapse (E06 §4): not one shape paints — the rail included.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    input: Option<BatteryHeader<'_>>,
) {
    let Some(input) = input else { return };
    let snap = input.snapshot;
    let layout = header_layout(ctx, rect, snap, input.history);

    // U6: the header rail IS the shared framing tag rule — the same snap,
    // span math and M3 guard as the `MEMORY` / `DISK` / `GPU` title bars,
    // with the live status stat cut into the hairline. The glyphs straddle
    // the rect top, so callers paint unclipped (panels.rs / the preview).
    framing::paint_top_tag_rule(
        ctx,
        painter,
        rect,
        RAIL_TITLE,
        &rail_stat(snap, input.history),
    );

    // Hero row: state-tinted bolt + SoC hero, wattage, ETA, state chip,
    // HEALTH — the first content row on the shared title-bar rhythm.
    paint_bolt(painter, layout.bolt, bolt_color(snap));
    let soc = format!("{}%", snap.soc_pct);
    label_node(ctx, &soc);
    painter.text(
        layout.soc,
        Align2::LEFT_CENTER,
        &soc,
        theme::exo_bold(theme::HERO_SIZE),
        theme::PRIMARY,
    );
    if let (Some(watt), Some(anchor)) = (wattage_readout(snap, input.history), layout.wattage) {
        label_node(ctx, &watt);
        painter.text(
            anchor,
            Align2::LEFT_CENTER,
            &watt,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_SUB,
        );
    }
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
    if let (Some(chip), Some((label, tone))) = (layout.chip, state_chip(snap)) {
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
