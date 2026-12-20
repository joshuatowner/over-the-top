//! Network dotflow widget — v1 `NetworkUsageDotflowGraphV2`
//! (`src/ts/ui/network/usage/v2/dotflow/**`): up/down 15-lane dotflow lanes
//! around a 40px legend row (`NETWORK <iface>` title + UP/DN rate badges),
//! `#2B2B2B` dashed guide dashes, and per-column `round(v·15)` white dots on
//! shuffled lanes.

use std::collections::VecDeque;

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use ott_core::NetworkSnapshot;

use crate::{anim::LinearInterpolator, format, theme};

/// Dot radius (v1 `dotRadius = 2`); column pitch is `3·r = 6px`.
pub const DOT_RADIUS: f32 = 2.0;
/// Horizontal distance between column centers (v1 `dotRadius * 3`).
pub const COLUMN_PITCH: f32 = DOT_RADIUS * 3.0;
/// Dot lanes per column (v2 `index.tsx` `lanes={15}`).
pub const LANES: usize = 15;
/// Height of the middle legend row (v1 `SIDE_SIZE = 40`).
pub const LEGEND_HEIGHT: f32 = 40.0;
/// v1 rate-badge box: 140px wide, 6px vertical padding in the legend row.
pub const BADGE_WIDTH: f32 = 140.0;
const BADGE_PADDING: f32 = 6.0;
/// §4.2 content inset (v1 `Widget.getContentSize`): rect − 20px w / 24px h.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
/// v1 body font size for the legend row text (15px Exo).
const FONT_SIZE: f32 = 15.0;
/// Legend tick count per lane (v1 `legend.tsx` `lines = 40`, `major = 4`).
const TICK_LINES: usize = 40;
const TICK_MAJOR: usize = 4;
/// Dashed guide segments per lane row (v1 `guides.tsx` `lines/major = 10`).
const GUIDE_SEGMENTS: usize = 10;
/// v1 `bandwidthUpdateInterval` (`config/default.ts`): live-mode network
/// sampling cadence (the interpolation period follows the source updates).
pub const POLL_INTERVAL_MS: u64 = 2_000;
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

/// Column capacity of a content width: `floor(w / 6)` (v1 `width / (r * 3)`).
pub fn max_columns(content_w: f32) -> usize {
    (content_w / COLUMN_PITCH).floor().max(0.0) as usize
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
/// down lane (v2 `index.tsx`: two `h/2 - 20` lanes around a 40px row).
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

/// Tiny xorshift64 PRNG for the deterministic per-column lane shuffle.
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// Deterministic Fisher-Yates lane order (v1 `dotColumn` shuffles per column;
/// seeded by the push ordinal so headless snapshots stay stable).
fn shuffled_lanes(lanes: usize, seed: u64) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..lanes).collect();
    let mut rng = XorShift64(seed | 0x1);
    for i in (1..lanes).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        perm.swap(i, j);
    }
    perm
}

/// One dotflow column: lagged normalized value + its shuffled lane order.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub value: f32,
    pub lanes: Vec<usize>,
}

#[derive(Debug)]
struct Lane {
    interp: LinearInterpolator,
    columns: VecDeque<Column>,
    ordinal: u64,
}

impl Default for Lane {
    /// Fresh lane; the shuffle ordinal starts non-zero (xorshift state 0 is
    /// degenerate) so the first column still scrambles.
    fn default() -> Self {
        Self {
            interp: LinearInterpolator::new(),
            columns: VecDeque::new(),
            ordinal: 7,
        }
    }
}

/// Stateful dotflow history: per-lane interpolator + column ring. Columns
/// carry the value the v1 `LinearInterpolatedObservable` emits at the push
/// instant — lagged one update period behind the raw rate.
#[derive(Debug, Default)]
pub struct NetworkState {
    up: Lane,
    down: Lane,
    interface: String,
    up_bps: f64,
    down_bps: f64,
}

