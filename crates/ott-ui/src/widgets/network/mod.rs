//! Network dotflow widget — v1 `NetworkUsageDotflowGraphV2`
//! (`src/ts/ui/network/usage/v2/dotflow/**`): up/down 15-lane dotflow lanes
//! around a crisp 40px legend row (F2 + M4: the v1-faithful single line — a
//! left-anchored `eth0` + `LINK`/`SESSION`/`PEAK` metadata flow split by
//! `#4D4D4D` dividers, live `∧ UP`/`∨ DN` right-anchored, all at one uniform
//! font size; the `NETWORK` title rides the shared framing tag rule),
//! `#2B2B2B` dashed guide dashes, and per-column `round(v·15)` white dots on
//! shuffled lanes. Dots sit between the inner guide dashes and the `#4D4D4D`
//! edge guardrails (V1 3-layer stack) and stay clipped inside the edge-guide
//! bounds.

/// SH3: the GPU dot layer (one instanced WGSL callback for both lanes) —
/// strictly behind the off-by-default `gpu-shaders` feature; the default
/// CPU `Painter` build never compiles it.
#[cfg(feature = "gpu-shaders")]
mod gpu;
mod lanes;
mod legend;

use std::time::Duration;

use eframe::egui::{Pos2, Rect, Stroke, Vec2};
use ott_core::NetworkSnapshot;

use crate::app::UpdateCadence;
use crate::theme;

use lanes::{lane_shapes, push_lane, tick_lane, Lane};

/// Dot radius (v1 `dotRadius = 2`); column pitch is `3·r = 6px`.
pub const DOT_RADIUS: f32 = 2.0;
/// Horizontal distance between column centers (v1 `dotRadius * 3`).
pub const COLUMN_PITCH: f32 = DOT_RADIUS * 3.0;
/// Dot lanes per column (v2 `index.tsx` `lanes={15}`).
pub const LANES: usize = 15;
/// Height of the middle legend row: the crisp v1 `SIDE_SIZE = 40` single line,
/// so the dotflow lanes keep their full vertical room (118px bands, ~7.4px
/// lane pitch at the 1440×900 6c/300px content span).
pub const LEGEND_HEIGHT: f32 = 40.0;
/// §4.2 content inset (v1 `Widget.getContentSize`): rect − 20px w / 24px h.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
/// Full-height edge guardrail offset from the content edge (v2 `index.tsx`
/// guide-primary at x=1 / w−1).
pub const GUARD_INSET: f32 = 1.0;
/// Column-grid origin inset: guardrail + one dot radius + half a pixel, so
/// every dot edge stays strictly inside the guardrail inner bounds (F4).
pub const GRID_INSET: f32 = GUARD_INSET + DOT_RADIUS + 0.5;
/// Legend tick count per lane (v1 `legend.tsx` `lines = 40`, `major = 4`).
const TICK_LINES: usize = 40;
const TICK_MAJOR: usize = 4;
/// Dashed guide segments per lane row (v1 `guides.tsx` `lines/major = 10`).
const GUIDE_SEGMENTS: usize = 10;
// O3: the live-mode network sampling cadence is config-driven now
// (`network_bandwidth_interval_ms`, v1 default 2s) — the poller takes it as
// a parameter, so the widget holds no interval constant.
/// v1 `normalizePower` bit bounds: 1e3..1e9 bits (125 B/s .. 125 MB/s).
const NORM_MIN_BITS: f64 = 1e3;
const NORM_MAX_BITS: f64 = 1e9;

/// v1 `normalizePower(bytes, 3, 1e3, 1e9)` over `bytes * 8` bits, clamped.
pub fn normalize_power(bytes_per_sec: f64) -> f32 {
    let bits = bytes_per_sec * 8.0;
    if bits <= 0.0 {
        return 0.0;
    }
    let denom = NORM_MAX_BITS.powf(1.0 / 3.0) - NORM_MIN_BITS.powf(1.0 / 3.0);
    let amount = (bits.powf(1.0 / 3.0) - NORM_MIN_BITS.powf(1.0 / 3.0)) / denom;
    amount.clamp(0.0, 1.0) as f32
}

