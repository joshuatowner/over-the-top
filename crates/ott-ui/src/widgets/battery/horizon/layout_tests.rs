//! BA4 layout geometry: the fixed 2h window mapping, the binned step trace
//! (tones, bounds, monotonicity, peak scaling), the plug-tick marks, the
//! projected-empty marker drop guards and the rect-relative contract.

use eframe::egui::{self, Pos2, Vec2};
use ott_core::{BatteryHistory, BatterySnapshot, BatteryState, HISTORY_WINDOW_S};

use super::testutil::{
    band_rect, charging, charging_history, discharging, discharging_history, full, low,
    low_history, mixed_history, rest_history, sample, test_ctx,
};
use super::*;

/// BAT-1: the projected-empty marker carries the crit red strictly below
/// [`LOW_SOC_PCT`] — a 46% pack's marker stays monochrome, a 12% pack's
/// fires `#c40606`.
#[test]
fn marker_crit_tracks_the_low_soc_boundary() {
    let history = discharging_history();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &discharging(),
            history: Some(&history),
        },
    );
    assert!(!layout.marker.expect("marker").crit, "46% stays monochrome");
    let low_layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &low(),
            history: Some(&low_history()),
        },
    );
    assert!(
        low_layout.marker.expect("low marker").crit,
        "sub-15% packs fire the marker red"
    );
}

/// Plug/unplug episode: one ▲ plug-in + one ▼ unplug tick inside the band,
/// ordered oldest → newest, with both step tones present in the bins.
#[test]
fn plug_events_become_directional_ticks() {
    let snap = discharging();
    let history = mixed_history();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        },
    );
    assert_eq!(layout.ticks.len(), 2, "one plug-in + one unplug");
    assert!(layout.ticks[0].plugged_in, "plug-in heads first");
    assert!(!layout.ticks[1].plugged_in, "unplug heads second");
    assert!(layout.ticks[0].x < layout.ticks[1].x, "ticks stay ordered");
    for tick in &layout.ticks {
        assert!((layout.left..=layout.right).contains(&tick.x));
    }
}

/// The projected-empty marker: `EMPTY IN 3h 05m` (the raw driver fallback —
/// the flat-SoC history leaves the smoothed slope untrusted), rule left of
/// the arrow, label hugging the right edge above the rule.
#[test]
fn projected_marker_reads_the_eta_and_hugs_the_right_edge() {
    let snap = discharging();
    let history = discharging_history();
    let rect = band_rect(420.0);
    let layout = horizon_layout(
        &test_ctx(),
        rect,
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        },
    );
    let marker = layout.marker.expect("discharging marker");
    assert_eq!(marker.label, "EMPTY IN 3h 05m");
    assert!(marker.rule_x0 < marker.rule_x1);
    assert!(marker.rule_x1 < marker.arrow_base_x);
    assert_eq!(
        marker.arrow_base_x + ARROW_LEN,
        layout.right,
        "tip at the edge"
    );
    assert_eq!(marker.y, rect.min.y + MARKER_RULE_DROP);
    assert_eq!(
        marker.label_anchor,
        Pos2::new(layout.right, marker.y - MARKER_LABEL_RISE)
    );
}

/// Off-discharge snapshots never carry the projected-empty marker.
#[test]
fn projected_marker_hides_off_discharge() {
    let charge_snap = charging();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &charge_snap,
            history: Some(&charging_history()),
        },
    );
    assert!(layout.marker.is_none(), "charging hides the marker");
    let full = BatterySnapshot {
        state: BatteryState::Full,
        ..charging()
    };
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &full,
            history: Some(&charging_history()),
        },
    );
    assert!(layout.marker.is_none(), "full hides the marker");
}

/// Narrow-rect drop guard: the rule + label cannot fit under 200px, but the
/// step trace still paints.
#[test]
fn projected_marker_drops_on_narrow_rects() {
    let snap = discharging();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(120.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&discharging_history()),
        },
    );
    assert!(
        layout.marker.is_none(),
        "the marker drops when there is no room"
    );
    assert!(!layout.bins.is_empty(), "the step trace survives");
}

