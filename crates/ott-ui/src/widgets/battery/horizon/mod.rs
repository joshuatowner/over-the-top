//! BA4: the stepped 2h discharge-rate horizon sparkline — the data band
//! below BA3's compact header in the `03_battery_r2` horizon card
//! (`battery_r2_horizon_420x120.png`).
//!
//! Grammar (rectilinear, straight from the r2 reference):
//! - **Stepped rate trace, one ink ramp (BAT-3):** every history bin paints
//!   one filled step — `#4D4D4D` fill with a `#9A9A9A` top edge — whether
//!   the sample charged or discharged (the plug ticks carry the direction
//!   story; the state chip carries the state). No solid-white blocks and no
//!   red slabs in the history (BAT-1/BAT-2: the measurement never outshines
//!   itself).
//! - **Plug ticks:** every BA2 plug/unplug transition gets a dashed
//!   `#5C5C5C` drop line headed by a white ▲ (plugged in) or dim ▼
//!   (unplugged).
//! - **Projected empty:** while discharging with an ETA source, a dashed
//!   `#5C5C5C` rule + arrow + `EMPTY IN <hm>` label over a sharp BG
//!   knockout window (FI1: the label stays legible where a full-height
//!   charge step reaches the marker zone). The marker turns `#c40606` —
//!   rule, arrow and label — only while the pack sits below
//!   [`LOW_SOC_PCT`]: the projected-empty countdown is then the band's one
//!   active critical indicator (BAT-1: history stays monochrome).
//! - **Axis:** `-2H` / `NOW` micro-caps one size step up (BAT-4) under a
//!   `#333333` baseline.
//! - **Rest grammar (QW2b/QW8b):** a `Full` pack at rest (or a driver exposing no
//!   power source) carries no measurable rate, and the empty ring carries
//!   none yet — the band then paints the solid rest floor step over the
//!   retained coverage with an honest `AT REST` caption (coverage-suffixed
//!   while short) plus the flat SoC charge trace at the current level (100% ⇒
//!   band top), or the dashed unmeasured rule + `AWAITING SAMPLES` before
//!   the first sample lands. Never a blank void (`rest.rs`).
//!
//! Contracts:
//! - **Fixed 2h window:** x maps `[last_ts − HISTORY_WINDOW_S, last_ts]`
//!   linearly into one-pixel columns; history shorter than the window hugs
//!   the right edge (honest emptiness on the left, never stretched steps).
//! - **Binned, never per-sample:** the ring holds up to
//!   [`ott_core::HISTORY_MAX_SAMPLES`] samples; the band bins them to at
//!   most one step per pixel column (peak `|W|` wins), so a paint is
//!   O(window) and a 4 096-sample ring never overdraws a 420px card.
//! - **Hard zero-gap collapse (E06 §4):** a `None` input paints nothing;
//!   an empty history paints only the baseline + axis chrome.
//! - **Red discipline:** `#c40606` fires only on the projected-empty marker
//!   while the pack sits below [`LOW_SOC_PCT`] — ticks, marker, axis and
//!   step edges stay monochrome everywhere else (the header's LOW chip owns
//!   the rest of the low-state red).

use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Align2, Pos2, Rect, Stroke};
use ott_core::{
    BatteryHistory, BatteryHistorySample, BatteryState, PlugEvent, HISTORY_WINDOW_S, LOW_SOC_PCT,
};

use crate::{
    format, theme,
    widgets::{
        battery::{label_node, BatteryHeader, PAD_X},
        processes,
    },
};

/// QW2b: the rest-state grammar (floor rule + honest caption) for the
/// no-measurable-rate states — split out to keep this module reviewable.
mod rest;

pub use rest::RestMark;

