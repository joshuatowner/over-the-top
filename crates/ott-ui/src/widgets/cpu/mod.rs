//! CPU dial widget: v1's concentric precision instrument (`SPEC.md` §5.1),
//! composed outside-in by [`paint`] from the ring modules [`history`],
//! [`speed`], [`cores`], [`temp`], and [`readout`]. [`CpuHistory`] holds the
//! push-only sample state; [`CpuAnims`] the T20 motion layer, evaluated at
//! the caller's `now_ms` (wall clock live, frozen virtual tick headless).

mod cores;
mod history;
mod readout;
mod speed;
mod temp;

/// SH4: the GPU temp-orbit layer (the dial's dense dot ring on one instanced
/// WGSL callback — the second widget chained onto the shared SH2 pipeline) —
/// strictly behind the off-by-default `gpu-shaders` feature; the default CPU
/// `Painter` build never compiles it.
#[cfg(feature = "gpu-shaders")]
mod gpu;

pub use cores::{
    core_wedges, CoreWedge, CORE_FRAME_STROKE, CORE_INNER_FRACTION, CORE_OUTER_FRACTION,
};
pub use history::{
    compass_ticks, fade_keep, history_bars, history_guide_circles, CompassTick, HistoryBar,
    COMPASS_TICKS, HISTORY_INNER_FRACTION, HISTORY_OUTER_FRACTION,
};
pub use readout::{center_readout, CenterReadout};
pub use speed::{
    speed_fraction, speed_label_glyphs, speed_label_text, speed_ticks, SpeedGlyph, SpeedTick,
    SPEED_END_ANGLE, SPEED_INNER_FRACTION, SPEED_LABEL_FRACTION, SPEED_OUTER_FRACTION,
    SPEED_SEGMENTS, SPEED_START_ANGLE, SPEED_TICKS,
};
pub use temp::{
    temp_dots, temp_gradient_color, TempDot, TEMP_ORBIT_FRACTION, TEMP_ORBIT_INNER_FRACTION,
    TEMP_ORBIT_OUTER_FRACTION,
};

use eframe::egui::{self, Painter, Pos2, Rect, Vec2};
use ott_core::{RingBuffer, TempReading};

use crate::anim::{
    EaseValue, FadeOut, LinearInterpolator, EASE_REPAINT_MS, FADE_REPAINT_MS, WALK_REPAINT_MS,
};

use self::cores::{clamp_usage, paint_core_annulus};
use self::history::{hist_fade_offset, paint_history_ring};
use self::readout::paint_readout;
use self::speed::{paint_speed_arc, paint_speed_label};
use self::temp::{paint_temp_orbit, TEMP_FADE_OFFSET};

/// Dots in the temp orbit (one per sample; the oldest is replaced).
pub const TEMP_SLOTS: usize = 12;
/// O4: visual floor for the per-core ease tier — a retarget whose total move
/// is below this (1% of the 0.0..=1.0 usage scale) shifts a wedge fill by
/// ≤ ~0.45px even on the ultrawide dial (the `0.4r → 0.6r` band), i.e. the
/// motion stays inside the anti-aliased edge: its 33ms frames would render
/// identical pixels (stable-core dirty gating).
const EASE_VISUAL_DELTA: f32 = 0.01;
/// O4: the speed arc quantizes its tick boundary to [`SPEED_SEGMENTS`] steps
/// (76 ticks over the 270° sweep); a walk that moves the boundary by less
/// than one step produces no perceivable sweep, so the 66ms walk tier is not
/// armed below it (sub-tick dirty gating).
const SPEED_TICK_FRACTION: f32 = 1.0 / SPEED_SEGMENTS as f32;
/// v1 dial canvas: `viewBox 0 0 300 300` with `r = 145` (`cpu/graph/index.tsx`).
const VIEWBOX: f32 = 300.0;
pub(super) const VIEWBOX_RADIUS: f32 = 145.0;
/// v1 `Widget.getContentSize` inset (§4.2): the content box is the pixel
/// rect minus 20px width / 24px height; the dial draws inside it, centered.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);

