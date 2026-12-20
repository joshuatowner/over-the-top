//! CPU widget: the v1 concentric precision-instrument dial (`SPEC.md` §5.1).
//!
//! T9 landed the outer history ring: 60 usage-scaled radial bars over a
//! 72-tick compass backdrop with concentric guide circles. T17 aligns the
//! ring with v1 `bars.tsx`: a `3·r/145` inset on both band edges (100% spikes
//! never overdraw the guides), the hidden outer guide circle (v1 modern theme
//! `display: none`), and v1's fixed angular slots + rotating write head
//! advancing clockwise from 3 o'clock — the slot a quarter of the ring ahead
//! fades out to `0` alpha. T10 lands the 270° speed arc: 76 radial tick lines on the
//! `0.65r → 0.75r` band, white up to the avg/max frequency fraction and
//! gray beyond. T11 lands the per-core annulus: N usage-scaled white pie
//! wedges on the `0.4r → 0.6r` band (v1 `CpuCoreUsageGraph`), separated by
//! 4px background-colored frame strokes plus mid-radius and boundary guide
//! circles. T12 lands the temp orbit: 12 dots on the `0.3r` ring (the v1
//! inverted 0.2r–0.4r band midpoint), white→`#FF0000` over 80–100°C, fading
//! past half an orbit and gracefully absent for unavailable samples. T18
//! aligns the orbit with v1 `temperature/index.tsx`: 12 fixed angular slots
//! starting at 3 o'clock with a rotating write head advancing clockwise —
//! the slot half an orbit ahead fades out to `0` alpha. T13
//! lands the center readout: the integer overall usage in 30px Exo Light
//! above the 12px Exo Bold `CPU` title, at v1's `(cx, cy-5)` / `(cx, cy+20)`
//! viewBox offsets scaled with the dial. T14 lands the curved bottom GHz
//! label: `"{cur:.2} GHz / {max:.2} GHz"` per-glyph `TextShape`s rotated to
//! the tangent of the `0.7r` bottom arc, filling the speed arc's reserved
//! 6-o'clock gap exactly like v1's `SpeedLabel` `textPath`. T20 lands the
//! motion layer (`crate::anim`): the speed fraction rides v1's lagged
//! [`LinearInterpolator`](crate::anim::LinearInterpolator), the per-core
//! wedges ease over v1's 250ms `ease-in-out`, and the history/temp fade
//! clocks are v1's 5s wall-clock `fadeOut` — driven by the caller's `now_ms`
//! (wall clock in live mode with `request_repaint_after` scheduling, frozen
//! virtual tick in headless snapshots).
//!
//! Monochrome only (T7): foregrounds are `PRIMARY` white or gray guide
//! tiers on the `#242424` canvas.

use eframe::egui::accesskit;
use eframe::egui::epaint::{CircleShape, Mesh, PathShape, PathStroke, TextShape};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use ott_core::{RingBuffer, TempReading};

use crate::anim::{EaseValue, FadeOut, LinearInterpolator};
use crate::theme;

/// Number of samples retained in the history ring (and history bars, §5.1).
pub const HISTORY_SAMPLES: usize = 60;
/// Dots in the temp orbit (one per sample; the oldest is replaced).
pub const TEMP_SLOTS: usize = 12;
/// Radial graduation ticks behind the history ring (every 5°, §5.1).
pub const COMPASS_TICKS: usize = 72;
/// History samples kept at full opacity; older bars fade out (§5.1: bars
/// older than the most recent 45 samples fade to transparent).
pub const FADE_KEEP: usize = 45;
/// v1 `bars.tsx` `beginFadeIndex = numBars·0.25 + currentIndex`: on every
/// push the slot that starts its 5s fade sits a quarter of the ring ahead of
/// the write head — i.e. `HISTORY_SAMPLES - FADE_KEEP` = 15 slots past it
/// (the sample 45 samples old).
const HIST_FADE_OFFSET: usize = HISTORY_SAMPLES - FADE_KEEP;
/// History-ring band as fractions of the dial radius (`0.8r → r`, §5.1).
pub const HISTORY_INNER_FRACTION: f32 = 0.8;
pub const HISTORY_OUTER_FRACTION: f32 = 1.0;
/// v1 `bars.tsx` render inset: `padding = 3` viewBox units pulled from
/// **both** band edges (`innerRadius + 3` / `outerRadius - 3`), so a 100%
/// spike never overdraws the guide circles or the `CPU_DIVIDER` inner
/// boundary; scaled with the dial radius like the core-bar inset.
const HISTORY_BAR_INSET_VIEWBOX: f32 = 3.0;
/// Speed-arc band as fractions of the dial radius (`0.65r → 0.75r`, §5.1).
pub const SPEED_INNER_FRACTION: f32 = 0.65;
pub const SPEED_OUTER_FRACTION: f32 = 0.75;
/// Radial tick lines of the speed arc: 75 segments → 76 ticks (§5.1).
pub const SPEED_SEGMENTS: usize = 75;
pub const SPEED_TICKS: usize = SPEED_SEGMENTS + 1;
/// Speed-arc sweep: 270° from `0.75π` to `2.25π` (v1 `CpuSpeedGraph`); the
/// remaining 90° gap sits at 6 o'clock, where the curved GHz label lands (T14).
pub const SPEED_START_ANGLE: f32 = 0.75 * std::f32::consts::PI;
pub const SPEED_END_ANGLE: f32 = 2.25 * std::f32::consts::PI;
/// Speed-label arc radius as a fraction of `r`: the speed band midpoint
/// `(0.65r + 0.75r) / 2 = 0.7r` (SPEC §5.1 / v1 `SpeedLabel` path radius).
pub const SPEED_LABEL_FRACTION: f32 = 0.7;
/// v1 `.cpu-speed-label`: 12px Exo regular (weight normal) in the 300-unit
/// viewBox, scaled with the dial like the other readout runs.
const SPEED_LABEL_SIZE_VIEWBOX: f32 = 12.0;
/// 6 o'clock (screen-down) in the y-down angle convention: the midpoint of
/// the speed arc's 90° gap, where the curved label is centered.
const LABEL_BOTTOM_ANGLE: f32 = 0.5 * std::f32::consts::PI;
/// Per-core annulus band as fractions of the dial radius (`0.4r → 0.6r`, §5.1).
pub const CORE_INNER_FRACTION: f32 = 0.4;
pub const CORE_OUTER_FRACTION: f32 = 0.6;
/// v1 insets the per-core bars ±2 viewBox units from the band edges
/// (`cores/index.tsx` `innerRadius + 2` / `outerRadius - 2`); scaled with the
/// dial so the inset stays proportional at any widget size.
const CORE_BAR_INSET_VIEWBOX: f32 = 2.0;
/// v1 `.cpu-cores-frame-segment`: 4px **background**-colored strokes are the
/// negative-space separators between per-core wedges (not borders, §3.3).
pub const CORE_FRAME_STROKE: f32 = 4.0;
/// Temperature-orbit band as fractions of the dial radius. v1 passes the
/// band *inverted* (`innerRadius: r * 0.4, outerRadius: r * 0.2` —
/// `cpu/graph/index.tsx`) and rides the dot ring at its midpoint (§5.1).
pub const TEMP_ORBIT_INNER_FRACTION: f32 = 0.2;
pub const TEMP_ORBIT_OUTER_FRACTION: f32 = 0.4;
/// Temperature-orbit dot-ring radius as a fraction of `r`: the band midpoint
/// `(0.2r + 0.4r) / 2 = 0.3r` (SPEC §5.1).
pub const TEMP_ORBIT_FRACTION: f32 = 0.3;
/// v1 `MIN_TEMP_RED` / `MAX_TEMP_RED` (`temperature/index.tsx`): the
/// `WHITE_RED_GRADIENT` dot color spans 80–100°C.
const TEMP_GRADIENT_MIN_C: f32 = 80.0;
const TEMP_GRADIENT_MAX_C: f32 = 100.0;
/// v1 dot radius `r: 2` in viewBox units, scaled with the dial (like the
/// core-bar inset) so proportions hold at any widget size.
const TEMP_DOT_RADIUS_VIEWBOX: f32 = 2.0;
/// Half an orbit (v1 `temperature/index.tsx` flags the slot
/// `currentIndex + 0.5·numDots` for `fadeOut`): dots aged this many samples
/// or older are flagged and ramp toward 0 alpha as the write head approaches
/// their slot.
const TEMP_FADE_KEEP: usize = TEMP_SLOTS / 2;
/// v1 `temperature/index.tsx` `newFades[currentIndex + 0.5·numDots]`: on
/// every push the orbit slot that starts its 5s fade sits half an orbit
/// ahead of the write head — `TEMP_FADE_KEEP` = 6 slots past it.
const TEMP_FADE_OFFSET: usize = TEMP_FADE_KEEP;
/// v1 `anglePadding`: angular inset on each side of every history bar.
const BAR_ANGLE_PADDING: f32 = 0.005;
/// Arc samples per history-bar edge (keeps chord sagitta sub-pixel).
const BAR_ARC_STEPS: usize = 4;
/// v1 dial canvas: `viewBox 0 0 300 300` with `r = 145` (`cpu/graph/index.tsx`).
const VIEWBOX: f32 = 300.0;
const VIEWBOX_RADIUS: f32 = 145.0;
/// v1 `Widget.getContentSize` inset (§4.2): the content box is the pixel
/// rect minus 20px width / 24px height; the dial draws inside it, centered.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
/// Angular step for wedge arc sampling: keeps the chord sagitta of the
/// annulus-sector sub-intervals sub-pixel at instrument scale (cf. T9 bars).
const WEDGE_ARC_STEP: f32 = 0.05;
/// Half-width of the wedge fill's anti-aliasing feather, mirroring epaint's
/// filled-path feathering (`TessellationOptions::feathering_size_in_pixels`
/// defaults to `1.0`, and `fill_closed_path` offsets each outline point by
/// `0.5 · feathering` on either side).
const WEDGE_FEATHER: f32 = 0.5;

/// Rolling CPU usage + temperature history for the dial widget.
///
/// Kept outside the widget draw function so history persists across frames.
/// The **app** pushes a sample only when a new telemetry snapshot arrives
/// (never on plain repaints); painting is read-only.
#[derive(Debug, Clone)]
pub struct CpuHistory {
    samples: RingBuffer<f32>,
    /// Per-sample temps for the orbit (newest replaces the oldest).
    temps: RingBuffer<Option<f32>>,
    /// Total samples pushed since creation — the v1 write-head counter
    /// (`bars.tsx` `currentIndex`): the head writes slot
    /// `push_count % HISTORY_SAMPLES`, starting at slot 0 (3 o'clock) and
    /// advancing clockwise one slot per sample.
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
    /// the advance): slot 0 sits at 3 o'clock and the head advances clockwise
    /// one slot per sample, wrapping at [`HISTORY_SAMPLES`].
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

    /// Slot the **next** pushed temp sample will occupy (v1
    /// `CpuTemperatureGraph.updateUsage` `currentIndex` after the advance):
    /// slot 0 sits at 3 o'clock and the orbit head advances clockwise one
    /// slot per sample, wrapping at [`TEMP_SLOTS`]. The orbit head shares the
    /// history head's push count — v1's `bars.tsx` and `temperature/index.tsx`
    /// both watch the same telemetry stream, one slot per sample.
    pub fn temp_next_slot(&self) -> usize {
        (self.push_count % TEMP_SLOTS as u64) as usize
    }

    /// Fixed angular slot the **newest** buffered temp sample occupies — one
    /// slot behind the orbit head (v1 writes `temperatures[currentIndex]`
    /// before advancing).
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

/// Wall-clock animation state for the dial (T20): v1's three motion
/// primitives applied to the CPU instrument — the lagged linear speed
/// interpolation ([`LinearInterpolator`], v1
/// `linearInterpolatedObservable.ts`), the 250ms `ease-in-out` per-core
/// bar easing ([`EaseValue`], v1 `.cpu-cores-bar`), and the per-slot 5s
/// `fadeOut` clocks ([`FadeOut`], v1 `.cpu-fade-out`).
///
/// Updated **once per pushed sample** (never on plain repaints, mirroring
/// v1's observable stream) and read at paint time through the caller's
/// `now_ms`: the wall clock in live/demo-driven frames, the frozen
/// [`HEADLESS_TICK_MS`](crate::anim::HEADLESS_TICK_MS) virtual tick in
/// headless snapshots (deterministic).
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
    /// interpolator, retarget the per-core eases, and run v1's fade flagging
    /// — the written slot clears its fade (`fading: false` in
    /// `updateUsage`) and the slot [`HIST_FADE_OFFSET`] / [`TEMP_FADE_OFFSET`]
    /// slots ahead of the head starts its 5s fade (`beginFadeIndex` /
    /// `newFades[currentIndex + 0.5·numDots]`).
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

