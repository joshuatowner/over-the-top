//! BA4 headless paint contracts: the E06 §4 zero-gap collapse and the
//! red-only-on-LOW discipline across the empty / charging / discharging /
//! low states (the layout + window geometry lives in `layout_tests`).

use eframe::egui::{self, Color32};

use super::testutil::{
    band_rect, charging, charging_history, discharging, discharging_history, full, low,
    low_history, rest_history, test_ctx,
};
use super::{paint, BatteryHeader};

/// One frame's horizon paint; returns the full output (textures delta
/// dropped — the headless contract, as in the BA3 header tests).
fn paint_frame(input: Option<BatteryHeader<'_>>, rect: egui::Rect) -> egui::FullOutput {
    let ctx = test_ctx();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(rect);
            paint(ui.ctx(), &painter, rect, input);
        },
    );
    output.textures_delta.clear();
    output
}

/// Opaque fill colors among the painted path + rect shapes (stroke-only
/// polylines carry a transparent fill and drop out).
fn fills(output: &egui::FullOutput) -> Vec<Color32> {
    let mut fills = Vec::new();
    for clipped in &output.shapes {
        match &clipped.shape {
            egui::epaint::Shape::Path(p) => {
                if p.fill.a() > 0 {
                    fills.push(p.fill);
                }
            }
            egui::epaint::Shape::Rect(r) => fills.push(r.fill),
            _ => {}
        }
    }
    fills
}

/// Opaque solid stroke colors among the painted path + rect shapes.
fn strokes(output: &egui::FullOutput) -> Vec<Color32> {
    let mut strokes = Vec::new();
    for clipped in &output.shapes {
        // `hline`/`vline` emit `LineSegment` (plain `Stroke`); rect strokes
        // are plain too (transparent when unused); path strokes ride a
        // `ColorMode`.
        let stroke_color = match &clipped.shape {
            egui::epaint::Shape::Path(p) => match &p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(*c),
                _ => None,
            },
            egui::epaint::Shape::LineSegment { stroke, .. } => Some(stroke.color),
            egui::epaint::Shape::Rect(r) => Some(r.stroke.color),
            _ => None,
        };
        if let Some(color) = stroke_color {
            if color.a() > 0 {
                strokes.push(color);
            }
        }
    }
    strokes
}

/// E06 §4: the `None` input is the hard zero-gap collapse — not one shape
/// paints (the horizon band shares the header's collapse contract).
#[test]
fn none_input_paints_a_strict_zero_gap() {
    let output = paint_frame(None, band_rect(420.0));
    assert!(
        output.shapes.is_empty(),
        "None must paint nothing, got {} shapes",
        output.shapes.len()
    );
}

/// Empty history (QW2b): the axis chrome plus the awaiting grammar — the
/// dashed unmeasured rule and the `AWAITING SAMPLES` caption — but never a
/// solid step fill (a charging snapshot keeps the marker off too). The band
/// states its emptiness instead of going blank.
#[test]
fn empty_history_paints_the_awaiting_grammar() {
    let snap = charging();
    let history = ott_core::BatteryHistory::new();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    assert!(
        !output.shapes.is_empty(),
        "the axis chrome must still paint"
    );
    assert!(
        fills(&output).is_empty(),
        "no solid step fill before the first sample lands"
    );
    let strokes = strokes(&output);
    assert!(
        strokes.contains(&crate::theme::INK_DIM),
        "the dashed unmeasured rule paints"
    );
    assert!(
        strokes
            .iter()
            .all(|c| *c == crate::theme::HAIRLINE || *c == crate::theme::INK_DIM),
        "only the baseline hairline + the awaiting rule strokes"
    );
}

/// QW2b: the `FULL` at-rest band is never a blank void — the solid floor
/// step rides the shared ink ramp (`#4D4D4D` fill + `#9A9A9A` top edge) with
/// the `AT REST` caption, and no red or white blocks join it.
#[test]
fn full_rest_paints_a_visible_floor_step() {
    let snap = full();
    let history = rest_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    assert!(
        fills(&output).contains(&crate::theme::GUIDE_PRIMARY),
        "the rest floor step fills #4D4D4D"
    );
    assert!(
        strokes(&output).contains(&crate::theme::INK_SUB),
        "the floor step carries the #9A9A9A top edge"
    );
    assert!(!fills(&output).contains(&crate::theme::PRIMARY), "no white");
    assert!(
        !fills(&output).contains(&crate::theme::ERROR),
        "no red at rest"
    );
}