/// Point at `angle` (0 = 3 o'clock, clockwise on screen) and `radius` from
/// `center` — the dial's shared polar→cartesian primitive.
pub(super) fn radial(center: Pos2, angle: f32, radius: f32) -> Pos2 {
    center + Vec2::new(angle.cos(), angle.sin()) * radius
}

/// Rolling CPU usage + temperature history for the dial widget: lives
/// outside the draw path so history persists across frames. The sample ring
/// holds `num_slots` samples (v1 `historyNumSegments: 100`; config
/// `history_samples`), one per history-bar segment.
#[derive(Debug, Clone)]
pub struct CpuHistory {
    samples: RingBuffer<f32>,
    /// Per-sample temps for the orbit (newest replaces the oldest).
    temps: RingBuffer<Option<f32>>,
    /// History-ring capacity = number of dial history segments (O3).
    num_slots: usize,
    /// Total samples pushed since creation — the v1 write-head counter
    /// (`bars.tsx` `currentIndex`): the head advances clockwise one slot per
    /// sample; slot 0 anchors each ring's origin — 12 o'clock for the
    /// history ring (N1), 3 o'clock for the temp orbit (v1).
    push_count: u64,
}

impl Default for CpuHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuHistory {
    /// Create an empty history at the default segment count (O3: v1's 100).
    pub fn new() -> Self {
        Self::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES)
    }

    /// Create an empty history with `num_slots` ring segments (config
    /// `history_samples`; clamped to ≥1 so the ring never degenerates).
    pub fn with_capacity(num_slots: usize) -> Self {
        let num_slots = num_slots.max(1);
        Self {
            samples: RingBuffer::with_capacity(num_slots),
            temps: RingBuffer::with_capacity(TEMP_SLOTS),
            num_slots,
            push_count: 0,
        }
    }

    /// History-ring capacity: one segment per sample (O3).
    pub fn num_slots(&self) -> usize {
        self.num_slots
    }

    /// Push a new 0.0..=1.0 CPU sample and its temp reading.
    pub fn push(&mut self, overall: f32, temp: TempReading) {
        self.samples.push(overall.clamp(0.0, 1.0));
        self.temps.push(temp.celsius().filter(|c| c.is_finite()));
        self.push_count = self.push_count.wrapping_add(1);
    }

    /// Slot the **next** pushed sample will occupy (v1 `currentIndex` after
    /// the advance), wrapping at the ring capacity.
    pub fn next_slot(&self) -> usize {
        (self.push_count % self.num_slots as u64) as usize
    }

    /// Fixed angular slot the **newest** buffered sample occupies — one slot
    /// behind the head (v1 writes `barValues[currentIndex]` before advancing).
    pub fn newest_slot(&self) -> usize {
        self.push_count
            .checked_sub(1)
            .map(|p| (p % self.num_slots as u64) as usize)
            .unwrap_or(0)
    }

    /// Slot the **next** pushed temp sample will occupy: the orbit head shares
    /// the history head's push count — v1's `bars.tsx` and
    /// `temperature/index.tsx` both consume the same stream, one slot per
    /// sample.
    pub fn temp_next_slot(&self) -> usize {
        (self.push_count % TEMP_SLOTS as u64) as usize
    }

    /// Slot the **newest** buffered temp sample occupies — one behind the head.
    pub fn temp_newest_slot(&self) -> usize {
        self.push_count
            .checked_sub(1)
            .map(|p| (p % TEMP_SLOTS as u64) as usize)
            .unwrap_or(0)
    }

    /// Number of CPU samples currently buffered.
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Chronological samples (oldest → newest). Copies out; cheap (≤ ring
    /// capacity f32s).
    pub fn samples(&self) -> Vec<f32> {
        self.samples.iter().copied().collect()
    }

    /// Chronological temps (oldest → newest); `None` where unavailable.
    pub fn temps(&self) -> Vec<Option<f32>> {
        self.temps.iter().copied().collect()
    }
}

