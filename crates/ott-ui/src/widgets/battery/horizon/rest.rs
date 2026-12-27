//! QW2b: the rest-state grammar — the horizon band's honest filler for the
//! states that carry **no measurable rate**: a `Full` pack at rest (every
//! sample `power_w: None`, the r2 Full convention) and the fresh-launch ring
//! before the first sample lands. Both used to paint dead space: the rate
//! scale degenerates at `max |W| == 0`, so the whole 2h band went blank.
//!
//! Grammar:
//! - **Solid floor step (rest coverage):** while the ring holds samples with
//!   no measurable `|W|`, one [`REST_FLOOR_H`]-tall step rides the same ink
//!   ramp as every rate step (`#4D4D4D` fill + `#9A9A9A` top edge) across the
//!   retained coverage, hugging the right edge while history is short — the
//!   honest "at rest, as far back as we know" line.
//! - **SoC charge trace (QW8b/M1):** the floor rule alone left the ~55px chart
//!   body a blank void, so a rate-less pack with retained coverage also paints
//!   its flat charge trace at the current SoC level (100% ⇒ band top) — a
//!   `#2B2B2B` fill down to the baseline under a crisp `#9A9A9A` level line.
//!   The empty ring stays trace-less (nothing is measured yet).
//! - **Dashed unmeasured rule (empty ring):** before the first sample there
//!   is nothing to trace, so a dashed `#5C5C5C`-tier rule spans the window
//!   instead: "unknown", never a stretched guess.
//! - **Honest caption:** `AT REST` over full-window coverage, `AT REST · <hm>`
//!   while the coverage is short, `AWAITING SAMPLES` on the empty ring — the
//!   caption clamps inside the band and drops on rects too narrow to hold it.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke};
use ott_core::HISTORY_WINDOW_S;

use super::{dash_spans, label_node, ts_to_x, BatteryHeader, HorizonLayout};
use crate::{format, theme, widgets::processes};

/// Floor height of the rest step: the minimum visible ink the band keeps for
/// an at-rest pack (QW2b: never a blank void).
pub const REST_FLOOR_H: f32 = 2.0;
/// Caption rise above the rest rule (the marker-label rise grammar).
const REST_LABEL_RISE: f32 = 7.0;
/// Dashed unmeasured-rule dash pattern (the plug-tick / marker dash grammar).
const RULE_DASH_ON: f32 = 3.0;
const RULE_DASH_OFF: f32 = 2.0;

/// Resolved rest-state annotation: the floor rule span + the honest caption
/// anchor. `dashed` distinguishes the unmeasured placeholder (empty ring)
/// from the solid rest step (retained coverage).
#[derive(Debug, Clone, PartialEq)]
pub struct RestMark {
    /// Left edge of the rule (first retained sample's column; the band left
    /// while the ring is still empty).
    pub x0: f32,
    /// Right edge of the rule (the band right — "now").
    pub x1: f32,
    /// Rule/floor-top y (the hline lands on `y + 0.5`; the solid step fills
    /// down to the baseline).
    pub y: f32,
    /// `true` = dashed unmeasured rule (no samples yet), `false` = solid
    /// rest step over the retained coverage.
    pub dashed: bool,
    /// QW8b/M1: y of the flat SoC charge trace over the retained coverage
    /// (100% ⇒ band top, 0% ⇒ baseline), rounded for a crisp hairline;
    /// `None` on the dashed empty ring (nothing measured yet).
    pub soc_y: Option<f32>,
    /// Honest caption: `AWAITING SAMPLES` / `AT REST` / `AT REST · <hm>`.
    pub label: String,
    /// `LEFT_CENTER` anchor of the caption, above the rule's left end and
    /// clamped inside the band.
    pub label_anchor: Pos2,
}