/// Bin geometry contract: monotonic, in-bounds, contiguous across the band,
/// and peak-scaled (the window-peak sample reaches the chart ceiling).
#[test]
fn bins_are_monotonic_in_bounds_and_peak_scaled() {
    let snap = discharging();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&discharging_history()),
        },
    );
    let chart_h = layout.baseline - layout.data_top;
    assert!(!layout.bins.is_empty());
    assert!(
        layout.bins[0].x0 <= layout.left + 2.0,
        "trace starts at -2H"
    );
    assert!(
        layout.bins[layout.bins.len() - 1].x1 >= layout.right - 2.0,
        "trace ends at NOW"
    );
    for (i, bin) in layout.bins.iter().enumerate() {
        assert!(bin.x0 <= bin.x1, "bin {i} inverted");
        assert!(
            bin.x0 >= layout.left && bin.x1 <= layout.right,
            "bin {i} out of band"
        );
        assert!(
            bin.height <= chart_h + 1e-3,
            "bin {i} overflows the ceiling"
        );
        if i > 0 {
            let prev = layout.bins[i - 1];
            assert!(bin.x0 >= prev.x0, "bin {i} breaks monotonicity");
            assert!(bin.x0 - prev.x1 < 2.0, "bin {i} leaves a gap");
        }
    }
    assert!(
        layout
            .bins
            .iter()
            .any(|b| (b.height - chart_h).abs() < 1e-3),
        "the peak sample scales to the chart ceiling"
    );
}

/// Rect-relative contract: the whole layout (bins, ticks, marker anchor)
/// translates with the rect — BA5's var_c slot lands anywhere on the lattice.
#[test]
fn layout_follows_the_rect_offset() {
    let snap = discharging();
    let history = mixed_history();
    let input = BatteryHeader {
        snapshot: &snap,
        history: Some(&history),
    };
    let origin = horizon_layout(&test_ctx(), band_rect(420.0), &input);
    let shift = Vec2::new(7.0, 200.0);
    let rect = egui::Rect::from_min_size(Pos2::new(7.0, 200.0), Vec2::new(420.0, HORIZON_BAND_H));
    let moved = horizon_layout(&test_ctx(), rect, &input);
    assert_eq!(moved.left, origin.left + shift.x);
    assert_eq!(moved.right, origin.right + shift.x);
    assert_eq!(moved.baseline, origin.baseline + shift.y);
    assert_eq!(moved.ticks.len(), origin.ticks.len());
    for (moved, origin) in moved.ticks.iter().zip(&origin.ticks) {
        assert_eq!(moved.x, origin.x + shift.x);
        assert_eq!(moved.plugged_in, origin.plugged_in);
    }
    let marker = moved.marker.expect("marker survives the shift");
    assert_eq!(
        marker.rule_x0,
        origin.marker.as_ref().unwrap().rule_x0 + shift.x
    );
    assert_eq!(
        marker.label_anchor,
        origin.marker.as_ref().unwrap().label_anchor + shift
    );
}

/// A single-sample history paints one column hugging the NOW edge (the
/// window origin tracks the newest sample, never zero).
#[test]
fn single_sample_history_hugs_the_now_edge() {
    let snap = discharging();
    let mut history = BatteryHistory::new();
    history.push(sample(0, 46, Some(-14.0), false));
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        },
    );
    assert_eq!(layout.bins.len(), 1);
    let bin = layout.bins[0];
    assert!(bin.x1 >= layout.right - 2.0, "the only column sits at NOW");
    assert!(
        bin.x0 > layout.left + 300.0,
        "the left of the band stays empty"
    );
}

/// The window mapping: origin → left edge, +2h → right edge, and both
/// over/under-runs clamp into the band.
#[test]
fn ts_to_x_maps_the_fixed_two_hour_window() {
    let t0 = testutil::T0;
    assert_eq!(ts_to_x(t0, t0, 0.0, 400.0), 0.0);
    assert_eq!(ts_to_x(t0 + HISTORY_WINDOW_S, t0, 0.0, 400.0), 400.0);
    assert_eq!(ts_to_x(t0 + HISTORY_WINDOW_S * 2, t0, 0.0, 400.0), 400.0);
    assert_eq!(ts_to_x(t0 - 10, t0, 0.0, 400.0), 0.0);
}