/// Column capacity of a content width: the largest `n` whose last dot edge
/// (`GRID_INSET + 6·(n−1) + r`) stays strictly inside the right guardrail
/// (v1 `width / (r * 3)` column count, minus the F4 clip margin).
pub fn max_columns(content_w: f32) -> usize {
    ((content_w - 0.5) / COLUMN_PITCH).floor().max(0.0) as usize
}

/// X center of dotflow column `i` (newest first): the grid starts one dot
/// radius + guardrail inset inside the lane so zero dots fall left of the
/// left guardrail (F4 left-clip fix; v1 masks overflow at the same bound).
pub fn column_x(lane: Rect, i: usize) -> f32 {
    lane.min.x + GRID_INSET + i as f32 * COLUMN_PITCH
}

/// Dots of a column: `round(v · LANES)` (v1 `dotColumn.tsx` `numLanes`).
pub fn dot_count(value: f32) -> usize {
    (value * LANES as f32).round().max(0.0) as usize
}

/// v1 `util.ts` `laneHeight`: lane `i` of `num` rides `h·(i+1)/(num+1)`.
pub fn lane_height(lane: usize, num: usize, height: f32) -> f32 {
    height * (lane as f32 + 1.0) / (num as f32 + 1.0)
}

/// Content box of a widget lattice rect (§4.2 inset, as the memory widget).
pub fn content_rect(rect: Rect) -> Rect {
    Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    )
}

/// The three stacked bands of a network content box: up lane, legend row,
/// down lane (two half-height lanes around the 40px legend row).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneGeometry {
    pub up: Rect,
    pub legend: Rect,
    pub down: Rect,
}

/// Stacked lane geometry for `content` (zero lanes when the box is too short).
pub fn lane_geometry(content: Rect) -> LaneGeometry {
    let lane_h = (content.height() - LEGEND_HEIGHT) / 2.0;
    let w = content.width();
    if lane_h <= DOT_RADIUS {
        let legend = Rect::from_min_size(content.min, Vec2::new(w, LEGEND_HEIGHT));
        return LaneGeometry {
            up: Rect::ZERO,
            legend,
            down: Rect::ZERO,
        };
    }
    let up = Rect::from_min_size(content.min, Vec2::new(w, lane_h));
    let legend = Rect::from_min_size(
        Pos2::new(content.min.x, up.max.y),
        Vec2::new(w, LEGEND_HEIGHT),
    );
    let down = Rect::from_min_size(Pos2::new(content.min.x, legend.max.y), Vec2::new(w, lane_h));
    LaneGeometry { up, legend, down }
}

/// One legend tick: vertical line at `x`; primary ticks span the full 10px
/// band, minor ticks half of it (v1 `legend.tsx`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub x: f32,
    pub y1: f32,
    pub y2: f32,
    pub primary: bool,
}

/// 39 legend ticks of a lane: every 4th primary (v1 `legend.tsx`, i = 1..40).
pub fn legend_ticks(lane: Rect, reverse: bool) -> Vec<Tick> {
    let band = if reverse {
        lane.max.y - 10.0
    } else {
        lane.min.y
    };
    (1..TICK_LINES)
        .map(|i| {
            let primary = i % TICK_MAJOR == 0;
            let (y1, y2) = match (primary, reverse) {
                (true, _) => (band, band + 10.0),
                (false, false) => (band + 5.0, band + 10.0),
                (false, true) => (band, band + 5.0),
            };
            Tick {
                x: lane.min.x + lane.width() * (i as f32 / TICK_LINES as f32),
                y1,
                y2,
                primary,
            }
        })
        .collect()
}

/// Dashed `#2B2B2B` guide segments of a lane: 15 lane rows × 10 segments,
/// inset by `gapWidth = w/80` per segment end (v1 `guides.tsx`).
pub fn guide_segments(lane: Rect, reverse: bool) -> Vec<(Pos2, Pos2)> {
    let origin_y = lane.min.y + if reverse { 0.0 } else { 10.0 };
    let h = lane.height() - 10.0;
    let seg_w = lane.width() / GUIDE_SEGMENTS as f32;
    let gap = lane.width() / (TICK_LINES as f32 * 2.0);
    let mut out = Vec::new();
    for i in 0..LANES {
        let y = origin_y + lane_height(i, LANES, h);
        for j in 0..GUIDE_SEGMENTS {
            out.push((
                Pos2::new(lane.min.x + seg_w * j as f32 + gap, y),
                Pos2::new(lane.min.x + seg_w * (j as f32 + 1.0) - gap, y),
            ));
        }
    }
    out
}