/// Resolves the rest annotation for the band: `None` only when the caption
/// cannot fit the rect (the narrow-rect drop guard, the marker grammar).
#[allow(clippy::too_many_arguments)]
pub(super) fn rest_mark(
    ctx: &egui::Context,
    input: &BatteryHeader<'_>,
    left: f32,
    right: f32,
    baseline: f32,
    data_top: f32,
) -> Option<RestMark> {
    let y = baseline - REST_FLOOR_H;
    // The retained coverage: first → last sample ts (window-pruned, so both
    // map inside the band).
    let span = input.history.and_then(|h| {
        let samples = h.samples();
        let first = samples.front()?;
        let last = samples.back()?;
        Some((first.ts_s, last.ts_s))
    });
    let (dashed, x0, label) = match span {
        None => (true, left, "AWAITING SAMPLES".to_owned()),
        Some((first_ts, last_ts)) => {
            let t0 = last_ts.saturating_sub(HISTORY_WINDOW_S);
            let coverage = last_ts.saturating_sub(first_ts);
            let label = if coverage < HISTORY_WINDOW_S {
                format!("AT REST · {}", format::format_duration_hm(coverage as u32))
            } else {
                "AT REST".to_owned()
            };
            (false, ts_to_x(first_ts, t0, left, right - left), label)
        }
    };
    let label_w = processes::measure(ctx, theme::exo(theme::CAP_SIZE), &label);
    if label_w > right - left {
        return None;
    }
    // QW8b/M1: the flat charge trace rides the current SoC over the chart
    // height (100% ⇒ band top); the empty ring carries no trace.
    let chart_h = baseline - data_top;
    let soc_y = if dashed || chart_h <= 0.0 {
        None
    } else {
        let frac = (input.snapshot.soc_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        Some((baseline - frac * chart_h).round())
    };
    Some(RestMark {
        x0,
        x1: right,
        y,
        dashed,
        soc_y,
        label,
        label_anchor: Pos2::new(x0.min(right - label_w), y - REST_LABEL_RISE),
    })
}

/// Paints the rest grammar: the floor rule (solid step or dashed placeholder),
/// the SoC charge trace over retained coverage, plus the honest caption.
/// A `None` [`HorizonLayout::rest`] paints nothing.
pub(super) fn paint_rest(ctx: &egui::Context, painter: &egui::Painter, layout: &HorizonLayout) {
    let Some(rest) = &layout.rest else {
        return;
    };
    if rest.dashed {
        for (a, b) in dash_spans(rest.x0, rest.x1, RULE_DASH_ON, RULE_DASH_OFF) {
            painter.hline(a..=b, rest.y + 0.5, Stroke::new(1.0, theme::INK_DIM));
        }
    } else {
        // QW8b/M1: the light charge fill under the SoC level line — the band
        // body between the header and the floor rule stays readable at rest.
        if let Some(soc_y) = rest.soc_y {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rest.x0, soc_y),
                    Pos2::new(rest.x1, layout.baseline),
                ),
                0.0,
                theme::GUIDE_TERTIARY,
            );
        }
        // The shared ink ramp: one filled floor step under a bright top edge.
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(rest.x0, rest.y),
                Pos2::new(rest.x1, layout.baseline),
            ),
            0.0,
            theme::GUIDE_PRIMARY,
        );
        painter.hline(
            rest.x0..=rest.x1,
            rest.y + 0.5,
            Stroke::new(1.0, theme::INK_SUB),
        );
        // The flat charge trace at the current SoC level (100% ⇒ band top).
        if let Some(soc_y) = rest.soc_y {
            painter.hline(
                rest.x0..=rest.x1,
                soc_y + 0.5,
                Stroke::new(1.0, theme::INK_SUB),
            );
        }
    }
    label_node(ctx, &rest.label);
    painter.text(
        rest.label_anchor,
        Align2::LEFT_CENTER,
        &rest.label,
        theme::exo(theme::CAP_SIZE),
        theme::INK_SUB,
    );
}