impl NetworkState {
    /// Empty state (no samples yet: interpolators read 0, no columns).
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one throughput sample: advance both interpolators and unshift a
    /// column per lane (v1 `updateUsage`).
    pub fn push(&mut self, snapshot: &NetworkSnapshot, now_ms: u64) {
        self.interface = snapshot.interface.clone();
        self.up_bps = snapshot.up_bytes_per_sec;
        self.down_bps = snapshot.down_bytes_per_sec;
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

    /// Latest up/down byte rates for the legend badges.
    pub fn rates(&self) -> (f64, f64) {
        (self.up_bps, self.down_bps)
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

fn push_lane(lane: &mut Lane, value: f32, now_ms: u64) {
    lane.interp.update(value, now_ms);
    let lanes = shuffled_lanes(LANES, lane.ordinal);
    lane.ordinal += 1;
    lane.columns.push_front(Column {
        value: lane.interp.value_at(now_ms),
        lanes,
    });
}

/// Register a painter-only string as an `accesskit::Role::Label` node.
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("network_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Measure `text` in `font` (galley width in points).
fn measure(ctx: &egui::Context, font: FontId, text: &str) -> f32 {
    ctx.fonts_mut(|f| {
        let galley = f.layout_job(egui::text::LayoutJob::simple(
            text.to_owned(),
            font,
            theme::PRIMARY,
            f32::INFINITY,
        ));
        galley.rect.width()
    })
}

/// Paint the network dotflow widget into `rect`, advancing the column
/// capacity trim. Borderless floater (§3.3): guides, dots, and the legend
/// row draw directly on the dot-lattice canvas.
pub fn paint(ctx: &egui::Context, painter: &egui::Painter, rect: Rect, state: &mut NetworkState) {
    let content = content_rect(rect);
    let geo = lane_geometry(content);
    state.trim_to(max_columns(content.width()));

    // Full-height edge guides (v2 `index.tsx` guide-primary at x=1 and w-1).
    let edge = Stroke::new(1.0, theme::GUIDE_PRIMARY);
    painter.vline(content.min.x + 1.0, content.min.y..=content.max.y, edge);
    painter.vline(content.max.x - 1.0, content.min.y..=content.max.y, edge);

    if geo.up.height() > 0.0 {
        paint_lane(painter, geo.up, false, state.lane(true));
        paint_lane(painter, geo.down, true, state.lane(false));
    }
    paint_legend(ctx, painter, geo.legend, state);
}

/// Guides, legend ticks, lane boundary line, and dot columns of one lane.
fn paint_lane(painter: &egui::Painter, lane: Rect, reverse: bool, lane_state: &Lane) {
    for (a, b) in guide_segments(lane, reverse) {
        painter.hline(a.x..=b.x, a.y, Stroke::new(1.0, theme::GUIDE_TERTIARY));
    }
    for tick in legend_ticks(lane, reverse) {
        let color = if tick.primary {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        painter.vline(tick.x, tick.y1..=tick.y2, Stroke::new(1.0, color));
    }
    let boundary = if reverse { lane.min.y } else { lane.max.y };
    painter.hline(
        lane.min.x..=lane.max.x,
        boundary,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );

    let origin_y = lane.min.y + if reverse { 0.0 } else { 10.0 };
    let h = lane.height() - 10.0;
    for (i, column) in lane_state.columns.iter().enumerate() {
        let x = lane.min.x + i as f32 * COLUMN_PITCH;
        for lane_no in column.lanes.iter().take(dot_count(column.value)) {
            let y = origin_y + lane_height(*lane_no, LANES, h);
            painter.circle(Pos2::new(x, y), DOT_RADIUS, theme::PRIMARY, Stroke::NONE);
        }
    }
}

/// The 40px legend row: bold `NETWORK` + interface left, UP/DN badges right
/// (v1 `info.tsx` + `badge.tsx`).
fn paint_legend(ctx: &egui::Context, painter: &egui::Painter, row: Rect, state: &NetworkState) {
    let (up, down) = state.rates();
    label_node(ctx, "NETWORK");
    label_node(ctx, state.interface());
    let cy = row.min.y + LEGEND_HEIGHT / 2.0;
    let bold = theme::exo_bold(FONT_SIZE);
    let regular = theme::exo(FONT_SIZE);
    let x = row.min.x + 10.0;
    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        "NETWORK",
        bold.clone(),
        theme::PRIMARY,
    );
    let iface_x = x + measure(ctx, bold.clone(), "NETWORK ") + 2.0;
    painter.text(
        Pos2::new(iface_x, cy),
        Align2::LEFT_CENTER,
        state.interface(),
        regular,
        theme::PRIMARY,
    );

    // UP badge left of the DN badge, each 140px with a left separator rule.
    // The badge text is the rate alone; the label run is drawn separately.
    let up_value = format::format_rate(up) + "/s";
    let dn_value = format::format_rate(down) + "/s";
    let up_label = format!("UP {up_value}");
    let dn_label = format!("DN {dn_value}");
    label_node(ctx, &up_label);
    label_node(ctx, &dn_label);
    paint_badge(
        ctx,
        painter,
        Badge {
            row,
            left: row.max.x - 2.0 * BADGE_WIDTH,
            label: "UP",
            text: &up_value,
            down: false,
        },
    );
    paint_badge(
        ctx,
        painter,
        Badge {
            row,
            left: row.max.x - BADGE_WIDTH,
            label: "DN",
            text: &dn_value,
            down: true,
        },
    );
}

/// One rate badge's layout inputs (bundled to stay under the arg lint).
struct Badge<'a> {
    row: Rect,
    left: f32,
    label: &'a str,
    text: &'a str,
    down: bool,
}

/// One rate badge: chevron icon, bold label, regular value, centered in the
/// 140px box; `down` flips the chevron (v1 `keyboard_arrow_up/down`).
fn paint_badge(ctx: &egui::Context, painter: &egui::Painter, badge: Badge<'_>) {
    let Badge {
        row,
        left,
        label,
        text,
        down,
    } = badge;
    let top = row.min.y + BADGE_PADDING;
    let bot = row.max.y - BADGE_PADDING;
    painter.vline(left, top..=bot, Stroke::new(1.0, theme::GUIDE_PRIMARY));

    let bold = theme::exo_bold(FONT_SIZE);
    let regular = theme::exo(FONT_SIZE);
    let label_w = measure(ctx, bold.clone(), label);
    let value_w = measure(ctx, regular.clone(), text);
    let total = 12.0 + label_w + 4.0 + value_w;
    let start = left + (BADGE_WIDTH - total) / 2.0;
    let cy = top + (bot - top) / 2.0;

    // ∧ for UP (apex up), ∨ for DN — v1 `keyboard_arrow_up/down`.
    let dir = if down { -1.0 } else { 1.0 };
    let chevron = vec![
        Pos2::new(start, cy + dir * 3.0),
        Pos2::new(start + 4.0, cy - dir * 3.0),
        Pos2::new(start + 8.0, cy + dir * 3.0),
    ];
    painter.add(egui::epaint::Shape::line(
        chevron,
        Stroke::new(1.5, theme::PRIMARY),
    ));
    painter.text(
        Pos2::new(start + 12.0, cy),
        Align2::LEFT_CENTER,
        label,
        bold,
        theme::PRIMARY,
    );
    painter.text(
        Pos2::new(start + 16.0 + label_w, cy),
        Align2::LEFT_CENTER,
        text,
        regular,
        theme::PRIMARY,
    );
}

#[cfg(test)]
mod tests;