/// QW8b/M1: the `FULL` at-rest band also paints its flat SoC charge trace —
/// the light `#2B2B2B` charge fill under the `#9A9A9A` level line — so the
/// chart body above the floor rule is never a blank void. The horizon paints
/// no other `GUIDE_TERTIARY` fill, so the color pins the trace uniquely.
#[test]
fn full_rest_paints_the_soc_charge_trace() {
    let snap = full();
    let history = rest_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    assert!(
        fills(&output).contains(&crate::theme::GUIDE_TERTIARY),
        "the at-rest band carries the light SoC charge fill"
    );
    assert!(
        strokes(&output).contains(&crate::theme::INK_SUB),
        "the charge trace rides a #9A9A9A level line"
    );
    // The empty ring stays trace-less: only the dashed rule + baseline paint.
    let empty = ott_core::BatteryHistory::new();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&empty),
        }),
        band_rect(420.0),
    );
    assert!(
        !fills(&output).contains(&crate::theme::GUIDE_TERTIARY),
        "the unmeasured ring carries no charge fill"
    );
}

/// Discharging: `#4D4D4D` steps with `#9A9A9A` top edges, the dim marker
/// arrow — and never white blocks or red above 15% SoC.
#[test]
fn discharging_steps_are_gray_with_sub_edges_and_no_red() {
    let snap = discharging();
    let history = discharging_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    let fills = fills(&output);
    assert!(
        fills.contains(&crate::theme::GUIDE_PRIMARY),
        "discharge steps fill #4D4D4D"
    );
    assert!(
        fills.contains(&crate::theme::INK_SUB),
        "the projected-empty arrow head is INK_SUB"
    );
    assert!(
        !fills.contains(&crate::theme::PRIMARY),
        "no charge white blocks"
    );
    assert!(
        !fills.contains(&crate::theme::ERROR),
        "no red above LOW_SOC_PCT"
    );
    let strokes = strokes(&output);
    assert!(strokes.contains(&crate::theme::INK_SUB), "step top edges");
    assert!(!strokes.contains(&crate::theme::ERROR), "no red strokes");
}

/// FI1: the projected-empty label carries a sharp BG knockout plate behind
/// its ink — a full-height step can reach the marker zone, and the
/// `#9A9A9A` micro-cap readout must stay legible over it. The horizon paints
/// no other BG fill, so the plate color pins it uniquely.
#[test]
fn marker_label_carries_a_bg_knockout_plate() {
    let snap = discharging();
    let history = discharging_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    assert!(
        fills(&output).contains(&crate::theme::BG),
        "the marker label paints a BG knockout plate"
    );
}

/// Charging: the unified ink ramp (BAT-3) — gray steps with `#9A9A9A` top
/// edges, no solid-white blocks, no red, and no marker (the projection is a
/// discharge-only read).
#[test]
fn charging_steps_share_the_unified_ink_ramp() {
    let snap = charging();
    let history = charging_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    let fills = fills(&output);
    assert!(
        fills.contains(&crate::theme::GUIDE_PRIMARY),
        "charge bins paint the shared #4D4D4D ramp"
    );
    assert!(
        !fills.contains(&crate::theme::PRIMARY),
        "no solid-white blocks dominate the band"
    );
    assert!(
        !fills.contains(&crate::theme::ERROR),
        "no red while charging"
    );
    let strokes = strokes(&output);
    assert!(
        strokes.contains(&crate::theme::INK_SUB),
        "every bin carries the #9A9A9A top edge"
    );
    assert!(!strokes.contains(&crate::theme::ERROR), "no red strokes");
}

/// Low state (BAT-1): the history stays monochrome — the same gray ramp as
/// every other state — and the band's single red is the projected-empty
/// marker (rule + arrow + label) firing `#c40606` below [`LOW_SOC_PCT`].
#[test]
fn low_history_stays_monochrome_and_the_marker_goes_red() {
    let snap = low();
    let history = low_history();
    let output = paint_frame(
        Some(BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        }),
        band_rect(420.0),
    );
    let fills = fills(&output);
    assert!(
        fills.contains(&crate::theme::GUIDE_PRIMARY),
        "the low history keeps the monochrome gray ramp"
    );
    assert!(!fills.contains(&crate::theme::PRIMARY), "no white blocks");
    assert!(
        fills.contains(&crate::theme::ERROR) && strokes(&output).contains(&crate::theme::ERROR),
        "the low marker fires red (arrow fill + rule dashes)"
    );
}