/// Stateful dotflow history: per-lane interpolator + column ring. Columns
/// carry the value the v1 `LinearInterpolatedObservable` emits at the push
/// instant — lagged one update period behind the raw rate.
#[derive(Debug)]
pub struct NetworkState {
    up: Lane,
    down: Lane,
    interface: String,
    up_bps: f64,
    down_bps: f64,
    /// T2: session peaks — max UP/DN rate observed since the current
    /// interface baselined (session window, not the sliding dotflow).
    peak_up: f64,
    peak_down: f64,
    /// T2: cumulative session RX/TX bytes (the core tracker sums the window
    /// deltas with saturating subtraction).
    session_rx: u64,
    session_tx: u64,
    /// T2: link speed (Mb/s) + operational state from the latest snapshot.
    link_speed_mbps: Option<u64>,
    oper_state: Option<String>,
    /// N2: v1 `interval/3` emission gate — between raw samples the dotflow
    /// keeps advancing on walked columns, so the scroll never steps at the
    /// raw cadence (zero extra OS polling).
    emission: UpdateCadence,
}

impl NetworkState {
    /// Empty state (no samples yet: interpolators read 0, no columns).
    ///
    /// N2: `raw_interval` is the network bandwidth poll interval; the
    /// dotflow emits at `raw_interval / 3` (v1 wraps the raw source in
    /// `LinearInterpolatedObservable(source, interval / 3)`), clamped ≥1ms.
    pub fn new(raw_interval: Duration) -> Self {
        Self {
            up: Lane::default(),
            down: Lane::default(),
            interface: String::new(),
            up_bps: 0.0,
            down_bps: 0.0,
            peak_up: 0.0,
            peak_down: 0.0,
            session_rx: 0,
            session_tx: 0,
            link_speed_mbps: None,
            oper_state: None,
            emission: UpdateCadence::new((raw_interval / 3).max(Duration::from_millis(1))),
        }
    }

    /// Record one throughput sample: advance both interpolators and unshift a
    /// column per lane (v1 `updateUsage`). The raw arrival **is** an emission:
    /// it restamps the gate so a same-frame [`tick`](Self::tick) never doubles
    /// the column.
    pub fn push(&mut self, snapshot: &NetworkSnapshot, now_ms: u64) {
        if snapshot.interface != self.interface {
            // A new interface starts a new session: peaks restart on the
            // fresh rate stream; totals + link facts ride the snapshot.
            self.peak_up = 0.0;
            self.peak_down = 0.0;
        }
        self.interface = snapshot.interface.clone();
        self.up_bps = snapshot.up_bytes_per_sec;
        self.down_bps = snapshot.down_bytes_per_sec;
        self.peak_up = self.peak_up.max(snapshot.up_bytes_per_sec);
        self.peak_down = self.peak_down.max(snapshot.down_bytes_per_sec);
        self.session_rx = snapshot.session_rx_bytes;
        self.session_tx = snapshot.session_tx_bytes;
        self.link_speed_mbps = snapshot.link_speed_mbps;
        self.oper_state = snapshot.oper_state.clone();
        push_lane(
            &mut self.up,
            normalize_power(snapshot.up_bytes_per_sec),
            now_ms,
        );
        push_lane(
            &mut self.down,
            normalize_power(snapshot.down_bytes_per_sec),
            now_ms,
        );
        self.emission.note(now_ms);
    }

    /// N2 (v1 `interval/3`): advance the dotflow between raw samples — when
    /// the emission cadence is due, unshift a walked column per lane WITHOUT
    /// a new raw sample. The columns carry `interp.value_at(now)` — the
    /// lagged walk v1 renders — so the newest raw value stays visible as the
    /// walk progresses instead of pinning one full period stale.
    pub fn tick(&mut self, now_ms: u64) {
        if self.emission.due(now_ms) {
            tick_lane(&mut self.up, now_ms);
            tick_lane(&mut self.down, now_ms);
        }
    }