/// T20 motion state for the dial (lagged speed interpolation, 250ms per-core
/// ease, per-slot 5s fade clocks), consumed **once per pushed sample** (never
/// on plain repaints, mirroring v1's observable stream) and read at paint
/// time via the caller's `now_ms`.
#[derive(Debug, Clone)]
pub struct CpuAnims {
    /// v1 `CpuSpeedGraph.speedLinear`: lagged speed interpolation; the walk
    /// spans the recorded sample gap (= `poll_interval_ms` live; F3).
    speed: LinearInterpolator,
    /// One 250ms ease per core wedge (grows with the core count).
    cores: Vec<EaseValue>,
    /// One 5s fade clock per history-ring slot (v1 `barValues[].fading`).
    hist_fades: Vec<FadeOut>,
    /// One 5s fade clock per temp-orbit slot (v1 `newFades[]`).
    temp_fades: Vec<FadeOut>,
    /// O4: rated max frequency of the newest sample — the denominator that
    /// converts the speed walk's GHz delta into the arc's fraction space for
    /// the sub-tick dirty gate ([`speed_walk_is_visible`](Self::speed_walk_is_visible)).
    max_freq_ghz: Option<f32>,
}

impl Default for CpuAnims {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuAnims {
    /// A fresh animation state at the default segment count: nothing
    /// interpolated, no cores, no fades.
    pub fn new() -> Self {
        Self::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES)
    }

    /// A fresh animation state sized to a `num_slots` history ring (O3: one
    /// fade clock per history-bar segment, matching [`CpuHistory`]).
    pub fn with_capacity(num_slots: usize) -> Self {
        Self {
            speed: LinearInterpolator::new(),
            cores: Vec::new(),
            hist_fades: vec![FadeOut::new(); num_slots.max(1)],
            temp_fades: vec![FadeOut::new(); TEMP_SLOTS],
            max_freq_ghz: None,
        }
    }

    /// Consume one pushed sample (v1's observable delivery): feed the speed
    /// interpolator, retarget the core eases, and clear/flag the per-slot
    /// fade clocks (v1 `updateUsage`).
    pub fn on_push(&mut self, write_slot: usize, cpu: &ott_core::CpuSnapshot, now_ms: u64) {
        // v1 interpolates the raw speed; unknown frequencies keep the last
        // interpolation state instead of poisoning the walk. O4: the rated
        // max tracks every push (the walk gate's fraction-space denominator).
        if let Some(avg) = cpu.avg_freq_ghz.filter(|v| v.is_finite()) {
            self.speed.update(avg, now_ms);
        }
        self.max_freq_ghz = cpu.max_freq_ghz;
        self.cores.resize(cpu.per_core.len(), EaseValue::new());
        for (ease, &usage) in self.cores.iter_mut().zip(cpu.per_core.iter()) {
            ease.retarget(clamp_usage(usage), now_ms);
        }
        let num_slots = self.hist_fades.len();
        let slot = write_slot % num_slots;
        self.hist_fades[slot].reset();
        self.hist_fades[(slot + hist_fade_offset(num_slots)) % num_slots].start(now_ms);
        let tslot = write_slot % TEMP_SLOTS;
        self.temp_fades[tslot].reset();
        self.temp_fades[(tslot + TEMP_FADE_OFFSET) % TEMP_SLOTS].start(now_ms);
    }

    /// This frame's speed-arc fraction: the lagged interpolated average
    /// frequency over the max (v1 `currentSpeedLinear / maxSpeed`).
    pub fn speed_fraction(&self, max_freq_ghz: Option<f32>, now_ms: u64) -> f32 {
        speed_fraction(Some(self.speed.value_at(now_ms)), max_freq_ghz)
    }

    /// Eased per-core usages for this frame (v1 250ms `ease-in-out` bars).
    pub fn eased_cores(&self, now_ms: u64) -> Vec<f32> {
        self.cores
            .iter()
            .map(|ease| ease.value_at(now_ms))
            .collect()
    }

