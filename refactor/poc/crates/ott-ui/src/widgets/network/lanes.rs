//! Dotflow lane internals (F4): the per-lane column ring, the deterministic
//! lane-shuffle stream, and the ordered per-lane paint list — dot shapes
//! first, guardrail layers (guides, ticks, boundary) after.

use std::collections::VecDeque;

use eframe::egui::{self, Pos2, Rect, Stroke};

use crate::{anim::LinearInterpolator, theme};

use super::{column_x, dot_count, guide_segments, lane_height, legend_ticks, LANES};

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

/// The lane's shapes in paint order (F4 z-order): every dot circle first,
/// then the dashed guides, legend ticks and lane boundary — dots render
/// behind the guardrails.
pub(super) fn lane_shapes(
    lane: Rect,
    reverse: bool,
    lane_state: &Lane,
) -> Vec<egui::epaint::Shape> {
    let mut shapes = Vec::new();
    let origin_y = lane.min.y + if reverse { 0.0 } else { 10.0 };
    let h = lane.height() - 10.0;
    for (i, column) in lane_state.columns.iter().enumerate() {
        let x = column_x(lane, i);
        for lane_no in column.lanes.iter().take(dot_count(column.value)) {
            let y = origin_y + lane_height(*lane_no, LANES, h);
            shapes.push(egui::epaint::Shape::Circle(egui::epaint::CircleShape {
                center: Pos2::new(x, y),
                radius: super::DOT_RADIUS,
                fill: theme::PRIMARY,
                stroke: Stroke::NONE,
            }));
        }
    }
    for (a, b) in guide_segments(lane, reverse) {
        shapes.push(egui::epaint::Shape::hline(
            a.x..=b.x,
            a.y,
            Stroke::new(1.0, theme::GUIDE_TERTIARY),
        ));
    }
    for tick in legend_ticks(lane, reverse) {
        let color = if tick.primary {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        shapes.push(egui::epaint::Shape::vline(
            tick.x,
            tick.y1..=tick.y2,
            Stroke::new(1.0, color),
        ));
    }
    let boundary = if reverse { lane.min.y } else { lane.max.y };
    shapes.push(egui::epaint::Shape::hline(
        lane.min.x..=lane.max.x,
        boundary,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    ));
    shapes
}