/// Dash tiling: `on` drawn / `off` skipped, clipped at the range end.
#[test]
fn dash_spans_tile_on_and_off() {
    assert_eq!(
        dash_spans(0.0, 10.0, 2.0, 2.0),
        vec![(0.0, 2.0), (4.0, 6.0), (8.0, 10.0)]
    );
    assert_eq!(dash_spans(0.0, 3.0, 2.0, 2.0), vec![(0.0, 2.0)]);
    assert!(dash_spans(5.0, 5.0, 2.0, 2.0).is_empty());
}

/// QW2b: the `FULL` at-rest state — a dense `power_w: None` history carries
/// no measurable rate, so the band resolves the solid rest grammar across
/// the whole window with the bare `AT REST` caption (and no marker: rest is
/// off-discharge). This is the blank-void fix's layout contract.
#[test]
fn full_rest_state_spans_the_window_with_a_plain_caption() {
    let snap = full();
    let history = rest_history();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        },
    );
    assert!(
        layout.bins.is_empty(),
        "no measurable rate ⇒ no rate steps, only the rest grammar"
    );
    let rest = layout.rest.expect("the rest grammar");
    assert!(!rest.dashed, "retained coverage paints a solid floor step");
    assert!((rest.x0 - layout.left).abs() < 2.0, "coverage spans -2H");
    assert!((rest.x1 - layout.right).abs() < 2.0, "coverage ends at NOW");
    assert_eq!(
        rest.label, "AT REST",
        "full-window coverage needs no suffix"
    );
    assert!(
        rest.y < layout.baseline && rest.y >= layout.data_top,
        "the floor rule stays inside the chart"
    );
    assert!(
        (layout.left..=layout.right).contains(&rest.label_anchor.x),
        "the caption clamps inside the band"
    );
    // QW8b/M1: 100% SoC pins the flat charge trace to the band top.
    let soc_y = rest
        .soc_y
        .expect("retained coverage carries a charge trace");
    assert!(
        (soc_y - layout.data_top).abs() < 1.0,
        "100% SoC ⇒ the trace rides the band top"
    );
    assert!(layout.marker.is_none(), "rest is off-discharge");
}

/// QW2b: short rest coverage hugs the right edge and labels itself honestly
/// (`AT REST · 1m`), never pretending to span the whole window.
#[test]
fn short_rest_history_labels_its_coverage() {
    let snap = full();
    let mut history = BatteryHistory::new();
    history.push(sample(0, 100, None, true));
    history.push(sample(60, 100, None, true));
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&history),
        },
    );
    let rest = layout.rest.expect("the rest grammar");
    assert!(!rest.dashed);
    assert_eq!(rest.label, "AT REST · 1m", "the coverage is the caption");
    assert!(
        rest.x0 > layout.left + 300.0,
        "a 1-minute coverage hugs the NOW edge"
    );
    assert!(rest.label_anchor.x >= layout.left);
    // QW8b/M1: the charge trace stays inside the chart at any SoC.
    let soc_y = rest
        .soc_y
        .expect("retained coverage carries a charge trace");
    assert!(
        soc_y >= layout.data_top && soc_y <= layout.baseline,
        "the SoC trace rides inside the chart"
    );
}

/// QW2b: before the first sample lands there is nothing to trace — the band
/// carries the dashed unmeasured rule + `AWAITING SAMPLES` over the whole
/// window, for both `history: None` and an empty ring.
#[test]
fn empty_ring_marks_the_unmeasured_window() {
    let snap = full();
    let empty = BatteryHistory::new();
    let layout = horizon_layout(
        &test_ctx(),
        band_rect(420.0),
        &BatteryHeader {
            snapshot: &snap,
            history: Some(&empty),
        },
    );
    let rest = layout.rest.expect("the rest grammar");
    assert!(rest.dashed, "an empty ring is unmeasured, not at rest");
    assert_eq!(rest.label, "AWAITING SAMPLES");
    assert!(
        rest.soc_y.is_none(),
        "the unmeasured ring carries no charge trace"
    );
    assert!(
        (rest.x0 - layout.left).abs() < 1e-3,
        "rule spans the window"
    );
    assert!((rest.x1 - layout.right).abs() < 1e-3);
    let no_history = BatteryHeader::new(&snap);
    let layout = horizon_layout(&test_ctx(), band_rect(420.0), &no_history);
    assert!(
        layout.rest.expect("the rest grammar").dashed,
        "a history-less header reads as the empty ring"
    );
}