    /// `true` while any primitive is still moving at `now_ms` — the coarse
    /// "something can change" predicate (O4: the repaint scheduler layers
    /// visual-delta dirty gating on top of it, so sub-threshold moves here
    /// schedule no frames).
    pub fn animating(&self, now_ms: u64) -> bool {
        !self.speed.is_settled(now_ms)
            || self.cores.iter().any(|ease| !ease.is_settled(now_ms))
            || self.hist_fades.iter().any(|f| f.is_active(now_ms))
            || self.temp_fades.iter().any(|f| f.is_active(now_ms))
    }

    /// O4: `true` while this ease's transition is unsettled **and** wide
    /// enough to be visible — a sub-[`EASE_VISUAL_DELTA`] move stays inside
    /// the wedge fill's anti-aliased edge at any dial size, so frames for
    /// it would render identical pixels (stable cores retarget to δ=0 eases
    /// on every sample; F7 armed the 33ms tier for all of them).
    fn ease_is_visible(&self, ease: &EaseValue, now_ms: u64) -> bool {
        !ease.is_settled(now_ms) && ease.delta().abs() >= EASE_VISUAL_DELTA
    }

    /// O4: fraction-space magnitude of the newest speed walk — the arc
    /// renders `avg/max` as a fraction, so the walk's visual size is its GHz
    /// delta over the rated max. An unknown/invalid max stays conservative
    /// (infinite → the walk tier arms, F7 behavior).
    fn walk_fraction_delta(&self) -> f32 {
        match self.max_freq_ghz {
            Some(max) if max.is_finite() && max > 0.0 => (self.speed.delta() / max).abs(),
            _ => f32::INFINITY,
        }
    }

    /// O4: `true` while the speed walk is moving **and** wide enough to cross
    /// at least one speed tick — below one [`SPEED_TICK_FRACTION`] step the
    /// boundary sweep is under the arc's own 76-tick quantization (no
    /// perceivable motion), so it schedules no walk-tier frames.
    fn speed_walk_is_visible(&self, now_ms: u64) -> bool {
        self.speed.is_walking(now_ms) && self.walk_fraction_delta() >= SPEED_TICK_FRACTION
    }

    /// F7/O4: the earliest instant any primitive still changes the rendered
    /// frame — the visible speed-walk completion, the last visible core-ease
    /// end, or the last fade end. `None` when everything is settled or below
    /// the visual delta floor (no repaint needed).
    pub fn next_event_ms(&self, now_ms: u64) -> Option<u64> {
        let mut next: Option<u64> = None;
        let mut earliest = |t: u64| next = Some(next.map_or(t, |n| n.min(t)));
        if self.speed_walk_is_visible(now_ms) {
            if let Some(end) = self.speed.settles_at() {
                earliest(end);
            }
        }
        for ease in &self.cores {
            if self.ease_is_visible(ease, now_ms) {
                earliest(ease.ends_at_ms());
            }
        }
        for fade in self.hist_fades.iter().chain(self.temp_fades.iter()) {
            if fade.is_active(now_ms) {
                if let Some(end) = fade.ends_at_ms() {
                    earliest(end);
                }
            }
        }
        next
    }

    /// F7/O4: the live-mode repaint delay for this frame — the fastest moving
    /// tier wins ([`EASE_REPAINT_MS`] visible core ease → [`WALK_REPAINT_MS`]
    /// visible speed walk → [`FADE_REPAINT_MS`] fades), snapped to an event
    /// landing sooner so final states render exactly on time. O4 dirty-gates
    /// sub-visual moves (stable cores, sub-tick walks), so a calm 600ms
    /// cadence collapses to arrival + fade-tier frames instead of re-arming
    /// the full tier stack on every sample. `None` when nothing visibly
    /// moves: the app sleeps until the poller's `request_repaint` lands the
    /// next sample (F1 measured the old fixed 33ms re-arm at 100% duty).
    pub fn repaint_step_ms(&self, now_ms: u64) -> Option<u64> {
        let ease_active = self
            .cores
            .iter()
            .any(|ease| self.ease_is_visible(ease, now_ms));
        let walk_active = self.speed_walk_is_visible(now_ms);
        let fade_active = self
            .hist_fades
            .iter()
            .chain(self.temp_fades.iter())
            .any(|fade| fade.is_active(now_ms));
        let tier = if ease_active {
            EASE_REPAINT_MS
        } else if walk_active {
            WALK_REPAINT_MS
        } else if fade_active {
            FADE_REPAINT_MS
        } else {
            return None;
        };
        let event = self.next_event_ms(now_ms)?;
        Some(event.saturating_sub(now_ms).clamp(1, tier))
    }
}