    /// Speed-arc fraction for this frame: the lagged interpolated average
    /// frequency over the max (v1 `currentSpeedLinear / maxSpeed`). Unknown
    /// or non-finite inputs degrade to 0.0 like [`speed_fraction`].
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
    /// live-mode `ctx.request_repaint_after` scheduling so the ease/fade/
    /// interpolation actually advance between polls.
    pub fn animating(&self, now_ms: u64) -> bool {
        !self.speed.is_settled(now_ms)
            || self.cores.iter().any(|ease| !ease.is_settled(now_ms))
            || self.hist_fades.iter().any(|f| f.is_active(now_ms))
            || self.temp_fades.iter().any(|f| f.is_active(now_ms))
    }
}

/// Paint the CPU annulus into `rect` (read-only w.r.t. history: the caller
/// pushes new samples when fresh telemetry arrives, not on repaints).
///
/// `anims` carries the T20 motion state (lagged speed interpolation, eased
/// per-core wedges, 5s fade clocks) and `now_ms` is the animation clock the
/// caller evaluates it at — the wall clock in live mode, the frozen virtual
/// tick in headless snapshots.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &ott_core::CpuSnapshot,
    history: &CpuHistory,
    anims: &CpuAnims,
    now_ms: u64,
) {
    let dial = dial_geometry(rect);
    let center = dial.center;
    let radius = dial.radius;

    // T9/T17/T20: outer history ring — 60 usage-scaled bars on v1's fixed
    // angular slots over the compass backdrop, placed by the rotating write
    // head; bar alpha from the 5s per-slot fade clocks.
    paint_history_ring(
        painter,
        center,
        radius,
        &history.samples(),
        history.newest_slot(),
        &anims.hist_fades,
        now_ms,
    );
    // T10/T20: speed arc — 76 radial ticks on the 0.65r → 0.75r band over
    // the 270° sweep, white up to the lagged interpolated avg/max fraction.
    paint_speed_arc(
        painter,
        center,
        radius,
        anims.speed_fraction(snapshot.max_freq_ghz, now_ms),
    );
    // T14: curved bottom GHz label — per-glyph rotated TextShapes riding the
    // 0.7r bottom arc inside the speed arc's 6-o'clock gap (v1 `SpeedLabel`).
    paint_speed_label(ctx, painter, center, radius, snapshot);
    // T11/T20: per-core annulus — N usage-scaled white wedges on the 0.4r →
    // 0.6r band (250ms ease-in-out values), cut apart by 4px background-
    // colored frame strokes.
    paint_core_annulus(painter, center, radius, &anims.eased_cores(now_ms));
    // T12/T18/T20: temp orbit — 12 dots on v1's fixed angular slots of the
    // 0.3r ring (white→#FF0000 over 80–100°C), placed by the rotating write
    // head; dot alpha from the 5s per-slot fade clocks; Unavailable samples
    // emit no dot (graceful absence).
    paint_temp_orbit(
        painter,
        center,
        radius,
        &history.temps(),
        history.temp_newest_slot(),
        &anims.temp_fades,
        now_ms,
    );
    // T13: center readout — integer usage + `CPU` title at the dial center.
    paint_readout(ctx, painter, center, radius, snapshot);
}

// ---------------------------------------------------------------------------
// Dial geometry (pure, unit-testable — SPEC §4.2 / §5.1)
// ---------------------------------------------------------------------------

/// The dial canvas inside a widget rect: center and instrument radius `r`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DialGeometry {
    /// Dial center (the rect center — the §4.2 content inset is symmetric).
    pub center: Pos2,
    /// Instrument radius `r` in points (v1 `r = 145` in the 300px viewBox).
    pub radius: f32,
}

/// Dial canvas geometry for a widget rect: the dial draws inside the §4.2
/// content box (pixel rect − 20px width / −24px height), centered, scaled by
/// the v1 `r = 145 / viewBox 300` ratio.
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

/// One history-bar sector: pure geometry so the ring is unit-testable
/// without a GPU (SPEC §6.3 dial assertions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryBar {
    /// Fixed angular slot this bar occupies (v1 `barValues` index; slot 0 =
    /// 3 o'clock, slots advance clockwise).
    pub slot: usize,
    /// Sector angles (radians; 0 = 3 o'clock, clockwise on screen).
    pub start: f32,
    pub end: f32,
    /// Inset band inner radius (`0.8r + inset`) and the usage-scaled fill
    /// outer radius (≤ `r - inset`).
    pub inner: f32,
    pub fill_outer: f32,
    /// Sample usage (0.0..=1.0) and fade alpha (1.0 while young).
    pub usage: f32,
    pub alpha: f32,
}

/// The history-bar sectors for `samples` (oldest → newest), one per sample,
/// placed on v1's fixed angular slots by the rotating write head.
///
/// v1 `bars.tsx` keeps `numBars` fixed slots — slot `i` spans
/// `[2πi/N, 2π(i+1)/N] ± anglePadding`, slot 0 at 3 o'clock — and a write
/// head that advances one slot clockwise per sample. `newest_slot` is the
/// fixed slot the newest sample occupies (the head's previous position);
/// older samples trail counter-clockwise one slot each. Bar alpha comes from
/// the per-slot 5s fade clocks (T20): a slot flagged a quarter ring ahead of
/// the head ramps 1 → 0 over [`FADE_DURATION_MS`](crate::anim::FADE_DURATION_MS)
/// of the caller's clock and stays at 0 (`forwards`) until the head rewrites
/// the slot.
pub fn history_bars(
    r: f32,
    samples: &[f32],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) -> Vec<HistoryBar> {
    // v1 insets the bars `padding = 3` viewBox units from BOTH band edges,
    // so a 100% spike never overdraws the guide circles or CPU_DIVIDER.
    let inset = history_bar_inset(r);
    let inner = HISTORY_INNER_FRACTION * r + inset;
    let outer = HISTORY_OUTER_FRACTION * r - inset;
    let band = outer - inner;
    let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
    let n = samples.len();
    (0..n)
        .map(|i| {
            let age = n - 1 - i;
            let slot =
                (newest_slot as isize - age as isize).rem_euclid(HISTORY_SAMPLES as isize) as usize;
            let usage = samples[i].clamp(0.0, 1.0);
            HistoryBar {
                slot,
                start: seg * slot as f32 + BAR_ANGLE_PADDING,
                end: seg * (slot as f32 + 1.0) - BAR_ANGLE_PADDING,
                inner,
                fill_outer: inner + band * usage,
                usage,
                alpha: fades[slot].alpha_at(now_ms),
            }
        })
        .collect()
}

/// The ±3 viewBox-unit history-bar inset (v1 `bars.tsx` `padding = 3`),
/// scaled with the dial radius so proportions hold at any widget size.
fn history_bar_inset(r: f32) -> f32 {
    HISTORY_BAR_INSET_VIEWBOX * r / VIEWBOX_RADIUS
}

/// One radial graduation tick of the compass backdrop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompassTick {
    /// Tick angle (radians; 0 = 3 o'clock, clockwise on screen).
    pub angle: f32,
    /// Inner/outer ends of the tick line (outer is always the band edge `r`).
    pub inner: f32,
    pub outer: f32,
    /// Every 3rd tick is a longer, brighter major graduation.
    pub major: bool,
}

/// The 72-tick compass backdrop (SPEC §5.1 / v1 `CpuHistoryGraphBackground`):
/// a tick every 5°, every 3rd one a longer major tick starting at ¾ of the
/// band (minor ticks at ⅞).
pub fn compass_ticks(r: f32) -> Vec<CompassTick> {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = r - inner;
    let step = std::f32::consts::TAU / COMPASS_TICKS as f32;
    (0..COMPASS_TICKS)
        .map(|i| {
            let major = i % 3 == 0;
            let from_inner = if major { 0.75 } else { 0.875 };
            CompassTick {
                angle: step * i as f32,
                inner: inner + band * from_inner,
                outer: r,
                major,
            }
        })
        .collect()
}

/// Concentric guide circles of the history ring (SPEC §5.1 / v1
/// `CpuHistoryGraphBackground`): inner `CPU_DIVIDER` boundary plus the
/// quarter- and half-band `GUIDE_SECONDARY` guides. The outer boundary
/// circle is **hidden** — the active v1 `modern` theme sets
/// `.cpu-history-background-outer { display: none }` (T17).
pub fn history_guide_circles(r: f32) -> [(f32, Color32); 3] {
    let inner = HISTORY_INNER_FRACTION * r;
    let band = r - inner;
    [
        (inner, theme::CPU_DIVIDER),
        (inner + band * 0.25, theme::GUIDE_SECONDARY),
        (inner + band * 0.5, theme::GUIDE_SECONDARY),
    ]
}

/// One radial tick line of the speed-arc band (SPEC §5.1 / v1 `SpeedBar`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedTick {
    /// Tick angle (radians; 0 = 3 o'clock, clockwise on screen).
    pub angle: f32,
    /// Inner/outer ends of the 1px tick line (`0.65r` / `0.75r`).
    pub inner: f32,
    pub outer: f32,
    /// Position along the 270° sweep (`i / 75`).
    pub percent: f32,
    /// White when `percent` is at or below the speed fraction, gray beyond.
    pub active: bool,
}

/// The 76 radial ticks of the speed arc (SPEC §5.1 / v1 `CpuSpeedGraph`):
/// 75 segments evenly spaced over the 270° sweep from `0.75π` to `2.25π`,
/// leaving the 90° gap centered at 6 o'clock. A tick is active (white) when
/// its `percent` is at or below `fraction` (v1 `percent <= speed/maxSpeed`).
pub fn speed_ticks(r: f32, fraction: f32) -> Vec<SpeedTick> {
    let inner = SPEED_INNER_FRACTION * r;
    let outer = SPEED_OUTER_FRACTION * r;
    let sweep = SPEED_END_ANGLE - SPEED_START_ANGLE;
    let fraction = fraction.clamp(0.0, 1.0);
    (0..=SPEED_SEGMENTS)
        .map(|i| {
            let percent = i as f32 / SPEED_SEGMENTS as f32;
            SpeedTick {
                angle: SPEED_START_ANGLE + percent * sweep,
                inner,
                outer,
                percent,
                active: percent <= fraction,
            }
        })
        .collect()
}