/// Vertical band the horizon occupies below the header (BA5 panel math):
/// the r2 card's 120 − 46px header − 16px chip-demo row = 58.
pub const HORIZON_BAND_H: f32 = 58.0;
/// Axis label row (`-2H` / `NOW`) below the baseline — one size step up
/// from the 8px cap tier (BAT-4), so the 10px micro-caps breathe.
const AXIS_ROW_H: f32 = 14.0;
/// Marker row (▲/▼ heads) above the chart.
const MARK_ROW_H: f32 = 6.0;
/// Breathing gap between the marker row and the tallest step.
const DATA_PAD_TOP: f32 = 4.0;
/// Projected-empty rule drop below the band top (r2: rule y 65 − band 46).
const MARKER_RULE_DROP: f32 = 19.0;
/// Label rise above the projected-empty rule.
const MARKER_LABEL_RISE: f32 = 7.0;
/// Vertical tick dash pattern (r2 `2,2`).
const TICK_DASH_ON: f32 = 2.0;
const TICK_DASH_OFF: f32 = 2.0;
/// Projected-empty rule dash pattern (r2 `3,2`).
const RULE_DASH_ON: f32 = 3.0;
const RULE_DASH_OFF: f32 = 2.0;
/// Projected-empty rule length (r2: 306 → 396).
const MARK_RULE_LEN: f32 = 90.0;
/// Clear gap between the rule end and the arrow base.
const RULE_ARROW_GAP: f32 = 4.0;
/// Arrow length and head half-width (r2: 400 → 406, ±3.5).
const ARROW_LEN: f32 = 6.0;
const ARROW_HEAD_HALF: f32 = 3.5;
/// Plug-tick triangle footprint (r2: 6px wide, 5px tall).
const TICK_TRI_HALF_W: f32 = 3.0;
const TICK_TRI_H: f32 = 5.0;
/// Tick head drop below the band top; the dashed line starts inside it.
const TICK_HEAD_TOP: f32 = 2.0;

/// One pixel-column step bin: x span + bar height. The fill role is gone
/// (BAT-1/BAT-3): every bin paints the same monochrome ink ramp — the
/// charge/discharge story lives in the plug ticks and the header chip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepBin {
    /// Left edge of the column step.
    pub x0: f32,
    /// Right edge of the column step.
    pub x1: f32,
    /// Bar height above the baseline (0 → max scaled to the window peak).
    pub height: f32,
}

/// One plug/unplug tick mark: x position + head direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickMark {
    /// Band-x of the transition (clamped into `[left, right]`).
    pub x: f32,
    /// `true` for a plug-in (white ▲), `false` for an unplug (dim ▼).
    pub plugged_in: bool,
}

/// The projected-empty marker: dashed rule + arrow + label anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerMark {
    /// `EMPTY IN <hm>` label text.
    pub label: String,
    /// Dashed rule span (left → right end before the arrow gap).
    pub rule_x0: f32,
    pub rule_x1: f32,
    /// Arrow base x (the tip lands on the band right edge).
    pub arrow_base_x: f32,
    /// Rule/arrow centerline y.
    pub y: f32,
    /// `RIGHT_CENTER` anchor of the label (above the rule, hugging right).
    pub label_anchor: Pos2,
    /// BAT-1: the pack sits below [`LOW_SOC_PCT`] — the marker (rule +
    /// arrow + label) carries `#c40606` as the band's one critical read.
    pub crit: bool,
}

/// Resolved horizon layout (measure-then-paint, the BA3 grammar): every
/// anchor the painter consumes, with the narrow-rect drop guards already
/// applied so the painter stays dumb and the contract stays testable.
#[derive(Debug, Clone, PartialEq)]
pub struct HorizonLayout {
    /// Content left edge (band inset [`PAD_X`]).
    pub left: f32,
    /// Content right edge.
    pub right: f32,
    /// Baseline y the steps stand on (rounded for a crisp hairline).
    pub baseline: f32,
    /// Highest y a step top may reach (the window-peak scale ceiling).
    pub data_top: f32,
    /// Stepped rate trace, oldest → newest (empty without samples).
    pub bins: Vec<StepBin>,
    /// Plug/unplug tick marks inside the window, oldest → newest.
    pub ticks: Vec<TickMark>,
    /// Projected-empty marker (`None` off-discharge or no room).
    pub marker: Option<MarkerMark>,
    /// QW2b rest-state annotation (`None` while a measurable rate trace
    /// paints or the rect is too narrow): the floor rule + honest caption
    /// that keep the `FULL` / fresh-launch band readable.
    pub rest: Option<RestMark>,
}