    /// N2/F7: the repaint step while a lane walk is still catching up —
    /// `Some(net/3)` so the next emission lands a frame on time; `None` once
    /// both walks settle (the poller's wake carries the frames otherwise).
    pub fn emission_step_ms(&self, now_ms: u64) -> Option<u64> {
        let moving = !self.up.interp.is_settled(now_ms) || !self.down.interp.is_settled(now_ms);
        if !moving {
            return None;
        }
        Some(self.emission.interval().as_millis().max(1) as u64)
    }

    /// Drop columns past the `floor(w/6)` capacity (newest stays leftmost).
    pub fn trim_to(&mut self, cap: usize) {
        for lane in [&mut self.up, &mut self.down] {
            while lane.columns.len() > cap {
                lane.columns.pop_back();
            }
        }
    }

    /// Resolved interface name for the legend title.
    pub fn interface(&self) -> &str {
        &self.interface
    }

    /// Latest up/down byte rates for the legend's live runs.
    pub fn rates(&self) -> (f64, f64) {
        (self.up_bps, self.down_bps)
    }

    /// T2: session peak UP/DN rates (max since the interface baselined).
    pub fn peaks(&self) -> (f64, f64) {
        (self.peak_up, self.peak_down)
    }

    /// T2: cumulative session RX/TX bytes from the core tracker.
    pub fn session_totals(&self) -> (u64, u64) {
        (self.session_rx, self.session_tx)
    }

    /// T2: link speed (Mb/s) + operational state from the latest snapshot.
    pub fn link_info(&self) -> (Option<u64>, Option<&str>) {
        (self.link_speed_mbps, self.oper_state.as_deref())
    }

    /// Column values of one lane, newest first (test seam).
    pub fn lane_values(&self, up: bool) -> Vec<f32> {
        let lane = if up { &self.up } else { &self.down };
        lane.columns.iter().map(|c| c.value).collect()
    }

    fn lane(&self, up: bool) -> &Lane {
        if up {
            &self.up
        } else {
            &self.down
        }
    }
}

/// Paint the network dotflow widget into `rect`, advancing the column
/// capacity trim. Borderless floater (§3.3): guides, dots, and the legend
/// row draw directly on the dot-lattice canvas; lanes (inner guides → dots
/// → primary boundary lines) first, then the legend, then the full-height
/// edge guides — the front layer of the V1 3-layer stack.
pub fn paint(ctx: &egui::Context, painter: &egui::Painter, rect: Rect, state: &mut NetworkState) {
    let content = content_rect(rect);
    let geo = lane_geometry(content);
    state.trim_to(max_columns(content.width()));

    if geo.up.height() > 0.0 {
        paint_lane(painter, geo.up, false, state.lane(true));
        paint_lane(painter, geo.down, true, state.lane(false));
        // SH3: the GPU dot layer — one instanced callback carrying both
        // lanes' dots (the CPU lane lists skip their circle tier under
        // `gpu-shaders`; guides/ticks/legend/guardrails stay on the Painter).
        #[cfg(feature = "gpu-shaders")]
        gpu::paint_dot_layer(painter, &geo, state.lane(true), state.lane(false));
    }
    legend::paint(ctx, painter, geo.legend, state);

    // Full-height edge guides (v2 `index.tsx` guide-primary at x=1 and w-1)
    // paint last so every dot and lane guide stays behind the guardrails.
    let edge = Stroke::new(1.0, theme::GUIDE_PRIMARY);
    painter.vline(
        content.min.x + GUARD_INSET,
        content.min.y..=content.max.y,
        edge,
    );
    painter.vline(
        content.max.x - GUARD_INSET,
        content.min.y..=content.max.y,
        edge,
    );
}

/// One lane's ordered paint list (inner guides → dots → primary lines — V1).
/// SH3: under `gpu-shaders` the dot tier rides the instanced callback
/// (`gpu::paint_dot_layer`), so the CPU list carries only the back guides +
/// front lines (`dots = false`).
fn paint_lane(painter: &egui::Painter, lane: Rect, reverse: bool, lane_state: &Lane) {
    #[cfg(feature = "gpu-shaders")]
    let dots = false;
    #[cfg(not(feature = "gpu-shaders"))]
    let dots = true;
    for shape in lane_shapes(lane, reverse, lane_state, dots) {
        painter.add(shape);
    }
}

#[cfg(test)]
mod legend_tests;
#[cfg(test)]
mod tests;