/// Speed fraction of the 270° sweep: `avg_freq_ghz / max_freq_ghz` clamped
/// to 0.0..=1.0. Unknown or nonsensical frequency pairs light nothing rather
/// than panicking (v1 renders no bars until both values exist).
pub fn speed_fraction(avg_freq_ghz: Option<f32>, max_freq_ghz: Option<f32>) -> f32 {
    match (avg_freq_ghz, max_freq_ghz) {
        (Some(avg), Some(max)) if avg.is_finite() && max.is_finite() && max > 0.0 => {
            (avg / max).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

// ---------------------------------------------------------------------------
// Curved bottom GHz label geometry (pure, unit-testable — SPEC §3.2 / §5.1 /
// v1 `SpeedLabel`: a `textPath` on the bottom half of the speed-band circle)
// ---------------------------------------------------------------------------

/// The v1 `.cpu-speed-label` string: `"{cur:.2} GHz / {max:.2} GHz"`
/// (SPEC §3.2, e.g. `2.40 GHz / 3.60 GHz`).
pub fn speed_label_text(current_ghz: f32, max_ghz: f32) -> String {
    format!("{current_ghz:.2} GHz / {max_ghz:.2} GHz")
}

/// One glyph placed on the curved bottom speed-label arc.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedGlyph {
    /// The character this shape renders. Whitespace occupies arc length but
    /// paints no ink (the paint loop skips it).
    pub chr: char,
    /// Arc angle of the glyph's baseline center (radians; 0 = 3 o'clock,
    /// clockwise on screen). 6 o'clock (the bottom) is `π/2`.
    pub angle: f32,
    /// `TextShape` rotation in clockwise radians: the arc tangent direction
    /// at [`Self::angle`] (zero at 6 o'clock, so the bottom glyph is upright
    /// and the run reads right-side-up around the bottom, like v1).
    pub rotation: f32,
    /// The arc point the glyph's baseline center lands on (`0.7r` from the
    /// dial center, on the speed band's mid-radius).
    pub anchor: Pos2,
    /// `TextShape` pivot (the rotation origin): placing the glyph's
    /// galley-local baseline center here and rotating by [`Self::rotation`]
    /// lands it exactly on [`Self::anchor`].
    pub pos: Pos2,
}

/// Place `text` along the bottom arc of radius [`SPEED_LABEL_FRACTION`]·`radius`
/// centered at `center`, centered on 6 o'clock (SPEC §5.1 / v1 `SpeedLabel`:
/// a `textPath` on the bottom half-circle with `startOffset: 50%`).
///
/// Each glyph rides the arc at the angle its advance midpoint maps to
/// (`arc_length = radius · angle`, reading left→right along the bottom), and
/// rotates to the arc tangent so the text stays right-side-up around 6
/// o'clock — v1's bottom-half path `M cx-ρ cy A ρ ρ 0 0 0 cx+ρ cy` drawn
/// per-glyph with `TextShape::angle`. Advances come from the laid-out galley,
/// so the run is optically centered on 6 o'clock at any dial size (font size
/// and `ρ` scale together with `r`).
pub fn speed_label_glyphs(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    text: &str,
    font: FontId,
) -> Vec<SpeedGlyph> {
    let rho = SPEED_LABEL_FRACTION * radius;
    if rho <= 0.0 || text.is_empty() {
        return Vec::new();
    }
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), theme::PRIMARY);
    let Some(row) = full.rows.first() else {
        return Vec::new();
    };
    let advances: Vec<f32> = row.row.glyphs.iter().map(|g| g.advance_width).collect();
    let total: f32 = advances.iter().sum();

    // Walking the string left→right walks the bottom arc counter-clockwise
    // from the viewer's left (screen-right is counter-clockwise from 6
    // o'clock in the y-down convention), so offsets subtract from π/2.
    let mut cursor = -total * 0.5;
    text.chars()
        .zip(&advances)
        .map(|(chr, &advance)| {
            let offset = cursor + advance * 0.5; // glyph center from text center
            cursor += advance;
            let angle = LABEL_BOTTOM_ANGLE - offset / rho;
            let rotation = angle - LABEL_BOTTOM_ANGLE;
            let anchor = radial(center, angle, rho);
            // This character's baseline center in its own single-glyph galley.
            let galley = painter.layout_no_wrap(chr.to_string(), font.clone(), theme::PRIMARY);
            let local = galley
                .rows
                .first()
                .and_then(|row| row.row.glyphs.first())
                .map(|g| Vec2::new(g.pos.x + g.advance_width * 0.5, g.pos.y))
                .unwrap_or(Vec2::ZERO);
            SpeedGlyph {
                chr,
                angle,
                rotation,
                anchor,
                // Rotate the galley-local baseline center onto the arc point.
                pos: anchor - rotate_cw(rotation, local),
            }
        })
        .collect()
}

/// Clockwise rotation of `v` by `angle` radians in the y-down screen
/// convention — the same matrix epaint applies to galley vertices around the
/// [`TextShape`] pivot (`emath::Rot2::from_angle`).
fn rotate_cw(angle: f32, v: Vec2) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(c * v.x - s * v.y, s * v.x + c * v.y)
}

/// Point at `angle` (0 = 3 o'clock, clockwise on screen) and `radius` from
/// `center`.
fn radial(center: Pos2, angle: f32, radius: f32) -> Pos2 {
    center + Vec2::new(angle.cos(), angle.sin()) * radius
}

// ---------------------------------------------------------------------------
// Per-core annulus geometry (pure, unit-testable — SPEC §5.1 / v1
// `CpuCoreUsageGraph` + `CpuCoreUsageGraphBar`)
// ---------------------------------------------------------------------------

/// One per-core annulus wedge: an angular slot on the `0.4r → 0.6r` band
/// whose white fill grows radially with the core's usage (v1 scales a filled
/// pie slice by `(inner + (outer-inner)·usage) / outer` about the center,
/// which is exactly an annulus-sector bar from the inset inner edge outward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoreWedge {
    /// Slot angles (radians; v1 `getStartAngle`/`getEndAngle`: no rotation,
    /// wedge `i` spans `[2π·i/N, 2π·(i+1)/N]`, 0 = 3 o'clock clockwise).
    pub start: f32,
    pub end: f32,
    /// Inset band inner radius (`0.4r + inset`); the fill never starts inside.
    pub inner: f32,
    /// Usage-scaled fill outer radius (≤ `0.6r - inset`).
    pub fill_outer: f32,
    /// Sanitized core usage (0.0..=1.0).
    pub usage: f32,
}

/// The ±2 viewBox-unit bar inset (SPEC §5.1: "bars inset ±2px"), scaled with
/// the dial radius so proportions hold at any widget size.
fn core_bar_inset(r: f32) -> f32 {
    CORE_BAR_INSET_VIEWBOX * r / VIEWBOX_RADIUS
}

/// Clamp a raw per-core usage into 0.0..=1.0; non-finite samples read as 0
/// (an idle core) instead of poisoning the fill geometry.
fn clamp_usage(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The N per-core wedges for `per_core`, one wedge per core.
///
/// Wedge `i` owns the angular slot `[2π·i/N, 2π·(i+1)/N]` (v1
/// `getStartAngle`/`getEndAngle`, no rotation) and its white fill grows from
/// the inset inner edge (`0.4r + inset`) outward to `0.4r + inset +
/// band·usage`, never past the inset outer edge (`0.6r - inset`) — the v1
/// "radial bar per core" effect, strictly inside the `0.4r → 0.6r` band.
pub fn core_wedges(r: f32, per_core: &[f32]) -> Vec<CoreWedge> {
    let inset = core_bar_inset(r);
    let inner = CORE_INNER_FRACTION * r + inset;
    let outer = CORE_OUTER_FRACTION * r - inset;
    let n = per_core.len().max(1) as f32;
    let seg = std::f32::consts::TAU / n;
    per_core
        .iter()
        .enumerate()
        .map(|(i, &core)| {
            let usage = clamp_usage(core);
            CoreWedge {
                start: seg * i as f32,
                end: seg * (i as f32 + 1.0),
                inner,
                fill_outer: inner + (outer - inner) * usage,
                usage,
            }
        })
        .collect()
}

/// Shared boundary vertices of one wedge's filled annulus sector: the inner
/// arc (`start → end`) followed by the usage-scaled fill-outer arc
/// (`end → start`), each arc sampled at ≤ [`WEDGE_ARC_STEP`] radians so the
/// chord sagitta stays sub-pixel. Adjacent sub-intervals reference the *same*
/// vertices, so the whole wedge rasterizes from a single mesh with zero
/// internal anti-aliased edges — the per-quad `PathShape` hairline seams
/// (epaint feathering each separate shape's shared edge) are gone.
fn wedge_outline(center: Pos2, wedge: &CoreWedge) -> Vec<Pos2> {
    let span = wedge.end - wedge.start;
    let steps = ((span / WEDGE_ARC_STEP).ceil() as usize).clamp(1, 256);
    let mut points = Vec::with_capacity(2 * (steps + 1));
    for k in 0..=steps {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            wedge.inner,
        ));
    }
    for k in (0..=steps).rev() {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            wedge.fill_outer,
        ));
    }
    points
}

/// Outward unit normal of the closed outline at vertex `i`: the miter-averaged
/// perpendicular of the two adjacent edges, signed by the loop's winding so it
/// always points out of the wedge (reflex inner-arc vertices included — the
/// outward normal there points toward the dial center, into the hole).
fn outline_normals(outline: &[Pos2]) -> Vec<Vec2> {
    let n = outline.len();
    let mut area = 0.0;
    for i in 0..n {
        let p = outline[i];
        let q = outline[(i + 1) % n];
        area += p.x * q.y - q.x * p.y;
    }
    // Screen coords (y-down): a negatively signed area means the outward edge
    // perpendicular of `(dx, dy)` is `(-dy, dx)`; flip for the other winding.
    let sign = if area < 0.0 { 1.0 } else { -1.0 };
    let edge = |i: usize| {
        let d = outline[(i + 1) % n] - outline[i];
        let len = d.length();
        if len <= f32::EPSILON {
            Vec2::ZERO
        } else {
            Vec2::new(-d.y, d.x) * (sign / len)
        }
    };
    (0..n)
        .map(|i| {
            let m = edge((i + n - 1) % n) + edge(i);
            let len = m.length();
            if len <= f32::EPSILON {
                edge(i)
            } else {
                m / len
            }
        })
        .collect()
}

/// One seamless triangle mesh per wedge:
/// 1. an exact annulus-sector triangle strip — two triangles per angular
///    sub-interval over the shared [`wedge_outline`] vertices. Edges shared
///    between triangles of a *single* mesh never anti-alias (the rasterizer's
///    fill rule covers them once), so the internal sub-interval boundaries are
///    pure coverage with no hairline seam;
/// 2. epaint's filled-path feather ring (`fill_closed_path`: a `0.5px`
///    opaque→transparent gradient band around the closed outline) so the
///    usage edge keeps its anti-aliasing exactly as a `PathShape` fill would.
fn wedge_mesh(center: Pos2, wedge: &CoreWedge) -> Mesh {
    let outline = wedge_outline(center, wedge);
    let n = outline.len();
    let normals = outline_normals(&outline);
    let color = usage_color(wedge.usage);

    let mut mesh = Mesh::default();
    // Feather ring: one opaque inner + one transparent outer vertex per
    // outline point (stride 2, epaint's layout), joined as a quad strip.
    mesh.reserve_vertices(3 * n);
    mesh.reserve_triangles(2 * n + 2 * (n / 2 - 1));
    let ring = mesh.vertices.len() as u32;
    for (i, &p) in outline.iter().enumerate() {
        let nrm = normals[i];
        mesh.colored_vertex(p - WEDGE_FEATHER * nrm, color);
        mesh.colored_vertex(p + WEDGE_FEATHER * nrm, Color32::TRANSPARENT);
    }
    let mut i0 = (n - 1) as u32;
    for i1 in 0..n as u32 {
        let (inner0, outer0) = (ring + i0 * 2, ring + i0 * 2 + 1);
        let (inner1, outer1) = (ring + i1 * 2, ring + i1 * 2 + 1);
        mesh.add_triangle(inner1, inner0, outer0);
        mesh.add_triangle(outer0, outer1, inner1);
        i0 = i1;
    }

    // Exact interior strip: the same outline vertices a second time, so every
    // triangle corner is an exactly shared boundary vertex.
    let interior = mesh.vertices.len() as u32;
    for &p in &outline {
        mesh.colored_vertex(p, color);
    }
    // Outline layout: `[in_0..in_S, out_S..out_0]`, so `out_j` sits at
    // index `2S + 1 − j` and `in_j` at index `j`.
    let steps = (n / 2 - 1) as u32; // angular sub-intervals per arc
    for k in 0..steps {
        let (in0, in1) = (interior + k, interior + k + 1);
        let (out1, out0) = (interior + 2 * steps - k, interior + 2 * steps + 1 - k);
        mesh.add_triangle(in0, out0, out1);
        mesh.add_triangle(in0, out1, in1);
    }
    mesh
}

/// Closed outline of one wedge's **full-band** annulus segment (v1
/// `CpuCoreUsageGraphFrame`): inner arc `0.4r`, radial edge, outer arc
/// `0.6r`, radial edge back to the start. Stroked with the 4px background
/// color it becomes the negative-space separator between wedges.
fn frame_outline_points(center: Pos2, radius: f32, wedge: &CoreWedge) -> Vec<Pos2> {
    let inner = CORE_INNER_FRACTION * radius;
    let outer = CORE_OUTER_FRACTION * radius;
    let span = wedge.end - wedge.start;
    let steps = ((span / WEDGE_ARC_STEP).ceil() as usize).clamp(1, 256);
    let mut points = Vec::with_capacity(2 * (steps + 1) + 1);
    for k in 0..=steps {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            inner,
        ));
    }
    for k in (0..=steps).rev() {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            outer,
        ));
    }
    points.push(points[0]); // Close the leading radial edge.
    points
}

// ---------------------------------------------------------------------------
// Temp orbit geometry (pure, unit-testable — SPEC §5.1 / v1
// `CpuTemperatureGraph`)
// ---------------------------------------------------------------------------

/// One temperature-orbit dot: a sample's reading placed on its fixed angular
/// slot of the `0.3r` ring (T18 write-head model).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempDot {
    /// Fixed angular slot this dot occupies (v1 `temperatures` index; slot 0
    /// = 3 o'clock, slots advance clockwise — the orbit write head).
    pub slot: usize,
    /// Dot angle (radians; 0 = 3 o'clock, clockwise on screen): the slot's
    /// fixed angle `2π·slot/TEMP_SLOTS` (v1 render:
    /// `cos/sin(2π·index/numDots)` around the band midpoint).
    pub angle: f32,
    /// Orbit-ring radius (`0.3r`, the v1 inverted-band midpoint).
    pub radius: f32,
    /// Dot radius in points (v1 `r: 2` viewBox units, scaled with the dial).
    pub dot_radius: f32,
    /// `WHITE_RED_GRADIENT` color for the sample's temperature.
    pub color: Color32,
    /// Fade alpha: 1.0 across the newest half-orbit, ramping down for older
    /// dots (deterministic stand-in for v1's 5s `fadeOut`).
    pub alpha: f32,
}