/// Window origin: 2h before the newest sample (the fixed-window contract).
fn window_origin(last_ts: u64) -> u64 {
    last_ts.saturating_sub(HISTORY_WINDOW_S)
}

/// Linear `ts` → band-x over the fixed 2h window, clamped into the band.
pub(super) fn ts_to_x(ts: u64, t0: u64, left: f32, width: f32) -> f32 {
    let frac = (ts.saturating_sub(t0) as f32) / HISTORY_WINDOW_S as f32;
    left + frac.clamp(0.0, 1.0) * width
}

/// Dash spans of `on` drawn / `off` skipped inside `from..=to`.
pub(super) fn dash_spans(from: f32, to: f32, on: f32, off: f32) -> Vec<(f32, f32)> {
    let mut spans = Vec::new();
    let mut pos = from;
    while pos < to {
        let end = (pos + on).min(to);
        spans.push((pos, end));
        pos = end + off;
    }
    spans
}

/// Bins the retained samples into one-pixel columns over the fixed 2h
/// window and scales each column's peak `|W|` step to the chart ceiling.
fn step_bins(history: &BatteryHistory, left: f32, width: f32, chart_h: f32) -> Vec<StepBin> {
    let samples = history.samples();
    let Some(last) = samples.back() else {
        return Vec::new();
    };
    let max_w = samples
        .iter()
        .filter_map(|s| s.power_w)
        .map(|w| w.abs())
        .fold(0.0, f32::max);
    if max_w <= 0.0 || chart_h <= 0.0 || width <= 0.0 {
        return Vec::new();
    }
    // Window pruning guarantees `ts_s >= t0` for every retained sample.
    let t0 = window_origin(last.ts_s);
    let cols = width.ceil().max(1.0) as usize;
    let bin_w = HISTORY_WINDOW_S as f32 / cols as f32;
    // Peak |W| sample per column: the ring outnumbers the pixels, and a
    // burst inside a column must survive the downsample.
    let mut peak: Vec<Option<&BatteryHistorySample>> = vec![None; cols];
    for s in samples {
        let idx = ((s.ts_s.saturating_sub(t0) as f32) / bin_w) as usize;
        let slot = &mut peak[idx.min(cols - 1)];
        let stronger = slot
            .is_none_or(|cur| s.power_w.unwrap_or(0.0).abs() > cur.power_w.unwrap_or(0.0).abs());
        if stronger {
            *slot = Some(s);
        }
    }
    // Occupied columns, oldest → newest. Each step stretches to the next
    // occupied column (the rate holds until the next sample), so sparse
    // history reads as one contiguous stepped trace instead of a comb.
    let occupied: Vec<(usize, &BatteryHistorySample)> = peak
        .into_iter()
        .enumerate()
        .filter_map(|(i, sample)| sample.map(|sample| (i, sample)))
        .collect();
    let col_w = width / cols as f32;
    occupied
        .iter()
        .enumerate()
        .filter_map(|(n, (i, sample))| {
            let w = sample.power_w?;
            let height = w.abs() / max_w * chart_h;
            if height <= 0.0 {
                return None;
            }
            let x0 = left + *i as f32 * col_w;
            let x1 = occupied
                .get(n + 1)
                .map_or(left + width, |(j, _)| left + *j as f32 * col_w);
            Some(StepBin { x0, x1, height })
        })
        .collect()
}

/// Resolves the projected-empty marker: discharging only, ETA source
/// required (smoothed history first, raw driver fallback), and dropped on
/// narrow rects where the rule or the label cannot fit.
fn marker_mark(
    ctx: &egui::Context,
    rect: Rect,
    input: &BatteryHeader<'_>,
    left: f32,
    right: f32,
) -> Option<MarkerMark> {
    if input.snapshot.state != BatteryState::Discharging {
        return None;
    }
    let secs = input
        .history
        .and_then(|h| h.smoothed_time_to_empty_s())
        .or(input.snapshot.time_to_empty_s)?;
    let label = format!("EMPTY IN {}", format::format_duration_hm(secs));
    let label_w = processes::measure(ctx, theme::exo(theme::CAP_SIZE), &label);
    let y = rect.min.y + MARKER_RULE_DROP;
    let arrow_base_x = right - ARROW_LEN;
    let rule_x1 = arrow_base_x - RULE_ARROW_GAP;
    let rule_x0 = rule_x1 - MARK_RULE_LEN;
    if rule_x0 < left || label_w > right - left {
        return None;
    }
    Some(MarkerMark {
        label,
        rule_x0,
        rule_x1,
        arrow_base_x,
        y,
        label_anchor: Pos2::new(right, y - MARKER_LABEL_RISE),
        crit: input.snapshot.soc_pct < LOW_SOC_PCT,
    })
}

