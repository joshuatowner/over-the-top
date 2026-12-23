//! Dotflow lane internals (V1): the per-lane column ring, the deterministic
//! lane-shuffle stream, and the ordered per-lane paint list — inner guides
//! first, white dot circles in the middle, primary boundary/tick lines last.

use std::collections::VecDeque;

use eframe::egui::{self, Pos2, Rect, Stroke};

use crate::{anim::LinearInterpolator, theme};

#[cfg(feature = "gpu-shaders")]
use crate::widgets::gpu_shaders::DotInstance;

use super::{column_x, dot_count, guide_segments, lane_height, legend_ticks, GUARD_INSET, LANES};

/// One dotflow column: lagged normalized value + its shuffled lane order.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub value: f32,
    pub lanes: Vec<usize>,
}

/// Splitmix64 stream for the per-column lane shuffle. Consecutive ordinals
/// yield independent permutations: the old raw-xorshift seed mixed too weakly
/// (adjacent columns repeated lane orders) and `seed | 1` even collapsed the
/// ordinals 2k/2k+1 onto one state, stacking identical dots side by side.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Deterministic Fisher-Yates lane order (v1 `dotColumn` shuffles per column;
/// seeded by the push ordinal so headless snapshots stay stable).
pub(super) fn shuffled_lanes(lanes: usize, seed: u64) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..lanes).collect();
    let mut rng = SplitMix64(seed);
    for i in (1..lanes).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        perm.swap(i, j);
    }
    perm
}

/// One lane's state: interpolator + column ring (newest first) + shuffle seed.
#[derive(Debug)]
pub(super) struct Lane {
    pub(super) interp: LinearInterpolator,
    pub(super) columns: VecDeque<Column>,
    pub(super) ordinal: u64,
}

impl Default for Lane {
    /// Fresh lane; splitmix64 mixes every seed, so ordinals may start at 0.
    fn default() -> Self {
        Self {
            interp: LinearInterpolator::new(),
            columns: VecDeque::new(),
            ordinal: 0,
        }
    }
}

/// Record one sample: advance the interpolator and unshift one column.
pub(super) fn push_lane(lane: &mut Lane, value: f32, now_ms: u64) {
    lane.interp.update(value, now_ms);
    let lanes = shuffled_lanes(LANES, lane.ordinal);
    lane.ordinal += 1;
    lane.columns.push_front(Column {
        value: lane.interp.value_at(now_ms),
        lanes,
    });
}

/// N2 (v1 `interval/3` emission): advance the dotflow one column WITHOUT a
/// new raw sample — the interpolator keeps walking toward the newest value,
/// and the column carries the lagged `value_at(now)` exactly like
/// [`push_lane`], so the flow scrolls smoothly between raw samples with zero
/// extra OS polling.
pub(super) fn tick_lane(lane: &mut Lane, now_ms: u64) {
    let lanes = shuffled_lanes(LANES, lane.ordinal);
    lane.ordinal += 1;
    lane.columns.push_front(Column {
        value: lane.interp.value_at(now_ms),
        lanes,
    });
}

/// The lane's dot centers (V1 middle layer): one center per dot, in paint
/// order — the single source of truth shared by the CPU circle tier
/// ([`lane_shapes`]) and the SH3 GPU instance packing (the cfg-gated
/// `lane_dot_instances`), so both dot layers can never drift apart.
pub(super) fn lane_dot_centers(lane: Rect, reverse: bool, lane_state: &Lane) -> Vec<Pos2> {
    let origin_y = lane.min.y + if reverse { 0.0 } else { 10.0 };
    let h = lane.height() - 10.0;
    let mut centers = Vec::new();
    for (i, column) in lane_state.columns.iter().enumerate() {
        let x = column_x(lane, i);
        for lane_no in column.lanes.iter().take(dot_count(column.value)) {
            let y = origin_y + lane_height(*lane_no, LANES, h);
            centers.push(Pos2::new(x, y));
        }
    }
    centers
}

/// The lane's shapes in the V1 crisp 3-layer paint order: **back** — the
/// inner `#2B2B2B` guide dashes (lane-row rulings) and minor `#333333`
/// legend ticks; **middle** — the white dot circles (skipped when `dots` is
/// false: the SH3 `gpu-shaders` build submits the dot tier as one instanced
/// WGSL callback instead — see the cfg-gated `lane_dot_instances` +
/// `super::gpu`);
/// **front** — the primary `#4D4D4D` legend ticks and lane boundary line
/// (same tier as the widget's full-height edge guardrails, painted after
/// this list in `paint`). Dots stay strictly clipped inside the guardrail
/// bounds via `GRID_INSET`.
pub(super) fn lane_shapes(
    lane: Rect,
    reverse: bool,
    lane_state: &Lane,
    dots: bool,
) -> Vec<egui::epaint::Shape> {
    let mut shapes = Vec::new();
    // Back layer: inner guide dashes + minor legend ticks.
    for (a, b) in guide_segments(lane, reverse) {
        shapes.push(egui::epaint::Shape::hline(
            a.x..=b.x,
            a.y,
            Stroke::new(1.0, theme::GUIDE_TERTIARY),
        ));
    }
    for tick in legend_ticks(lane, reverse) {
        if !tick.primary {
            shapes.push(egui::epaint::Shape::vline(
                tick.x,
                tick.y1..=tick.y2,
                Stroke::new(1.0, theme::GUIDE_SECONDARY),
            ));
        }
    }
    // Middle layer: the white dot circles (SH3: the `gpu-shaders` build
    // skips them — the tier rides the instanced callback instead).
    if dots {
        for center in lane_dot_centers(lane, reverse, lane_state) {
            shapes.push(egui::epaint::Shape::Circle(egui::epaint::CircleShape {
                center,
                radius: super::DOT_RADIUS,
                fill: theme::PRIMARY,
                stroke: Stroke::NONE,
            }));
        }
    }
    // Front layer: primary legend ticks + the lane boundary line.
    for tick in legend_ticks(lane, reverse) {
        if tick.primary {
            shapes.push(egui::epaint::Shape::vline(
                tick.x,
                tick.y1..=tick.y2,
                Stroke::new(1.0, theme::GUIDE_PRIMARY),
            ));
        }
    }
    let boundary = if reverse { lane.min.y } else { lane.max.y };
    // PA11: the middle guard lines terminate AT the edge-guardrail x-coords
    // (never past them) — the hline used to span the raw content edges and
    // poked a pixel beyond each rail at the corners.
    shapes.push(egui::epaint::Shape::hline(
        lane.min.x + GUARD_INSET..=lane.max.x - GUARD_INSET,
        boundary,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    ));
    shapes
}

/// SH3: the lane's dots as GPU instances — the exact same centers as the CPU
/// circle tier (the shared [`lane_dot_centers`] solver: `column_x` /
/// `dot_count` / `lane_height`, zero duplicated layout logic), each packed
/// as a [`DotInstance`] dot (`DOT_RADIUS`, `theme::PRIMARY`) in absolute
/// painter space. The submitter ([`super::gpu::paint_dot_layer`]) translates
/// the positions to the callback-rect origin (SH2 POD contract).
#[cfg(feature = "gpu-shaders")]
pub(super) fn lane_dot_instances(lane: Rect, reverse: bool, lane_state: &Lane) -> Vec<DotInstance> {
    lane_dot_centers(lane, reverse, lane_state)
        .into_iter()
        .map(|center| DotInstance::dot([center.x, center.y], super::DOT_RADIUS, theme::PRIMARY))
        .collect()
}