/// Per-frame inputs for the CPU dial paint, bundled as a struct to keep
/// [`paint`] under the workspace `too_many_arguments` lint (T24).
pub struct CpuPaint<'a> {
    /// egui context for text layout (readout + curved GHz label).
    pub ctx: &'a egui::Context,
    /// Painter clipped to the widget rect.
    pub painter: &'a Painter,
    /// Widget rect on the lattice.
    pub rect: Rect,
    /// The frame's CPU telemetry sample.
    pub snapshot: &'a ott_core::CpuSnapshot,
    /// Rolling history state (samples + write-head slots).
    pub history: &'a CpuHistory,
    /// T20 motion state (speed interpolation, core ease, fade clocks).
    pub anims: &'a CpuAnims,
    /// Animation clock for this frame (wall clock live, virtual headless).
    pub now_ms: u64,
}

/// Shared paint inputs for the two slot-ring widgets (history bars + temp
/// dots): canvas geometry, write-head slot, per-slot fade clocks, and the
/// animation clock they evaluate at.
pub(super) struct SlotRing<'a> {
    /// Painter clipped to the widget rect.
    pub painter: &'a Painter,
    /// Dial center.
    pub center: Pos2,
    /// Dial radius `r`.
    pub radius: f32,
    /// Fixed slot the rotating write head last wrote (v1 `newestSlot`).
    pub newest_slot: usize,
    /// Per-slot fade clocks, indexed like ring slots.
    pub fades: &'a [FadeOut],
    /// Animation clock for this frame.
    pub now_ms: u64,
}

/// Paint the CPU annulus into `rect` (read-only w.r.t. history: the caller
/// pushes new samples when fresh telemetry arrives, not on repaints).
pub fn paint(frame: CpuPaint<'_>) {
    let CpuPaint {
        ctx,
        painter,
        rect,
        snapshot,
        history,
        anims,
        now_ms,
    } = frame;
    let dial = dial_geometry(rect);
    let center = dial.center;
    let radius = dial.radius;

    let history_ring = SlotRing {
        painter,
        center,
        radius,
        newest_slot: history.newest_slot(),
        fades: &anims.hist_fades,
        now_ms,
    };
    paint_history_ring(&history_ring, &history.samples());
    paint_speed_arc(
        painter,
        center,
        radius,
        anims.speed_fraction(snapshot.max_freq_ghz, now_ms),
    );
    paint_speed_label(ctx, painter, center, radius, snapshot);
    paint_core_annulus(painter, center, radius, &anims.eased_cores(now_ms));
    let temp_ring = SlotRing {
        painter,
        center,
        radius,
        newest_slot: history.temp_newest_slot(),
        fades: &anims.temp_fades,
        now_ms,
    };
    paint_temp_orbit(&temp_ring, &history.temps());
    paint_readout(ctx, painter, center, radius, snapshot);
}

/// The dial canvas inside a widget rect: center and instrument radius `r`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DialGeometry {
    /// Dial center (the rect center — the §4.2 content inset is symmetric).
    pub center: Pos2,
    /// Instrument radius `r` in points (v1 `r = 145` in the 300px viewBox).
    pub radius: f32,
}

/// Dial canvas geometry for a widget rect: scaled by the v1 `r = 145 /
/// viewBox 300` ratio inside the §4.2 content box.
fn dial_geometry(rect: Rect) -> DialGeometry {
    let content = Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    );
    let side = content.width().min(content.height());
    DialGeometry {
        center: rect.center(),
        radius: (side * VIEWBOX_RADIUS / VIEWBOX).max(12.0),
    }
}

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod speed_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutil;