/// Resolves the full horizon layout for `rect` (measure-then-paint).
pub fn horizon_layout(ctx: &egui::Context, rect: Rect, input: &BatteryHeader<'_>) -> HorizonLayout {
    // Every anchor is rect-relative: BA5's var_c slot lands anywhere.
    let left = rect.min.x + PAD_X;
    let right = (rect.max.x - PAD_X).max(left);
    let width = right - left;
    let baseline = (rect.max.y - AXIS_ROW_H).round();
    let data_top = rect.min.y + MARK_ROW_H + DATA_PAD_TOP;
    let chart_h = (baseline - data_top).max(0.0);
    let bins = input
        .history
        .map(|h| step_bins(h, left, width, chart_h))
        .unwrap_or_default();
    let ticks = input
        .history
        .map(|h| {
            let t0 = window_origin(h.samples().back().map_or(0, |s| s.ts_s));
            h.plug_events()
                .iter()
                .filter_map(|&ev| {
                    let ts = match ev {
                        PlugEvent::PluggedIn { ts_s } | PlugEvent::Unplugged { ts_s } => ts_s,
                    };
                    let x = ts_to_x(ts, t0, left, width);
                    (left..=right).contains(&x).then_some(TickMark {
                        x,
                        plugged_in: matches!(ev, PlugEvent::PluggedIn { .. }),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let marker = marker_mark(ctx, rect, input, left, right);
    // QW2b: no measurable rate trace (rest ring or empty ring) ⇒ the rest
    // grammar keeps the band readable instead of blank dead space.
    let rest = if bins.is_empty() && chart_h > 0.0 {
        rest::rest_mark(ctx, input, left, right, baseline, data_top)
    } else {
        None
    };
    HorizonLayout {
        left,
        right,
        baseline,
        data_top,
        bins,
        ticks,
        marker,
        rest,
    }
}

/// Paints the horizon sparkline into `rect` (the band below
/// [`crate::widgets::battery::HEADER_BAND_H`]). A `None` input is the hard
/// zero-gap collapse (E06 §4): not one shape paints.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    input: Option<BatteryHeader<'_>>,
) {
    let Some(input) = input else { return };
    let layout = horizon_layout(ctx, rect, &input);
    paint_axis_chrome(ctx, painter, &layout);
    paint_steps(painter, &layout);
    paint_ticks(painter, &layout, rect);
    // QW2b: the caption rides above any plug-tick drop lines it overlaps.
    rest::paint_rest(ctx, painter, &layout);
    paint_marker(ctx, painter, &layout);
}

/// Baseline hairline + the `-2H` / `NOW` axis chrome.
fn paint_axis_chrome(ctx: &egui::Context, painter: &egui::Painter, layout: &HorizonLayout) {
    painter.hline(
        layout.left..=layout.right,
        layout.baseline + 0.5,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    let axis_cy = layout.baseline + AXIS_ROW_H / 2.0;
    label_node(ctx, "-2H");
    painter.text(
        Pos2::new(layout.left, axis_cy),
        Align2::LEFT_CENTER,
        "-2H",
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    label_node(ctx, "NOW");
    painter.text(
        Pos2::new(layout.right, axis_cy),
        Align2::RIGHT_CENTER,
        "NOW",
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// The stepped rate trace: one ink ramp (BAT-3) — every bin fills
/// `#4D4D4D` under a `#9A9A9A` top edge, charge or discharge alike.
fn paint_steps(painter: &egui::Painter, layout: &HorizonLayout) {
    for bin in &layout.bins {
        let y_top = layout.baseline - bin.height;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(bin.x0, y_top), Pos2::new(bin.x1, layout.baseline)),
            0.0,
            theme::GUIDE_PRIMARY,
        );
        painter.hline(
            bin.x0..=bin.x1,
            y_top + 0.5,
            Stroke::new(1.0, theme::INK_SUB),
        );
    }
}

/// Plug/unplug ticks: dashed drop line + ▲/▼ head at the band top.
fn paint_ticks(painter: &egui::Painter, layout: &HorizonLayout, rect: Rect) {
    for tick in &layout.ticks {
        let x = tick.x.round() + 0.5;
        let head_top = rect.min.y + TICK_HEAD_TOP;
        let line_top = head_top + TICK_TRI_H - 2.0;
        for (a, b) in dash_spans(line_top, layout.baseline, TICK_DASH_ON, TICK_DASH_OFF) {
            painter.vline(x, a..=b, Stroke::new(1.0, theme::INK_DIM));
        }
        let tri = if tick.plugged_in {
            [
                Pos2::new(x - TICK_TRI_HALF_W, head_top + TICK_TRI_H),
                Pos2::new(x + TICK_TRI_HALF_W, head_top + TICK_TRI_H),
                Pos2::new(x, head_top),
            ]
        } else {
            [
                Pos2::new(x - TICK_TRI_HALF_W, head_top),
                Pos2::new(x + TICK_TRI_HALF_W, head_top),
                Pos2::new(x, head_top + TICK_TRI_H),
            ]
        };
        let fill = if tick.plugged_in {
            theme::PRIMARY
        } else {
            theme::INK_SUB
        };
        painter.add(PathShape::convex_polygon(
            tri.to_vec(),
            fill,
            PathStroke::NONE,
        ));
    }
}

/// Projected-empty marker: dashed rule + arrow + right-hugging label.
fn paint_marker(ctx: &egui::Context, painter: &egui::Painter, layout: &HorizonLayout) {
    let Some(marker) = &layout.marker else {
        return;
    };
    // FI1: sharp BG knockout window behind the label (the
    // `disk_blobs::paint_hover_label` plate grammar) — a full-height charge
    // (or low) step reaches the marker zone, and the `#9A9A9A` micro-cap
    // readout must stay legible over it. Invisible on the BG band (BG on BG),
    // so the r2 grammar is untouched wherever nothing collides. The plate
    // spans the *text* rect (the anchor is the RIGHT_CENTER edge, not the
    // center) and paints before the rule/arrow so it never shaves them.
    let font = theme::exo(theme::CAP_SIZE);
    // BAT-1: the marker is the band's one critical read while the pack is
    // low — rule, arrow and label all fire `#c40606`; above the threshold
    // the whole marker stays monochrome.
    let ink = if marker.crit {
        theme::ERROR
    } else {
        theme::INK_SUB
    };
    let galley = painter.layout(
        marker.label.clone(),
        font.clone(),
        theme::INK_SUB,
        f32::INFINITY,
    );
    let size = galley.rect.size();
    let plate_center = egui::pos2(marker.label_anchor.x - size.x / 2.0, marker.label_anchor.y);
    painter.rect_filled(
        Rect::from_center_size(plate_center, size + egui::vec2(4.0, 2.0)),
        0.0,
        theme::BG,
    );
    for (a, b) in dash_spans(marker.rule_x0, marker.rule_x1, RULE_DASH_ON, RULE_DASH_OFF) {
        painter.hline(a..=b, marker.y.round() + 0.5, Stroke::new(1.0, ink));
    }
    painter.add(PathShape::convex_polygon(
        vec![
            Pos2::new(marker.arrow_base_x + ARROW_LEN, marker.y),
            Pos2::new(marker.arrow_base_x, marker.y - ARROW_HEAD_HALF),
            Pos2::new(marker.arrow_base_x, marker.y + ARROW_HEAD_HALF),
        ],
        ink,
        PathStroke::NONE,
    ));
    label_node(ctx, &marker.label);
    painter.text(
        marker.label_anchor,
        Align2::RIGHT_CENTER,
        &marker.label,
        font,
        ink,
    );
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutil;