/// The `WHITE_RED_GRADIENT` dot color for a temperature reading (v1
/// `getColorForPercentage` with `MIN_TEMP_RED`=80 / `MAX_TEMP_RED`=100):
/// ≤80°C pure `PRIMARY` white, ≥100°C pure `TEMP_HOT` `#FF0000`, linear
/// lerp between with v1's per-channel floor. Non-finite readings read as
/// white instead of panicking.
pub fn temp_gradient_color(temp_c: f32) -> Color32 {
    if !temp_c.is_finite() {
        return theme::PRIMARY;
    }
    let t = ((temp_c - TEMP_GRADIENT_MIN_C) / (TEMP_GRADIENT_MAX_C - TEMP_GRADIENT_MIN_C))
        .clamp(0.0, 1.0);
    // v1 floors each channel: white (255,255,255) → red (255,0,0).
    let cool = (255.0 * (1.0 - t)).floor() as u8;
    Color32::from_rgb(255, cool, cool)
}

/// The temperature-orbit dots for buffered per-sample temps (oldest →
/// newest), one dot per *available* sample, placed on v1's fixed angular
/// slots by the rotating orbit write head.
///
/// v1 `temperature/index.tsx` keeps `numDots` fixed slots — slot `i` at
/// angle `2π·i/N` (slot 0 at 3 o'clock, slots advance clockwise) — and a
/// write head that advances one slot clockwise per sample. `newest_slot` is
/// the fixed slot the newest sample occupies (the head's previous position);
/// older dots trail counter-clockwise one slot each. Dot alpha comes from
/// the per-slot 5s fade clocks (T20): a slot flagged half an orbit ahead of
/// the head ramps 1 → 0 over [`FADE_DURATION_MS`](crate::anim::FADE_DURATION_MS)
/// of the caller's clock and stays at 0 (`forwards`) until the head rewrites
/// the slot. `TempReading::Unavailable` (and non-finite) samples emit **no**
/// dot — graceful absence, never a placeholder ring.
pub fn temp_dots(
    r: f32,
    temps: &[Option<f32>],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) -> Vec<TempDot> {
    // Only the newest TEMP_SLOTS readings form the orbit (the history ring
    // already caps this; the slice is defensive for direct callers).
    let window = &temps[temps.len().saturating_sub(TEMP_SLOTS)..];
    let n = window.len();
    let orbit_radius = TEMP_ORBIT_FRACTION * r;
    let dot_radius = TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
    let step = std::f32::consts::TAU / TEMP_SLOTS as f32;
    window
        .iter()
        .enumerate()
        .filter_map(|(i, &temp)| {
            let temp = match temp {
                Some(t) if t.is_finite() => t,
                _ => return None, // Unavailable sample: no dot (graceful).
            };
            let age = n - 1 - i;
            let slot =
                (newest_slot as isize - age as isize).rem_euclid(TEMP_SLOTS as isize) as usize;
            Some(TempDot {
                slot,
                angle: step * slot as f32,
                radius: orbit_radius,
                dot_radius,
                color: temp_gradient_color(temp),
                alpha: fades[slot].alpha_at(now_ms),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Center readout geometry (pure, unit-testable — SPEC §3.2 / §5.1 / v1
// `CpuUsageOverall`: `.cpu-overall` number + `.cpu-title` label)
// ---------------------------------------------------------------------------

/// v1 `.cpu-overall` number: 30px Exo Light (weight 300), centered at
/// `(cx, cy - 5)` in the 300-unit viewBox (`dominant-baseline: central`).
const READOUT_NUMBER_SIZE_VIEWBOX: f32 = 30.0;
const READOUT_NUMBER_Y_VIEWBOX: f32 = -5.0;
/// v1 `.cpu-title` label: 12px Exo Bold (weight 600), centered at
/// `(cx, cy + 20)` beneath the number.
const READOUT_LABEL_SIZE_VIEWBOX: f32 = 12.0;
const READOUT_LABEL_Y_VIEWBOX: f32 = 20.0;
/// The v1 `.cpu-title` text — the dial's only label run.
const READOUT_LABEL: &str = "CPU";

/// The center readout: integer overall usage + `CPU` title (SPEC §5.1).
#[derive(Debug, Clone)]
pub struct CenterReadout {
    /// Integer overall usage (`toFixed(0)` — no `%` glyph in v1).
    pub number: String,
    /// Number center offset from the dial center (scaled viewBox units,
    /// `Align2::CENTER_CENTER` places the text block on it).
    pub number_offset: Vec2,
    /// 30px Exo Light font for the number, scaled with the dial.
    pub number_font: FontId,
    /// The `CPU` title label.
    pub label: String,
    /// Label center offset from the dial center (scaled viewBox units).
    pub label_offset: Vec2,
    /// 12px Exo Bold font for the label, scaled with the dial.
    pub label_font: FontId,
}

/// Build the center readout for an overall usage fraction (0.0..=1.0) at
/// dial radius `r` (SPEC §5.1 / v1 `CpuUsageOverall`): the integer usage in
/// 30px Exo Light at `(cx, cy - 5)` and the `CPU` title in 12px Exo Bold at
/// `(cx, cy + 20)`, both centered. Offsets and font sizes scale with the
/// dial (`r / 145`, the v1 viewBox ratio) so proportions hold at any widget
/// size; out-of-range and non-finite samples clamp/degrade to `0`/`100`.
pub fn center_readout(r: f32, overall: f32) -> CenterReadout {
    let scale = r / VIEWBOX_RADIUS;
    let pct = if overall.is_finite() {
        (overall * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    CenterReadout {
        number: format!("{pct:.0}"),
        number_offset: Vec2::new(0.0, READOUT_NUMBER_Y_VIEWBOX * scale),
        number_font: theme::exo_light(READOUT_NUMBER_SIZE_VIEWBOX * scale),
        label: READOUT_LABEL.to_owned(),
        label_offset: Vec2::new(0.0, READOUT_LABEL_Y_VIEWBOX * scale),
        label_font: theme::exo_bold(READOUT_LABEL_SIZE_VIEWBOX * scale),
    }
}

/// Sample color: the v1 monochrome HUD paints every usage stroke in
/// `PRIMARY` white (pastel accents removed in T7).
fn usage_color(_fraction: f32) -> Color32 {
    theme::PRIMARY
}

/// Outer history ring (SPEC §5.1 / v1 `CpuHistoryGraph` + `bars.tsx`): the
/// 72-tick compass backdrop with its concentric guide circles first, then the
/// 60 usage-scaled annulus-sector bars on top — v1 draws
/// `CpuHistoryGraphBackground` before `CpuHistoryGraphBars`, so the backdrop
/// sits behind the bars. Bars ride v1's fixed angular slots at the rotating
/// write head position (`newest_slot`); fully faded bars paint nothing.
fn paint_history_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    samples: &[f32],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) {
    // Compass backdrop: a radial graduation every 5°, every 3rd one a longer
    // major tick (1px SVG-default strokes, v1 SCSS).
    for tick in compass_ticks(radius) {
        let color = if tick.major {
            theme::GUIDE_PRIMARY
        } else {
            theme::GUIDE_SECONDARY
        };
        painter.line_segment(
            [
                radial(center, tick.angle, tick.inner),
                radial(center, tick.angle, tick.outer),
            ],
            Stroke::new(1.0, color),
        );
    }

    // Concentric guides: inner boundary plus the quarter- and half-band
    // circles (the outer boundary is hidden per v1's modern theme, T17).
    for (guide_radius, color) in history_guide_circles(radius) {
        painter.circle_stroke(center, guide_radius, Stroke::new(1.0, color));
    }

    // History bars: one annulus sector per sample on its fixed slot, filled
    // outward by usage, white with older samples faded (v1
    // `.cpu-history-bar` + `cpu-fade-out` to 0 alpha, T17).
    for bar in history_bars(radius, samples, newest_slot, fades, now_ms) {
        if bar.fill_outer <= bar.inner || bar.alpha <= 0.0 {
            continue; // Zero-usage sample or fully faded bar: nothing to paint.
        }
        let color = theme::PRIMARY.gamma_multiply(bar.alpha);
        painter.add(PathShape::convex_polygon(
            annulus_sector_points(center, &bar),
            color,
            PathStroke::NONE,
        ));
    }
}

/// Closed polygon of one history-bar annulus sector: the inner arc
/// (`start → end`), a radial jump, then the outer arc (`end → start`); the
/// starting radial edge closes it. The arcs make the polygon very slightly
/// concave, but the deviation is sub-pixel at bar scale (~0.01px at r=145),
/// so epaint's convex fan tessellation is visually exact.
fn annulus_sector_points(center: Pos2, bar: &HistoryBar) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(2 * (BAR_ARC_STEPS + 1));
    for i in 0..=BAR_ARC_STEPS {
        let angle = bar.start + (bar.end - bar.start) * (i as f32 / BAR_ARC_STEPS as f32);
        points.push(radial(center, angle, bar.inner));
    }
    for i in (0..=BAR_ARC_STEPS).rev() {
        let angle = bar.start + (bar.end - bar.start) * (i as f32 / BAR_ARC_STEPS as f32);
        points.push(radial(center, angle, bar.fill_outer));
    }
    points
}

/// Speed arc (SPEC §5.1 / v1 `CpuSpeedGraph` + `SpeedBar`): 76 radial 1px
/// tick lines on the `0.65r → 0.75r` band spanning 270° (`0.75π → 2.25π`,
/// gap at 6 o'clock). Ticks at or below `fraction` (the lagged interpolated
/// avg/max frequency, T20) are `PRIMARY` white; the rest stay `GUIDE_PRIMARY`
/// gray (v1 `.cpu-speed-bar` inactive). The band sits strictly inside the T9
/// history ring (0.8r) with no overlap.
fn paint_speed_arc(painter: &egui::Painter, center: Pos2, radius: f32, fraction: f32) {
    for tick in speed_ticks(radius, fraction) {
        let color = if tick.active {
            theme::PRIMARY
        } else {
            theme::GUIDE_PRIMARY
        };
        painter.line_segment(
            [
                radial(center, tick.angle, tick.inner),
                radial(center, tick.angle, tick.outer),
            ],
            Stroke::new(1.0, color),
        );
    }
}

/// Curved bottom GHz label (SPEC §5.1 / v1 `SpeedLabel`): the
/// `"{cur:.2} GHz / {max:.2} GHz"` run in 12px Exo regular, curved along the
/// `0.7r` bottom arc with per-glyph [`TextShape`] rotation, filling the
/// speed arc's reserved 6-o'clock gap. v1 renders no label until both speeds
/// exist (`CpuSpeedGraph` returns null without them), so missing or
/// non-finite frequencies draw nothing. The run is also registered as an
/// `accesskit::Role::Label` node (painter text never reaches the widget tree
/// on its own — T4 API note).
fn paint_speed_label(
    ctx: &egui::Context,
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let (Some(cur), Some(max)) = (snapshot.avg_freq_ghz, snapshot.max_freq_ghz) else {
        return; // v1: no label until both speeds exist.
    };
    if !cur.is_finite() || !max.is_finite() {
        return;
    }
    let text = speed_label_text(cur, max);
    let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * radius / VIEWBOX_RADIUS);

    ctx.accesskit_node_builder(egui::Id::unique(("cpu_speed_label", &text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&text);
    });

    for glyph in speed_label_glyphs(painter, center, radius, &text, font.clone()) {
        if glyph.chr.is_whitespace() {
            continue; // Occupies arc length; paints no ink.
        }
        let galley = painter.layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
        let mut shape = TextShape::new(glyph.pos, galley, theme::PRIMARY);
        shape.angle = glyph.rotation;
        painter.add(shape);
    }
}

/// Per-core annulus (SPEC §5.1 / v1 `CpuCoreUsageGraph`, draw order
/// background → bars → frame):
/// 1. the mid-radius guide circle (v1 `cpu-cores-background-guide`,
///    `GUIDE_SECONDARY`) behind the wedges;
/// 2. the N usage-scaled `PRIMARY` white wedges;
/// 3. the 4px `BG`-colored frame strokes that cut the negative-space
///    separators between wedges, then the inner/outer boundary circles
///    (`GUIDE_SECONDARY` / `GUIDE_PRIMARY`) on top.
///
/// The band (0.4r → 0.6r) sits strictly between the temp orbit (0.3r, T12)
/// and the speed arc (0.65r, T10): zero overlap on either side.
fn paint_core_annulus(painter: &egui::Painter, center: Pos2, radius: f32, per_core: &[f32]) {
    let wedges = core_wedges(radius, per_core);
    if wedges.is_empty() {
        return;
    }

    // Mid-radius guide circle (v1 background guide), behind the wedges.
    let mid = (CORE_INNER_FRACTION + CORE_OUTER_FRACTION) * 0.5 * radius;
    painter.circle_stroke(center, mid, Stroke::new(1.0, theme::GUIDE_SECONDARY));

    // Usage-scaled white wedges (v1 `.cpu-cores-bar`: fill $primary, no
    // stroke). One seamless mesh per wedge: the shared-vertex triangle strip
    // has no internal anti-aliased edges (the per-quad `PathShape` fills
    // feathered every sub-sector edge and left hairline seams between them),
    // while the outline feather ring keeps the usage edge anti-aliased.
    for wedge in &wedges {
        if wedge.fill_outer <= wedge.inner {
            continue; // Zero-usage core: nothing to paint.
        }
        painter.add(wedge_mesh(center, wedge));
    }

    // 4px background-colored frame segments: negative-space separators, not
    // borders (v1 `.cpu-cores-frame-segment`, §3.3).
    for wedge in &wedges {
        painter.add(PathShape::line(
            frame_outline_points(center, radius, wedge),
            PathStroke::new(CORE_FRAME_STROKE, theme::BG),
        ));
    }

    // Band boundary circles on top of the frame strokes (v1
    // `.cpu-cores-background-inner` / `-outer`).
    painter.circle_stroke(
        center,
        CORE_INNER_FRACTION * radius,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    painter.circle_stroke(
        center,
        CORE_OUTER_FRACTION * radius,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// Temperature orbit (SPEC §5.1 / v1 `CpuTemperatureGraph` + T18 write head):
/// one dot per available sample on its fixed angular slot of the `0.3r` ring
/// — white below 80°C, lerping to `#FF0000` at 100°C — faded to **0 alpha**
/// past half an orbit (v1 `fadeOut`: opacity 1 → 0, `forwards`).
/// `TempReading::Unavailable` samples emit no dot: graceful absence, no
/// placeholder ring (T12 removes the old muted-dash placeholder; v1 has no
/// unavailable state to mirror).
fn paint_temp_orbit(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    temps: &[Option<f32>],
    newest_slot: usize,
    fades: &[FadeOut],
    now_ms: u64,
) {
    for dot in temp_dots(radius, temps, newest_slot, fades, now_ms) {
        if dot.alpha <= 0.0 {
            continue; // Fully faded out: nothing visible to paint.
        }
        painter.add(CircleShape::filled(
            radial(center, dot.angle, dot.radius),
            dot.dot_radius,
            dot.color.gamma_multiply(dot.alpha),
        ));
    }
}

/// Center readout (SPEC §5.1 / v1 `CpuUsageOverall`): the integer overall
/// usage in 30px Exo Light at `(cx, cy - 5)` and the `CPU` title in 12px Exo
/// Bold at `(cx, cy + 20)` — both centered, both `PRIMARY` white, breathing
/// inside the `0.3r` temp orbit (T12). Each run is registered as an
/// `accesskit::Role::Label` node (egui painter text never reaches the widget
/// tree on its own — T4 API note).
fn paint_readout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let readout = center_readout(radius, snapshot.overall);

    readout_text_run(
        ctx,
        painter,
        center + readout.number_offset,
        &readout.number,
        readout.number_font,
    );
    readout_text_run(
        ctx,
        painter,
        center + readout.label_offset,
        &readout.label,
        readout.label_font,
    );
}

/// Paint one centered readout text run and register it as an accessibility
/// label node.
fn readout_text_run(
    ctx: &egui::Context,
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    font: FontId,
) {
    ctx.accesskit_node_builder(egui::Id::unique(("cpu_center_readout", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
    painter.text(pos, egui::Align2::CENTER_CENTER, text, font, theme::PRIMARY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::{FADE_DURATION_MS, HEADLESS_TICK_MS};

    /// Fade-clock array with nothing flagged (every slot fully visible).
    fn no_fades(n: usize) -> Vec<FadeOut> {
        vec![FadeOut::new(); n]
    }

    /// Drive `anims` with `pushes` synthetic samples on the deterministic
    /// headless tick (ms per push), returning the clock value after the run.
    fn push_preseeded(anims: &mut CpuAnims, pushes: usize) -> u64 {
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        for p in 0..pushes {
            anims.on_push(p, &zeroed, p as u64 * HEADLESS_TICK_MS);
        }
        pushes as u64 * HEADLESS_TICK_MS
    }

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
    fn usage_color_is_monochrome_white() {
        // T7: pastel accent + alert hues are gone — every usage tier is white.
        assert_eq!(usage_color(0.5), theme::PRIMARY);
        assert_eq!(usage_color(0.90), theme::PRIMARY);
        assert_eq!(usage_color(0.95), theme::PRIMARY);
    }

    // -- T9: outer history ring geometry (SPEC §5.1) -------------------------

    #[test]
    fn history_bars_are_sixty_sectors_on_the_inset_band() {
        let r = 100.0;
        // T17: v1 `bars.tsx` insets the bars 3 viewBox units from BOTH band
        // edges, scaled with the dial (r/145).
        let inset = history_bar_inset(r);
        assert!((inset - 3.0 * r / 145.0).abs() < 1e-6);

        // 60 pushes: head wraps to slot 0, newest sample (push 59) at slot 59.
        let samples = vec![0.5; HISTORY_SAMPLES];
        let bars = history_bars(
            r,
            &samples,
            HISTORY_SAMPLES - 1,
            &no_fades(HISTORY_SAMPLES),
            0,
        );
        assert_eq!(bars.len(), HISTORY_SAMPLES);

        let inner = 0.8 * r + inset;
        let outer = r - inset;
        let seg = std::f32::consts::TAU / HISTORY_SAMPLES as f32;
        for (i, bar) in bars.iter().enumerate() {
            // Fixed angular slots (v1 getStartAngle/getEndAngle): with 60
            // pushes, push i landed on slot i — the oldest sample trails to
            // slot 0 (3 o'clock), the newest sits on slot 59.
            assert_eq!(bar.slot, i);
            assert!((bar.start - (seg * bar.slot as f32 + BAR_ANGLE_PADDING)).abs() < 1e-4);
            assert!((bar.end - (seg * (bar.slot as f32 + 1.0) - BAR_ANGLE_PADDING)).abs() < 1e-4);
            // Each sector spans 2π/60 minus the 0.005 rad padding per side.
            let span = bar.end - bar.start;
            assert!((span - (seg - 2.0 * BAR_ANGLE_PADDING)).abs() < 1e-4);
            // Inset band on BOTH edges: inner never touches the 0.8r
            // CPU_DIVIDER circle, 100% spikes never reach the band edge r.
            assert!((bar.inner - inner).abs() < 1e-4);
            assert!(bar.inner > 0.8 * r);
            // 50% usage fills half the INSET band outward from the inner edge.
            assert!((bar.fill_outer - (inner + (outer - inner) * 0.5)).abs() < 1e-4);
            assert!(bar.fill_outer <= outer + 1e-4);
        }
        // Full usage reaches exactly the inset outer edge (r − inset).
        let full = history_bars(r, &[1.0], 0, &no_fades(1), 0);
        assert!((full[0].fill_outer - outer).abs() < 1e-4);
        // …and the newest bar's mid-angle sits on slot 59 (just above 3
        // o'clock, one slot counter-clockwise of the head at slot 0).
        let newest = bars.last().unwrap();
        let mid = (newest.start + newest.end) * 0.5;
        assert!((mid - seg * (HISTORY_SAMPLES as f32 - 0.5)).abs() < 1e-4);
    }

    #[test]
    fn write_head_advances_clockwise_and_overwrites_in_order() {
        // T17 / v1 bars.tsx: the head starts at slot 0 (3 o'clock), writes
        // one slot per sample, and wraps; CpuHistory reproduces the exact
        // advance/overwrite order.
        let mut h = CpuHistory::new();
        assert_eq!(h.next_slot(), 0); // head starts at 3 o'clock
        assert_eq!(h.newest_slot(), 0); // degenerate until the first push
        for k in 1..=(2 * HISTORY_SAMPLES as u64 + 5) {
            h.push(k as f32 / 200.0, TempReading::Unavailable);
            // The head advances clockwise one slot per sample and wraps.
            assert_eq!(h.next_slot(), (k % HISTORY_SAMPLES as u64) as usize);
            assert_eq!(h.newest_slot(), ((k - 1) % HISTORY_SAMPLES as u64) as usize);
        }
        // After 125 pushes the head is at slot 5; the newest sample occupies
        // slot 124 % 60 = 4, one slot behind the head (v1 writes
        // barValues[currentIndex] BEFORE advancing).
        assert_eq!(h.next_slot(), 5);
        assert_eq!(h.newest_slot(), 4);

        // Full ring: every buffered sample owns a distinct fixed slot, and
        // consecutive ages trail counter-clockwise (slot decrements by one,
        // wrapping) — the overwrite order that lets the head re-enter slot s
        // exactly 60 pushes after it last wrote there.
        let samples = h.samples();
        assert_eq!(samples.len(), HISTORY_SAMPLES);
        let bars = history_bars(
            100.0,
            &samples,
            h.newest_slot(),
            &no_fades(HISTORY_SAMPLES),
            0,
        );
        let slots: Vec<usize> = bars.iter().map(|b| b.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), HISTORY_SAMPLES, "60 distinct slots");
        for pair in bars.windows(2) {
            assert_eq!(pair[1].slot, (pair[0].slot + 1) % HISTORY_SAMPLES);
        }
        // Oldest retained sample (push 66 → slot (66−1) mod 60 = 5) trails
        // 59 slots behind the newest (push 125 → slot 4): (4 − 59) mod 60 = 5.
        assert_eq!(bars[0].slot, 5);
        assert_eq!(bars.last().unwrap().slot, 4);
    }

    #[test]
    fn history_fades_flag_a_quarter_ring_ahead_and_target_zero() {
        // T17/T20 / v1 bars.tsx: beginFadeIndex = (numBars·0.25 + currentIndex)
        // % numBars — for the 60-slot ring, 15 slots ahead of the write head,
        // i.e. the slot holding the sample 45 samples old. FADE_KEEP is
        // exactly that age; HIST_FADE_OFFSET the flag distance.
        assert_eq!(FADE_KEEP, HISTORY_SAMPLES - HISTORY_SAMPLES / 4);
        assert_eq!(FADE_KEEP, 45);
        assert_eq!(HIST_FADE_OFFSET, 15);

        let mut anims = CpuAnims::new();
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        // Push on slot 7 at t=1000: slot 7 clears its fade (v1
        // `fading: false`) and slot (7+15) % 60 = 22 starts its 5s fade.
        anims.on_push(7, &zeroed, 1_000);
        assert!(!anims.hist_fades[7].is_active(1_000));
        assert_eq!(anims.hist_fades[7].alpha_at(1_000), 1.0);
        assert!(anims.hist_fades[22].is_active(1_000));
        // The just-flagged slot still paints at full alpha (the v1 animation
        // starts at opacity 1)…
        assert_eq!(anims.hist_fades[22].alpha_at(1_000), 1.0);
        // …and reaches EXACTLY 0.0 at the 5s mark, then stays there
        // (`forwards`) — no ghost floor.
        assert_eq!(anims.hist_fades[22].alpha_at(1_000 + FADE_DURATION_MS), 0.0);
        assert!(!anims.hist_fades[22].is_active(1_000 + FADE_DURATION_MS));
        // Neighbors stay untouched.
        assert!(!anims.hist_fades[21].is_active(1_000));
        assert!(!anims.hist_fades[23].is_active(1_000));
        // Rewriting the flagged slot clears its fade again.
        anims.on_push(22, &zeroed, 2_000);
        assert_eq!(anims.hist_fades[22].alpha_at(2_000), 1.0);
        assert!(!anims.hist_fades[22].is_active(2_000));
    }

    #[test]
    fn compass_backdrop_has_seventy_two_ticks_with_major_graduations() {
        let r = 100.0;
        let ticks = compass_ticks(r);
        assert_eq!(ticks.len(), COMPASS_TICKS);
        assert_eq!(ticks.iter().filter(|t| t.major).count(), 24);

        let inner = HISTORY_INNER_FRACTION * r;
        let band = r - inner;
        let step = std::f32::consts::TAU / COMPASS_TICKS as f32;
        for (i, tick) in ticks.iter().enumerate() {
            assert_eq!(tick.major, i % 3 == 0);
            // Ticks run from their inner end out to the band edge r.
            assert!((tick.outer - r).abs() < 1e-4);
            // Majors start at ¾ of the band, minors at ⅞ (v1 background.tsx).
            let expected_inner = inner + band * if i % 3 == 0 { 0.75 } else { 0.875 };
            assert!((tick.inner - expected_inner).abs() < 1e-4);
            // One tick every 5°, starting at 3 o'clock.
            assert!((tick.angle - step * i as f32).abs() < 1e-4);
        }
    }

    #[test]
    fn history_guide_circles_hide_the_outer_boundary() {
        // T17: the active v1 `modern` theme sets
        // `.cpu-history-background-outer { display: none }` — only the inner
        // CPU_DIVIDER boundary and the quarter-/half-band guides remain.
        let r = 100.0;
        let inner = HISTORY_INNER_FRACTION * r;
        let band = r - inner;
        let expected = [
            (inner, theme::CPU_DIVIDER),
            (inner + band * 0.25, theme::GUIDE_SECONDARY),
            (inner + band * 0.5, theme::GUIDE_SECONDARY),
        ];
        let circles = history_guide_circles(r);
        assert_eq!(circles.len(), expected.len());
        for (got, want) in circles.iter().zip(expected) {
            assert!((got.0 - want.0).abs() < 1e-4);
            assert_eq!(got.1, want.1);
        }
        // No guide circle rides the outer band edge r anymore.
        assert!(circles.iter().all(|(radius, _)| *radius < r));
    }

    #[test]
    fn headless_tick_keeps_recent_opaque_and_fades_the_quarter_to_zero() {
        // T20: on the deterministic headless tick the 5s v1 fade spans
        // exactly the 15-slot quarter-ring fade window: samples younger than
        // FADE_KEEP stay fully opaque, flagged bars ramp linearly down to
        // EXACTLY 0.0 at the oldest slot (the head never sees a ghost
        // floor), and the whole ring is monotone oldest → newest.
        let mut anims = CpuAnims::new();
        let now = push_preseeded(&mut anims, HISTORY_SAMPLES);
        let samples = vec![0.5; HISTORY_SAMPLES];
        let bars = history_bars(100.0, &samples, HISTORY_SAMPLES - 1, &anims.hist_fades, now);

        let mut prev = -1.0f32;
        for (i, bar) in bars.iter().enumerate() {
            let age = HISTORY_SAMPLES - 1 - i;
            if age < FADE_KEEP {
                assert_eq!(bar.alpha, 1.0, "age {age} must stay opaque");
            } else {
                // Flagged on push (age - FADE_KEEP) + FADE_KEEP - 1 = the
                // push that aged it past FADE_KEEP; elapsed = (age - 44) ticks.
                let elapsed = (age - (FADE_KEEP - 1)) as f32 * HEADLESS_TICK_MS as f32;
                let expected = 1.0 - (elapsed / FADE_DURATION_MS as f32).clamp(0.0, 1.0);
                assert!(
                    (bar.alpha - expected).abs() < 1e-6,
                    "age {age}: got {}",
                    bar.alpha
                );
            }
            assert!(bar.alpha >= prev - 1e-6, "ring must ramp oldest → newest");
            prev = bar.alpha;
        }
        // The oldest slot lands at EXACTLY 0.0 (15 ticks × 334ms = 5010ms >
        // the 5s window) and the newest at full opacity.
        assert_eq!(bars.first().unwrap().alpha, 0.0);
        assert_eq!(bars.last().unwrap().alpha, 1.0);
    }

    #[test]
    fn annulus_sector_points_stay_within_the_bar_band() {
        let center = egui::pos2(10.0, 20.0);
        let r = 100.0;
        let inset = history_bar_inset(r);
        let bar = history_bars(r, &[0.5], 0, &no_fades(1), 0)[0];
        let points = annulus_sector_points(center, &bar);
        assert_eq!(points.len(), 2 * (BAR_ARC_STEPS + 1));
        for p in &points {
            let d = *p - center;
            let dist = (d.x * d.x + d.y * d.y).sqrt();
            // Inset band on both edges (T17): inner > 0.8r, fill ≤ r − inset.
            assert!(dist >= bar.inner - 1e-3);
            assert!(dist <= bar.fill_outer + 1e-3);
            assert!(bar.inner > 0.8 * r);
            assert!(bar.fill_outer <= r - inset + 1e-3);
        }
    }

    // -- T10: speed arc geometry (SPEC §5.1) ---------------------------------

    #[test]
    fn speed_ticks_are_seventy_six_lines_over_the_exact_270_degree_sweep() {
        let r = 100.0;
        let ticks = speed_ticks(r, 0.5);
        assert_eq!(SPEED_TICKS, 76);
        assert_eq!(ticks.len(), SPEED_TICKS);

        // Exact 270° sweep from 0.75π to 2.25π (v1 CpuSpeedGraph constants).
        let sweep = SPEED_END_ANGLE - SPEED_START_ANGLE;
        assert!((sweep - 1.5 * std::f32::consts::PI).abs() < 1e-6);
        assert!((SPEED_START_ANGLE - 0.75 * std::f32::consts::PI).abs() < 1e-6);
        assert!((SPEED_END_ANGLE - 2.25 * std::f32::consts::PI).abs() < 1e-6);

        let step = sweep / SPEED_SEGMENTS as f32;
        for (i, tick) in ticks.iter().enumerate() {
            // Exact 0.65r → 0.75r band radii.
            assert!((tick.inner - 0.65 * r).abs() < 1e-4);
            assert!((tick.outer - 0.75 * r).abs() < 1e-4);
            // Even 1/75 spacing: angle = 0.75π + (i/75)·1.5π.
            let expected = SPEED_START_ANGLE + (i as f32 / SPEED_SEGMENTS as f32) * sweep;
            assert!((tick.angle - expected).abs() < 1e-4);
            assert!((tick.percent - i as f32 / SPEED_SEGMENTS as f32).abs() < 1e-6);
        }

        // The 90° gap is centered at 6 o'clock (screen-down, π/2 in the
        // y-down SVG convention): no tick may fall strictly inside the gap.
        for tick in &ticks {
            let a = tick.angle.rem_euclid(std::f32::consts::TAU);
            let inside_gap = a > 0.25 * std::f32::consts::PI && a < 0.75 * std::f32::consts::PI;
            assert!(!inside_gap, "tick at {a} rad falls in the 6-o'clock gap");
        }
        // First/last ticks bound the sweep exactly.
        assert!((ticks[0].angle - SPEED_START_ANGLE).abs() < 1e-6);
        let last = *ticks.last().unwrap();
        assert!((last.angle - SPEED_END_ANGLE).abs() < 1e-4);
        assert!((step - 0.02 * std::f32::consts::PI).abs() < 1e-6); // 3.6° per tick
    }

    #[test]
    fn speed_ticks_light_white_up_to_the_speed_fraction() {
        // v1 SpeedBar: active when percent <= speed/maxSpeed.
        let ticks = speed_ticks(100.0, 0.5);
        // i/75 <= 0.5 → i ≤ 37.5 → 38 white ticks, the rest gray.
        assert_eq!(ticks.iter().filter(|t| t.active).count(), 38);
        assert!(!ticks.last().unwrap().active);

        // Full speed lights every tick; zero (and clamped-negative) speed
        // lights only the start tick; over-range clamps to all-active.
        assert!(speed_ticks(100.0, 1.0).iter().all(|t| t.active));
        assert_eq!(
            speed_ticks(100.0, 0.0).iter().filter(|t| t.active).count(),
            1
        );
        assert!(speed_ticks(100.0, 2.0).iter().all(|t| t.active));
        assert_eq!(
            speed_ticks(100.0, -1.0).iter().filter(|t| t.active).count(),
            1
        );
    }

    #[test]
    fn speed_fraction_maps_avg_over_max_and_degrades_gracefully() {
        // SPEC §6.2: 2.2 GHz against a 3.6 GHz max → ~61% of the arc active.
        let f = speed_fraction(Some(2.2), Some(3.6));
        assert!((f - 2.2 / 3.6).abs() < 1e-6);
        assert!((f - 0.611).abs() < 1e-2);
        // Out-of-range ratios clamp into 0.0..=1.0.
        assert_eq!(speed_fraction(Some(5.0), Some(3.6)), 1.0);
        assert_eq!(speed_fraction(Some(0.0), Some(3.6)), 0.0);
        // Unknown or nonsensical pairs light nothing instead of panicking.
        assert_eq!(speed_fraction(None, Some(3.6)), 0.0);
        assert_eq!(speed_fraction(Some(2.2), None), 0.0);
        assert_eq!(speed_fraction(Some(2.2), Some(0.0)), 0.0);
        assert_eq!(speed_fraction(Some(f32::NAN), Some(3.6)), 0.0);
        assert_eq!(speed_fraction(Some(2.2), Some(f32::INFINITY)), 0.0);
    }

    #[test]
    fn speed_band_stays_clear_of_the_history_ring() {
        // The speed arc outer edge (0.75r) must never reach the history
        // ring inner edge (0.8r) — zero overlap between the two bands.
        let r = 133.4;
        let ticks = speed_ticks(r, 0.5);
        for tick in &ticks {
            assert!(tick.outer < HISTORY_INNER_FRACTION * r);
            assert!(tick.inner > 0.0);
        }
    }

    // -- T11: per-core annulus geometry (SPEC §5.1) --------------------------

    #[test]
    fn core_wedges_match_core_count_and_partition_full_circle() {
        let r = 100.0;
        for n in [1usize, 4, 8, 16] {
            let wedges = core_wedges(r, &vec![0.5; n]);
            // Wedge count equals the core count.
            assert_eq!(wedges.len(), n);
            let seg = std::f32::consts::TAU / n as f32;
            let mut total = 0.0;
            for (i, w) in wedges.iter().enumerate() {
                // v1 getStartAngle/getEndAngle: no rotation, wedge i spans
                // [2π·i/N, 2π·(i+1)/N].
                assert!((w.start - seg * i as f32).abs() < 1e-4);
                assert!((w.end - seg * (i as f32 + 1.0)).abs() < 1e-4);
                total += w.end - w.start;
                // Contiguous slots: each wedge starts where the previous ended.
                if i > 0 {
                    assert!((w.start - wedges[i - 1].end).abs() < 1e-4);
                }
            }
            // The N wedges partition the full 2π.
            assert!((total - std::f32::consts::TAU).abs() < 1e-3);
        }
    }

    #[test]
    fn core_wedge_radii_stay_within_the_forty_to_sixty_percent_band() {
        let r = 133.4;
        // v1 insets the bars ±2 viewBox units from the band edges.
        let inset = core_bar_inset(r);
        assert!((inset - 2.0 * r / 145.0).abs() < 1e-6);

        for usage in [0.0, 0.25, 0.5, 0.87, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            assert!((w.inner - (0.4 * r + inset)).abs() < 1e-4);
            let band = (0.6 * r - inset) - w.inner;
            assert!((w.fill_outer - (w.inner + band * usage)).abs() < 1e-4);
            // Every wedge radius lies within the SPEC band 0.4r → 0.6r.
            assert!(w.inner >= 0.4 * r - 1e-4 && w.inner <= 0.6 * r + 1e-4);
            assert!(w.fill_outer >= w.inner - 1e-4 && w.fill_outer <= 0.6 * r + 1e-4);
        }

        // Full usage reaches exactly the inset outer edge; idle cores fill
        // nothing; out-of-range (and non-finite) samples clamp into the band.
        assert!((core_wedges(r, &[1.0])[0].fill_outer - (0.6 * r - inset)).abs() < 1e-4);
        assert_eq!(
            core_wedges(r, &[0.0])[0].fill_outer,
            core_wedges(r, &[0.0])[0].inner
        );
        assert_eq!(clamp_usage(-1.0), 0.0);
        assert_eq!(clamp_usage(2.0), 1.0);
        assert_eq!(clamp_usage(f32::NAN), 0.0);
        assert_eq!(
            core_wedges(r, &[f32::NAN])[0].fill_outer,
            core_wedges(r, &[0.0])[0].inner
        );
        // Monotonic growth with usage.
        let half = core_wedges(r, &[0.5])[0].fill_outer;
        let full = core_wedges(r, &[1.0])[0].fill_outer;
        assert!(half > core_wedges(r, &[0.0])[0].fill_outer && full > half);
    }

    #[test]
    fn core_wedge_outline_and_mesh_are_seamless_and_stay_within_the_band() {
        let center = egui::pos2(5.0, -5.0);
        let r = 133.4;
        for usage in [0.0, 0.5, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            if w.fill_outer <= w.inner {
                continue;
            }
            let outline = wedge_outline(center, w);
            assert_eq!(outline.len() % 2, 0);
            let half = outline.len() / 2;
            // First half: the inner arc exactly at `inner`; second half: the
            // fill-outer arc exactly at `fill_outer`, in reverse angular
            // order — one shared vertex per boundary sample, none duplicated.
            for p in &outline[..half] {
                assert!((*p - center).length() - w.inner < 1e-3);
            }
            for p in &outline[half..] {
                assert!((*p - center).length() - w.fill_outer < 1e-3);
            }
            assert_ne!(outline[half - 1], outline[half]); // radial edge closes the loop

            // The mesh: a feather ring (2n vertices, 2n triangles) around the
            // outline plus an exact interior strip reusing the same n outline
            // vertices (2·steps triangles). Every interior triangle corner is
            // an exactly shared boundary vertex — the property that removes
            // the per-quad hairline seams.
            let mesh = wedge_mesh(center, w);
            let n = outline.len();
            let steps = n / 2 - 1;
            assert_eq!(mesh.vertices.len(), 3 * n);
            assert_eq!(mesh.indices.len(), 3 * (2 * n + 2 * steps));
            let ring = &mesh.vertices[..2 * n];
            let interior = &mesh.vertices[2 * n..];
            // Ring layout: opaque/transparent pairs straddling each outline
            // point at the epaint feather half-width.
            for (i, &p) in outline.iter().enumerate() {
                let (inner, outer) = (ring[2 * i], ring[2 * i + 1]);
                assert_eq!(inner.color, theme::PRIMARY);
                assert_eq!(outer.color, Color32::TRANSPARENT);
                assert!((inner.pos - p).length() < WEDGE_FEATHER + 1e-3);
                assert!((p - outer.pos).length() < WEDGE_FEATHER + 1e-3);
                assert!((inner.pos - p).length() + (p - outer.pos).length() > WEDGE_FEATHER);
            }
            // Interior corners reference the outline positions exactly.
            let ring_verts = 2 * n as u32;
            for tri in mesh.indices[6 * n..].chunks(3) {
                for &idx in tri {
                    assert!(idx >= ring_verts);
                    let j = (idx - ring_verts) as usize;
                    assert!((interior[j].pos - outline[j]).length() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn core_frame_is_four_pixel_background_negative_space() {
        // v1 `.cpu-cores-frame-segment`: 4px background-colored stroke —
        // negative space between wedges, never a border color (§3.3).
        assert_eq!(CORE_FRAME_STROKE, 4.0);
        let r = 133.4;
        let w = core_wedges(r, &[0.5])[0];
        let pts = frame_outline_points(egui::pos2(0.0, 0.0), r, &w);
        // The outline closes on itself and spans the full band radii.
        let (first, last) = (pts[0], *pts.last().unwrap());
        assert!((first.x - last.x).abs() < 1e-6 && (first.y - last.y).abs() < 1e-6);
        for p in &pts {
            let dist = (p.x * p.x + p.y * p.y).sqrt();
            assert!(dist >= 0.4 * r - 1e-3 && dist <= 0.6 * r + 1e-3);
        }
    }

    #[test]
    fn core_band_never_touches_the_speed_arc() {
        // The 4px frame stroke centered on the 0.6r band edge extends 2px
        // past it; the speed arc inner edge sits at 0.65r — zero overlap.
        let r = 133.4;
        let outer_edge = CORE_OUTER_FRACTION * r;
        assert!(outer_edge + CORE_FRAME_STROKE / 2.0 < SPEED_INNER_FRACTION * r);
        // …and the temp orbit dots (0.3r ring + the scaled 2-unit dot
        // radius) stay clear of the core band inner edge (0.4r).
        let orbit_outer = TEMP_ORBIT_FRACTION * r + TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
        assert!(orbit_outer < CORE_INNER_FRACTION * r);
    }

    // -- T12/T18: temp orbit geometry (SPEC §5.1, v1 write-head model) -------

    #[test]
    fn temp_dots_are_twelve_fixed_slots_from_three_oclock() {
        let r = 133.4;
        // 12 pushes: the orbit head wrapped back to slot 0, so the newest
        // sample (push 11) sits on slot 11 and every sample owns a distinct
        // fixed slot.
        let temps: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|i| Some(50.0 + i as f32)).collect();
        let dots = temp_dots(r, &temps, TEMP_SLOTS - 1, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS);

        let step = std::f32::consts::TAU / TEMP_SLOTS as f32;
        let dot_radius = TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
        for (i, dot) in dots.iter().enumerate() {
            // v1 render: slot i rides angle 2π·i/12 — slot 0 at 3 o'clock,
            // slots advance clockwise (y-down screen convention).
            assert_eq!(dot.slot, i);
            assert!((dot.angle - step * i as f32).abs() < 1e-4);
            // Every dot rides the 0.3r mid-band ring (the v1 inverted-band
            // midpoint) with the v1 2-unit radius scaled with the dial.
            assert!((dot.radius - 0.3 * r).abs() < 1e-4);
            assert!((dot.radius - TEMP_ORBIT_FRACTION * r).abs() < 1e-6);
            assert!((dot.dot_radius - dot_radius).abs() < 1e-6);
            // T20: with no fade clocks flagged (headless default), every
            // dot paints at full opacity.
            assert_eq!(dot.alpha, 1.0);
        }
        // The oldest sample (age 11) trails 11 slots behind the newest: slot
        // 0 — exactly 3 o'clock, the orbit head's starting position.
        let oldest = dots.first().unwrap();
        assert_eq!(oldest.slot, 0);
        assert!(oldest.angle.abs() < 1e-6);
    }

    #[test]
    fn temp_write_head_advances_clockwise_and_overwrites_in_order() {
        // T18 / v1 temperature/index.tsx: the orbit head starts at slot 0 (3
        // o'clock), writes one slot per sample, and wraps at 12 — CpuHistory
        // reproduces the exact advance/overwrite order (same push stream as
        // the history ring, different slot modulus).
        let mut h = CpuHistory::new();
        assert_eq!(h.temp_next_slot(), 0); // head starts at 3 o'clock
        assert_eq!(h.temp_newest_slot(), 0); // degenerate until the first push
        for k in 1..=(2 * TEMP_SLOTS as u64 + 5) {
            h.push(k as f32 / 200.0, TempReading::Celsius(50.0 + k as f32));
            // The head advances clockwise one slot per sample and wraps.
            assert_eq!(h.temp_next_slot(), (k % TEMP_SLOTS as u64) as usize);
            assert_eq!(h.temp_newest_slot(), ((k - 1) % TEMP_SLOTS as u64) as usize);
        }
        // After 29 pushes the head is at slot 5; the newest sample occupies
        // slot 28 % 12 = 4, one slot behind the head (v1 writes
        // temperatures[currentIndex] BEFORE advancing).
        assert_eq!(h.temp_next_slot(), 5);
        assert_eq!(h.temp_newest_slot(), 4);

        // Full orbit: every buffered sample owns a distinct fixed slot, and
        // consecutive ages trail counter-clockwise (slot decrements by one,
        // wrapping) — the overwrite order that lets the head re-enter slot s
        // exactly 12 pushes after it last wrote there.
        let temps = h.temps();
        assert_eq!(temps.len(), TEMP_SLOTS);
        let dots = temp_dots(
            100.0,
            &temps,
            h.temp_newest_slot(),
            &no_fades(TEMP_SLOTS),
            0,
        );
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), TEMP_SLOTS, "12 distinct slots");
        for pair in dots.windows(2) {
            assert_eq!(pair[1].slot, (pair[0].slot + 1) % TEMP_SLOTS);
        }
        // Oldest retained sample (push 18 → slot (18−1) mod 12 = 5) trails
        // 11 slots behind the newest (push 29 → slot 4): (4 − 11) mod 12 = 5.
        assert_eq!(dots[0].slot, 5);
        assert_eq!(dots.last().unwrap().slot, 4);
    }

    #[test]
    fn temp_gradient_is_white_below_80_and_hot_red_at_100() {
        // v1 WHITE_RED_GRADIENT with MIN_TEMP_RED=80 / MAX_TEMP_RED=100 and
        // per-channel floor (`getColorForPercentage` floors 127.5 → 127).
        assert_eq!(temp_gradient_color(0.0), theme::PRIMARY);
        assert_eq!(temp_gradient_color(79.9), theme::PRIMARY);
        assert_eq!(temp_gradient_color(80.0), theme::PRIMARY);
        assert_eq!(temp_gradient_color(90.0), Color32::from_rgb(255, 127, 127));
        assert_eq!(temp_gradient_color(100.0), theme::TEMP_HOT);
        // Out-of-range readings clamp; nonsensical ones degrade to white.
        assert_eq!(temp_gradient_color(120.0), theme::TEMP_HOT);
        assert_eq!(temp_gradient_color(f32::NAN), theme::PRIMARY);
        assert_eq!(temp_gradient_color(f32::INFINITY), theme::PRIMARY);
    }

    #[test]
    fn temp_dots_omit_unavailable_samples_entirely() {
        // SPEC §5.1: "If TempReading::Unavailable, draw nothing (graceful
        // absence, no placeholder dot)" — None slots emit no dot at all.
        let none: Vec<Option<f32>> = vec![None; TEMP_SLOTS];
        assert!(temp_dots(133.4, &none, 0, &no_fades(TEMP_SLOTS), 0).is_empty());

        // Mixed availability keeps only the available samples, each on its
        // fixed slot: with the head's previous slot at 11 (newest = push 11),
        // window position i maps to slot i, so the None at position 0
        // (oldest, age 11) leaves slot 0 (3 o'clock) empty and the None at
        // position 5 (age 6) leaves slot 5 empty.
        let mut mixed: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|_| Some(60.0)).collect();
        mixed[0] = None;
        mixed[5] = None;
        let dots = temp_dots(133.4, &mixed, 11, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS - 2);
        assert!(dots.iter().all(|d| d.color == theme::PRIMARY));
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        assert!(
            !slots.contains(&0) && !slots.contains(&5),
            "empty slots stay empty"
        );
        // The newest sample sits on the head's previous slot (11) — a fixed
        // angular slot, not a 12-o'clock scroll position (T18).
        let newest = dots.last().unwrap();
        assert_eq!(newest.slot, 11);

        // A non-finite reading is treated as unavailable, too.
        let mut nan = vec![Some(60.0); 3];
        nan[1] = Some(f32::NAN);
        assert_eq!(temp_dots(133.4, &nan, 2, &no_fades(TEMP_SLOTS), 0).len(), 2);
    }

    #[test]
    fn temp_dots_handle_partial_and_overflow_windows() {
        // Fewer than 12 buffered samples: the dots still sit on the 0.3r
        // ring's fixed slots, the newest on the head's previous slot (here
        // slot 2 after 3 pushes).
        let partial = vec![Some(55.0), None, Some(85.0)];
        let dots = temp_dots(133.4, &partial, 2, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), 2);
        assert!(dots.iter().all(|d| (d.radius - 0.3 * 133.4).abs() < 1e-4));
        // Oldest (age 2) trails to slot 0 (3 o'clock); the None (age 1)
        // leaves slot 1 empty; the newest (age 0) sits on slot 2.
        assert_eq!(dots[0].slot, 0);
        assert_eq!(dots[1].slot, 2);

        // More readings than orbit slots: only the newest TEMP_SLOTS survive,
        // placed on the 12 fixed slots by the head.
        let mut overflow: Vec<Option<f32>> = (0..30).map(|i| Some(50.0 + i as f32)).collect();
        overflow[29] = Some(100.0); // newest reading: hot
        let dots = temp_dots(133.4, &overflow, 11, &no_fades(TEMP_SLOTS), 0);
        assert_eq!(dots.len(), TEMP_SLOTS);
        assert_eq!(dots.last().unwrap().color, theme::TEMP_HOT);
        // Oldest retained reading is sample 18 (68°C) — white.
        assert_eq!(dots.first().unwrap().color, theme::PRIMARY);
        // 12 buffered samples on 12 slots: every slot exactly once.
        let slots: Vec<usize> = dots.iter().map(|d| d.slot).collect();
        let mut distinct = slots.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), TEMP_SLOTS);
    }

    #[test]
    fn temp_fades_flag_half_an_orbit_ahead_and_target_zero() {
        // T18/T20 / v1 temperature/index.tsx: newFades[currentIndex +
        // 0.5·numDots] flags the slot half an orbit (6 slots) ahead of the
        // write head — the slot holding the sample 6 samples old.
        // TEMP_FADE_KEEP is exactly that age; TEMP_FADE_OFFSET the flag
        // distance.
        assert_eq!(TEMP_FADE_KEEP, TEMP_SLOTS / 2);
        assert_eq!(TEMP_FADE_KEEP, 6);
        assert_eq!(TEMP_FADE_OFFSET, 6);

        let mut anims = CpuAnims::new();
        let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
        // Push on orbit slot 3 at t=500: slot 3 clears its fade and slot
        // (3+6) % 12 = 9 starts its 5s fade (opacity 1 → 0, `forwards`).
        anims.on_push(3, &zeroed, 500);
        assert!(!anims.temp_fades[3].is_active(500));
        assert!(anims.temp_fades[9].is_active(500));
        assert_eq!(anims.temp_fades[9].alpha_at(500), 1.0);
        assert!((anims.temp_fades[9].alpha_at(500 + 2_500) - 0.5).abs() < 1e-6);
        assert_eq!(anims.temp_fades[9].alpha_at(500 + FADE_DURATION_MS), 0.0);
        assert!(!anims.temp_fades[9].is_active(500 + FADE_DURATION_MS));
        // The history ring keeps its own, longer flag distance.
        assert!(anims.hist_fades[(3 + HIST_FADE_OFFSET) % HISTORY_SAMPLES].is_active(500));
    }

    #[test]
    fn headless_tick_keeps_the_orbit_visible_with_a_faded_tail() {
        // T20: on the headless tick the orbit's flagged dots (ages 6–11)
        // stay partially visible at render time — v1's "half an orbit of
        // dots, then fade" look — while the newest half-orbit paints at
        // full opacity and nothing floors at a ghost alpha.
        let mut anims = CpuAnims::new();
        let now = push_preseeded(&mut anims, HISTORY_SAMPLES);
        let temps: Vec<Option<f32>> = (0..TEMP_SLOTS).map(|i| Some(50.0 + i as f32)).collect();
        let dots = temp_dots(133.4, &temps, TEMP_SLOTS - 1, &anims.temp_fades, now);
        assert_eq!(dots.len(), TEMP_SLOTS);
        for (i, dot) in dots.iter().enumerate() {
            let age = TEMP_SLOTS - 1 - i;
            if age < TEMP_FADE_KEEP {
                assert_eq!(dot.alpha, 1.0, "age {age} must stay opaque");
            } else {
                // Flagged on the push that aged it past TEMP_FADE_KEEP;
                // elapsed = (age - 5) headless ticks at render.
                let elapsed = (age - (TEMP_FADE_KEEP - 1)) as f32 * HEADLESS_TICK_MS as f32;
                let expected = 1.0 - (elapsed / FADE_DURATION_MS as f32).clamp(0.0, 1.0);
                assert!(dot.alpha > 0.0 && dot.alpha < 1.0, "age {age}: mid-fade");
                assert!(
                    (dot.alpha - expected).abs() < 1e-6,
                    "age {age}: got {}",
                    dot.alpha
                );
            }
        }
    }

    #[test]
    fn preseeded_orbit_mixes_white_and_gradient_dots() {
        // SPEC §6.2: the pre-seeded tail exercises both dot tiers — white
        // dots (<80°C) and white→red gradient dots (80–100°C) in one orbit.
        use ott_core::TelemetryProvider as _;
        let mut mock = ott_core::MockTelemetryProvider::preseeded_60();
        let mut history = CpuHistory::new();
        for _ in 0..ott_core::mock_provider::PRESEED_SAMPLES {
            let snapshot = mock.sample();
            history.push(snapshot.cpu.overall, snapshot.cpu.temp);
        }
        let dots = temp_dots(
            133.4,
            &history.temps(),
            history.temp_newest_slot(),
            &no_fades(TEMP_SLOTS),
            0,
        );
        assert_eq!(dots.len(), TEMP_SLOTS);
        assert!(
            dots.iter().any(|d| d.color == theme::PRIMARY),
            "orbit needs white dots below the 80°C gradient floor"
        );
        assert!(
            dots.iter().any(|d| d.color != theme::PRIMARY),
            "orbit needs at least one dot in the 80–100°C band"
        );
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

    // -- T13: center readout (SPEC §3.2 / §5.1) ------------------------------

    #[test]
    fn center_readout_matches_v1_typography_and_offsets() {
        // At the v1 viewBox scale (r = 145): 30px Exo Light integer at
        // (cx, cy - 5), 12px Exo Bold `CPU` at (cx, cy + 20), both centered.
        let readout = center_readout(VIEWBOX_RADIUS, 0.66);
        assert_eq!(readout.number, "66");
        assert_eq!(readout.label, "CPU");
        assert!(!readout.number.contains('%'), "v1 has no % glyph");
        assert!((readout.number_offset - Vec2::new(0.0, -5.0)).length() < 1e-4);
        assert!((readout.label_offset - Vec2::new(0.0, 20.0)).length() < 1e-4);
        assert!((readout.number_font.size - 30.0).abs() < 1e-4);
        assert!((readout.label_font.size - 12.0).abs() < 1e-4);
        assert_eq!(
            readout.number_font.family,
            egui::FontFamily::Name("Exo-Light".into())
        );
        assert_eq!(
            readout.label_font.family,
            egui::FontFamily::Name("Exo-Bold".into())
        );
    }

    #[test]
    fn center_readout_scales_with_the_dial_and_clamps() {
        // Offsets and font sizes scale with r/145 so proportions hold at any
        // widget size (standard dial r ≈ 133.4, ultrawide r ≈ 254).
        for r in [133.4f32, 254.0] {
            let scale = r / VIEWBOX_RADIUS;
            let readout = center_readout(r, 0.42);
            assert!((readout.number_offset.y - -5.0 * scale).abs() < 1e-4);
            assert!((readout.label_offset.y - 20.0 * scale).abs() < 1e-4);
            assert!((readout.number_font.size - 30.0 * scale).abs() < 1e-3);
            assert!((readout.label_font.size - 12.0 * scale).abs() < 1e-3);
            assert_eq!(readout.number, "42");
        }

        // Integer only (`toFixed(0)`); out-of-range and non-finite samples
        // clamp/degrade instead of panicking.
        assert_eq!(center_readout(133.4, 0.0).number, "0");
        assert_eq!(center_readout(133.4, 1.0).number, "100");
        assert_eq!(center_readout(133.4, 1.5).number, "100");
        assert_eq!(center_readout(133.4, -0.2).number, "0");
        assert_eq!(center_readout(133.4, f32::NAN).number, "0");
        assert_eq!(center_readout(133.4, f32::INFINITY).number, "0");
    }

    #[test]
    fn center_readout_stays_inside_the_temp_orbit() {
        // The readout must breathe inside the 0.3r temp orbit (T12): the
        // number and label ink extents (≈ half the font size, a conservative
        // cap-height estimate) never cross the dot ring, and the two runs do
        // not overlap each other.
        let r = 133.4;
        let readout = center_readout(r, 0.66);
        let number_half = readout.number_font.size * 0.5;
        let label_half = readout.label_font.size * 0.5;
        let number_top = readout.number_offset.y - number_half;
        let number_bottom = readout.number_offset.y + number_half;
        let label_top = readout.label_offset.y - label_half;
        let label_bottom = readout.label_offset.y + label_half;

        assert!(number_top.abs() < TEMP_ORBIT_FRACTION * r);
        assert!(label_bottom < TEMP_ORBIT_FRACTION * r);
        assert!(number_bottom < label_top, "runs must not overlap");
    }

    // -- T14: curved bottom GHz label (SPEC §3.2 / §5.1) ----------------------

    /// Headless painter (no GPU): galley layout is CPU-only, so glyph
    /// geometry is unit-testable without the kittest harness.
    fn label_painter() -> egui::Painter {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::font_definitions());
        egui::Painter::new(ctx, egui::LayerId::background(), Rect::EVERYTHING)
    }

    #[test]
    fn speed_label_text_matches_v1_format() {
        // SPEC §3.2: `"{cur:.2} GHz / {max:.2} GHz"` (e.g. 2.40 GHz / 3.60 GHz).
        assert_eq!(speed_label_text(2.4, 3.6), "2.40 GHz / 3.60 GHz");
        assert_eq!(speed_label_text(11.256, 16.0), "11.26 GHz / 16.00 GHz");
        assert_eq!(speed_label_text(0.0, 0.0), "0.00 GHz / 0.00 GHz");
    }

    #[test]
    fn speed_label_glyphs_ride_symmetrically_on_the_seventy_percent_arc() {
        let r = 133.4;
        let center = egui::pos2(195.0, 175.0);
        let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
        let text = speed_label_text(2.0, 3.6);
        let glyphs = speed_label_glyphs(&label_painter(), center, r, &text, font.clone());
        assert_eq!(glyphs.len(), text.chars().count());
        let rho = SPEED_LABEL_FRACTION * r;

        for glyph in &glyphs {
            // Every baseline center rides the 0.7r mid-band arc exactly.
            let d = glyph.anchor - center;
            assert!((d.length() - rho).abs() < 1e-3);
            // Rotation follows the arc tangent: zero at 6 o'clock.
            assert!((glyph.rotation - (glyph.angle - LABEL_BOTTOM_ANGLE)).abs() < 1e-6);
            // Inside the speed arc's 90° 6-o'clock gap (±45°), so no tick is
            // overdrawn by the label.
            assert!((glyph.angle - LABEL_BOTTOM_ANGLE).abs() < 0.25 * std::f32::consts::PI);
            // Pivot math: rotating the galley-local baseline center around the
            // pivot lands the ink exactly on the arc anchor.
            let galley =
                label_painter().layout_no_wrap(glyph.chr.to_string(), font.clone(), theme::PRIMARY);
            let local = Vec2::new(
                galley.rows[0].row.glyphs[0].pos.x
                    + galley.rows[0].row.glyphs[0].advance_width * 0.5,
                galley.rows[0].row.glyphs[0].pos.y,
            );
            let landed = glyph.pos + rotate_cw(glyph.rotation, local);
            assert!((landed - glyph.anchor).length() < 1e-3);
        }

        // Reading order: angles strictly decrease left→right along the bottom.
        for pair in glyphs.windows(2) {
            assert!(pair[0].angle > pair[1].angle);
        }
        // The run is centered on 6 o'clock: the span midpoint mirrors around
        // π/2 (slack = half the end-advance difference over 2ρ, « 1°).
        let mid = (glyphs[0].angle + glyphs[glyphs.len() - 1].angle) * 0.5;
        assert!((mid - LABEL_BOTTOM_ANGLE).abs() < 0.05);
        // The glyph nearest 6 o'clock is upright (v1 bottom-half textPath).
        let upright = glyphs
            .iter()
            .min_by(|a, b| {
                (a.angle - LABEL_BOTTOM_ANGLE)
                    .abs()
                    .total_cmp(&(b.angle - LABEL_BOTTOM_ANGLE).abs())
            })
            .unwrap();
        assert!(upright.rotation.abs() < 0.05);
    }

    #[test]
    fn speed_label_stays_clear_of_adjacent_rings() {
        // Standard (r≈133.4) and ultrawide (r≈254) dials: the label ink must
        // sit between the per-core annulus outer edge (0.6r) and the history
        // ring inner edge (0.8r), and its angular run must fit the speed
        // arc's 90° gap — at every dial size (font and ρ scale with r).
        for r in [133.4f32, 254.0] {
            let rho = SPEED_LABEL_FRACTION * r;
            let font = theme::exo(SPEED_LABEL_SIZE_VIEWBOX * r / VIEWBOX_RADIUS);
            let painter = label_painter();
            let text = speed_label_text(2.0, 3.6);
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), theme::PRIMARY);
            let row = &galley.rows[0].row;
            let glyph = &row.glyphs[0];
            let ascent = glyph.font_ascent;
            // Line height bounds the descent (leading only grows the bound).
            let descent = glyph.font_height - glyph.font_ascent;

            // Radial: ink stays inside the 0.6r → 0.8r clearance band.
            assert!(rho - ascent > CORE_OUTER_FRACTION * r + 1.0);
            assert!(rho + descent < HISTORY_INNER_FRACTION * r - 1.0);

            // Angular: the full run (all advances) fits the 90° gap.
            let total: f32 = row.glyphs.iter().map(|g| g.advance_width).sum();
            assert!(total / rho < 0.45 * std::f32::consts::PI);
        }
    }

    #[test]
    fn speed_label_glyphs_degrade_gracefully() {
        let painter = label_painter();
        let font = theme::exo(11.0);
        // Empty text or a degenerate radius place nothing (no panics).
        assert!(
            speed_label_glyphs(&painter, egui::pos2(0.0, 0.0), 133.4, "", font.clone()).is_empty()
        );
        assert!(speed_label_glyphs(
            &painter,
            egui::pos2(0.0, 0.0),
            0.0,
            "2.00 GHz / 3.60 GHz",
            font
        )
        .is_empty());
    }
}
