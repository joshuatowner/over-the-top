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

pub use cores::{
    core_wedges, CoreWedge, CORE_FRAME_STROKE, CORE_INNER_FRACTION, CORE_OUTER_FRACTION,
};
pub use history::{
    compass_ticks, history_bars, history_guide_circles, CompassTick, HistoryBar, COMPASS_TICKS,
    FADE_KEEP, HISTORY_INNER_FRACTION, HISTORY_OUTER_FRACTION,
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

use crate::anim::{EaseValue, FadeOut, LinearInterpolator};

use self::cores::{clamp_usage, paint_core_annulus};
use self::history::{paint_history_ring, HIST_FADE_OFFSET};
use self::readout::paint_readout;
use self::speed::{paint_speed_arc, paint_speed_label};
use self::temp::{paint_temp_orbit, TEMP_FADE_OFFSET};

/// Number of samples retained in the history ring (and history bars, §5.1).
pub const HISTORY_SAMPLES: usize = 60;
/// Dots in the temp orbit (one per sample; the oldest is replaced).
pub const TEMP_SLOTS: usize = 12;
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
/// outside the draw path so history persists across frames.
#[derive(Debug, Clone)]
pub struct CpuHistory {
    samples: RingBuffer<f32>,
    /// Per-sample temps for the orbit (newest replaces the oldest).
    temps: RingBuffer<Option<f32>>,
    /// Total samples pushed since creation — the v1 write-head counter
    /// (`bars.tsx` `currentIndex`): slot 0 at 3 o'clock, the head advancing
    /// clockwise one slot per sample.
    push_count: u64,
}

impl Default for CpuHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuHistory {
    /// Create an empty history.
    pub fn new() -> Self {
        Self {
            samples: RingBuffer::with_capacity(HISTORY_SAMPLES),
            temps: RingBuffer::with_capacity(TEMP_SLOTS),
            push_count: 0,
        }
    }

    /// Push a new 0.0..=1.0 CPU sample and its temp reading.
    pub fn push(&mut self, overall: f32, temp: TempReading) {
        self.samples.push(overall.clamp(0.0, 1.0));
        self.temps.push(temp.celsius().filter(|c| c.is_finite()));
        self.push_count = self.push_count.wrapping_add(1);
    }

    /// Slot the **next** pushed sample will occupy (v1 `currentIndex` after
    /// the advance), wrapping at [`HISTORY_SAMPLES`].
    pub fn next_slot(&self) -> usize {
        (self.push_count % HISTORY_SAMPLES as u64) as usize
    }

    /// Fixed angular slot the **newest** buffered sample occupies — one slot
    /// behind the head (v1 writes `barValues[currentIndex]` before advancing).
    pub fn newest_slot(&self) -> usize {
        self.push_count
            .checked_sub(1)
            .map(|p| (p % HISTORY_SAMPLES as u64) as usize)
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

    /// Chronological samples (oldest → newest). Copies out; cheap (≤60 f32).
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
    /// v1 `CpuSpeedGraph.speedLinear`: lagged linear speed interpolation.
    speed: LinearInterpolator,
    /// One 250ms ease per core wedge (grows with the core count).
    cores: Vec<EaseValue>,
    /// One 5s fade clock per history-ring slot (v1 `barValues[].fading`).
    hist_fades: Vec<FadeOut>,
    /// One 5s fade clock per temp-orbit slot (v1 `newFades[]`).
    temp_fades: Vec<FadeOut>,
}

impl Default for CpuAnims {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuAnims {
    /// A fresh animation state: nothing interpolated, no cores, no fades.
    pub fn new() -> Self {
        Self {
            speed: LinearInterpolator::new(),
            cores: Vec::new(),
            hist_fades: vec![FadeOut::new(); HISTORY_SAMPLES],
            temp_fades: vec![FadeOut::new(); TEMP_SLOTS],
        }
    }

    /// Consume one pushed sample (v1's observable delivery): feed the speed
    /// interpolator, retarget the core eases, and clear/flag the per-slot
    /// fade clocks (v1 `updateUsage`).
    pub fn on_push(&mut self, write_slot: usize, cpu: &ott_core::CpuSnapshot, now_ms: u64) {
        // v1 interpolates the raw speed; unknown frequencies keep the last
        // interpolation state instead of poisoning the walk.
        if let Some(avg) = cpu.avg_freq_ghz.filter(|v| v.is_finite()) {
            self.speed.update(avg, now_ms);
        }
        self.cores.resize(cpu.per_core.len(), EaseValue::new());
        for (ease, &usage) in self.cores.iter_mut().zip(cpu.per_core.iter()) {
            ease.retarget(clamp_usage(usage), now_ms);
        }
        let slot = write_slot % HISTORY_SAMPLES;
        self.hist_fades[slot].reset();
        self.hist_fades[(slot + HIST_FADE_OFFSET) % HISTORY_SAMPLES].start(now_ms);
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

    /// `true` while any primitive is still moving at `now_ms` — gates the
    /// live-mode repaint scheduling so the motion advances between polls.
    pub fn animating(&self, now_ms: u64) -> bool {
        !self.speed.is_settled(now_ms)
            || self.cores.iter().any(|ease| !ease.is_settled(now_ms))
            || self.hist_fades.iter().any(|f| f.is_active(now_ms))
            || self.temp_fades.iter().any(|f| f.is_active(now_ms))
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
mod testutil {
    use crate::anim::{FadeOut, HEADLESS_TICK_MS};

    use super::CpuAnims;

    /// Fade-clock array with nothing flagged (every slot fully visible).
    pub(super) fn no_fades(n: usize) -> Vec<FadeOut> {
        vec![FadeOut::new(); n]
    }

    /// Drive `anims` with `pushes` synthetic samples on the deterministic
    /// headless tick (ms per push), returning the clock value after the run.
    pub(super) fn push_preseeded(anims: &mut CpuAnims, pushes: usize) -> u64 {
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        for p in 0..pushes {
            anims.on_push(p, &zeroed, p as u64 * HEADLESS_TICK_MS);
        }
        pushes as u64 * HEADLESS_TICK_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_pushes_and_keeps_order() {
        let mut h = CpuHistory::new();
        h.push(0.1, TempReading::Celsius(55.0));
        h.push(0.9, TempReading::Unavailable);
        assert_eq!(h.samples().len(), 2);
        assert!((h.samples()[0] - 0.1).abs() < f32::EPSILON);
        assert!((h.samples()[1] - 0.9).abs() < f32::EPSILON);
        // Per-sample temps ride along for the T12 temp orbit.
        assert_eq!(h.temps(), vec![Some(55.0), None]);
    }

    #[test]
    fn history_clamps_values() {
        let mut h = CpuHistory::new();
        h.push(1.5, TempReading::Unavailable);
        h.push(-0.2, TempReading::Unavailable);
        assert!((h.samples()[0] - 1.0).abs() < f32::EPSILON);
        assert!((h.samples()[1] - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn history_caps_at_sixty_samples() {
        let mut h = CpuHistory::new();
        for i in 0..100 {
            h.push(i as f32 / 100.0, TempReading::Unavailable);
        }
        assert_eq!(h.samples().len(), HISTORY_SAMPLES);
        // Oldest retained sample is the 41st push.
        assert!((h.samples()[0] - 0.40).abs() < f32::EPSILON);
    }

    #[test]
    fn dial_geometry_applies_the_content_inset() {
        // 300×300 widget rect → 280×276 content box (§4.2 inset) → the v1
        // r=145/300 viewBox ratio scaled to the content side.
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(300.0, 300.0));
        let dial = dial_geometry(rect);
        assert!((dial.center.x - 150.0).abs() < 1e-4);
        assert!((dial.center.y - 150.0).abs() < 1e-4);
        assert!((dial.radius - 145.0 * 276.0 / 300.0).abs() < 1e-3);
    }
}
