//! Pure, deterministic, time-injected animation primitives (T20) mirroring
//! v1's motion layer: every helper takes `now_ms` as an argument — no
//! wall-clock reads inside — so live mode drives them from the system clock
//! while headless snapshots stay byte-deterministic under the frozen
//! [`HEADLESS_TICK_MS`] virtual clock.

/// v1 `fadeOut` keyframe duration (`src/scss/main.scss:50-61`).
pub const FADE_DURATION_MS: u64 = 5_000;
/// v1 `.cpu-cores-bar` transition duration (`src/scss/cpu.scss:6-9`).
pub const EASE_DURATION_MS: u64 = 250;
/// Deterministic headless animation tick (ms per pushed sample):
/// `ceil(FADE_DURATION_MS / 15)` makes the 5s v1 fade span exactly the
/// 15-slot quarter-ring window, so frozen snapshots show the full 1 → 0 ramp
/// (oldest slot at **exactly** 0.0). Live mode uses the wall clock instead.
pub const HEADLESS_TICK_MS: u64 = 334;

/// F7 repaint tiers (ms between frames while a primitive moves): the 250ms
/// per-core ease (v1 CSS transition) wants frame-accurate steps, the lagged
/// speed-arc walk stays smooth at ~15Hz, and the slow linear fades are
/// imperceptible at ~4Hz — together they replace F1's always-on 33ms re-arm.
pub const EASE_REPAINT_MS: u64 = 33;
/// Coarser tier for the lagged speed-arc walk (still ~15Hz while it moves).
pub const WALK_REPAINT_MS: u64 = 66;
/// Coarsest tier for the slow linear fades (dial history/temp + hex badges).
pub const FADE_REPAINT_MS: u64 = 250;

/// Lagged linear interpolation of a value stream (v1
/// `linearInterpolatedObservable.ts`): the rendered value trails the source
/// by one update period, which is what makes v1's speed arc sweep smoothly
/// between 1s polls. Degenerate branches mirror v1: no update reads `0.0`;
/// an old-only value holds; a zero period collapses straight to the new
/// value (v1 would divide by zero here).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LinearInterpolator {
    old_value: Option<f32>,
    old_time: Option<u64>,
    new_value: Option<f32>,
    new_time: Option<u64>,
}

impl LinearInterpolator {
    /// A fresh interpolator: reads [`Self::value_at`] as `0.0` until fed.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a new source sample at `now_ms` (v1 `receiveUpdate`: the
    /// current new pair shifts to old, the sample becomes the new value).
    pub fn update(&mut self, next: f32, now_ms: u64) {
        self.old_value = self.new_value;
        self.old_time = self.new_time;
        self.new_value = Some(next);
        self.new_time = Some(now_ms);
    }

    /// The interpolated value at `now_ms` (v1 `getUpdate`): linear walk from
    /// the old value to the new one over the last update period, evaluated
    /// at `now - period` and clamped into `[old_time, new_time]`.
    pub fn value_at(&self, now_ms: u64) -> f32 {
        match (self.old_value, self.old_time, self.new_value, self.new_time) {
            (Some(old_v), Some(old_t), Some(new_v), Some(new_t)) => {
                let period = new_t.saturating_sub(old_t);
                if period == 0 {
                    return new_v;
                }
                // v1: `currentTime = now - (newTime - oldTime)`, clamped to
                // `newTime`; percent over the old→new span, clamped (v1
                // extrapolates below `old_value` for pre-update `now`; we
                // hold the old value instead — `saturating_sub` keeps the
                // percent at 0 when `now` lands before `old_time`, e.g. when
                // a sample is timestamped on the poller's clock and evaluated
                // on the UI's).
                let t = now_ms.saturating_sub(period).min(new_t);
                let percent = ((t.saturating_sub(old_t)) as f32 / period as f32).clamp(0.0, 1.0);
                old_v + (new_v - old_v) * percent
            }
            // v1: `else if (this.oldValue !== undefined) return this.oldValue`.
            (Some(old_v), _, _, _) => old_v,
            // v1: `else return 0`.
            _ => 0.0,
        }
    }

    /// `true` once the walk has caught up to the newest sample; gates
    /// live-mode repaint scheduling (un-settled animations still need frames).
    pub fn is_settled(&self, now_ms: u64) -> bool {
        match (self.old_time, self.new_value, self.new_time) {
            (Some(old_t), Some(_), Some(new_t)) => {
                let period = new_t.saturating_sub(old_t);
                now_ms >= new_t.saturating_add(period)
            }
            _ => true,
        }
    }

    /// The instant the walk completes (`new_time + period`); `None` before a
    /// second sample lands (F7: repaint scheduling snaps to this event).
    pub fn settles_at(&self) -> Option<u64> {
        let old_t = self.old_time?;
        let new_t = self.new_time?;
        Some(new_t.saturating_add(new_t.saturating_sub(old_t)))
    }

    /// `true` while the walk actively moves the rendered value — a settled
    /// walk, or one whose endpoints are equal, changes nothing on screen
    /// (F7: static walks schedule no frames).
    pub fn is_walking(&self, now_ms: u64) -> bool {
        !self.is_settled(now_ms)
            && self
                .old_value
                .is_some_and(|old| self.new_value.is_some_and(|new| old != new))
    }

    /// O4: signed change of the newest walk (`new − old`); `0.0` unless both
    /// endpoints exist. The repaint scheduler dirty-gates walks whose visual
    /// size falls below the rendered arc's resolution (`widgets::cpu`).
    pub fn delta(&self) -> f32 {
        match (self.old_value, self.new_value) {
            (Some(old), Some(new)) => new - old,
            _ => 0.0,
        }
    }
}

/// A value easing `from → to` over [`EASE_DURATION_MS`] with the CSS
/// `ease-in-out` curve (v1 `.cpu-cores-bar { transition: transform 250ms
/// ease-in-out }`), driving the per-core radial bar scales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EaseValue {
    from: f32,
    to: f32,
    start_ms: u64,
}

impl Default for EaseValue {
    fn default() -> Self {
        // v1 bars start at scale 0 and transition to their first value.
        Self {
            from: 0.0,
            to: 0.0,
            start_ms: 0,
        }
    }
}

impl EaseValue {
    /// A fresh ease at 0 (v1's pre-transition bar scale).
    pub fn new() -> Self {
        Self::default()
    }

    /// Start easing toward `to` from the value held at `now_ms` (a CSS
    /// transition retargets from the *current* value, so mid-flight
    /// retargets stay continuous).
    pub fn retarget(&mut self, to: f32, now_ms: u64) {
        self.from = self.value_at(now_ms);
        self.to = to;
        self.start_ms = now_ms;
    }

    /// O4: signed change of this transition (`to − from`). The repaint
    /// scheduler dirty-gates eases whose total move stays below its visual
    /// threshold (`widgets::cpu`) — a stable target retargets to a δ=0 ease
    /// that would otherwise arm frames rendering identical pixels.
    pub fn delta(&self) -> f32 {
        self.to - self.from
    }

    /// The eased value at `now_ms`: `from + (to - from) · ease(progress)`,
    /// progress clamped into 0..=1 (endpoints held exactly).
    pub fn value_at(&self, now_ms: u64) -> f32 {
        let progress =
            (now_ms.saturating_sub(self.start_ms) as f32 / EASE_DURATION_MS as f32).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * ease_in_out(progress)
    }

    /// `true` once the transition has finished at `now_ms` (no later frame
    /// changes the value).
    pub fn is_settled(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= EASE_DURATION_MS
    }

    /// The instant this transition finishes (`start_ms + EASE_DURATION_MS`;
    /// F7: repaint scheduling snaps to this event).
    pub fn ends_at_ms(&self) -> u64 {
        self.start_ms.saturating_add(EASE_DURATION_MS)
    }
}

/// CSS `ease-in-out` = cubic-bezier(0.42, 0, 0.58, 1): eased progress for a
/// linear progress input, with `f(0) = 0`, `f(1) = 1` and the point
/// symmetry `f(0.5) = 0.5`.
fn ease_in_out(x: f32) -> f32 {
    cubic_bezier_y(x, 0.42, 0.0, 0.58, 1.0)
}

/// y of the cubic bezier `P0=(0,0) P1=(x1,y1) P2=(x2,y2) P3=(1,1)` at the
/// parameter whose x matches `x`, solved by bisection on the monotonic x(t)
/// (robust for any control-point pair, no derivative edge cases).
fn cubic_bezier_y(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..32 {
        let mid = (lo + hi) * 0.5;
        if bezier_component(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier_component((lo + hi) * 0.5, y1, y2)
}

/// One component of the cubic bezier with `P0 = 0`, `P3 = 1`:
/// `3(1-t)²t·c1 + 3(1-t)t²·c2 + t³`.
fn bezier_component(t: f32, c1: f32, c2: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * c1 + 3.0 * u * t * t * c2 + t * t * t
}

/// Wall-clock `1.0 → 0.0` fade (v1 `main.scss`: `animation: fadeOut 5s
/// forwards`): fully visible until [`Self::start`], then linear to **exactly**
/// 0.0 at `start + duration_ms`, held at 0 afterwards. `None` reads 1.0.
/// The default window is the v1 5s fade; [`Self::with_duration`] builds a
/// fade tied to another cadence (F5: the hexagon badges use their probe
/// interval).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FadeOut {
    start: Option<u64>,
    duration_ms: u64,
}

impl Default for FadeOut {
    fn default() -> Self {
        Self {
            start: None,
            duration_ms: FADE_DURATION_MS,
        }
    }
}

impl FadeOut {
    /// A fade that has not started (fully visible) over the v1 5s window.
    pub fn new() -> Self {
        Self::default()
    }

    /// A fade over a custom window (never zero — keeps `alpha_at` division
    /// safe for degenerate intervals).
    pub fn with_duration(duration_ms: u64) -> Self {
        Self {
            start: None,
            duration_ms: duration_ms.max(1),
        }
    }

    /// Begin (or restart) the fade at `now_ms`.
    pub fn start(&mut self, now_ms: u64) {
        self.start = Some(now_ms);
    }

    /// Clear the flag (v1 removes the `cpu-fade-out` class when the slot is
    /// rewritten): back to fully visible, animation clock stopped.
    pub fn reset(&mut self) {
        self.start = None;
    }

    /// Opacity at `now_ms`.
    pub fn alpha_at(&self, now_ms: u64) -> f32 {
        match self.start {
            None => 1.0,
            Some(start) => {
                let elapsed = now_ms.saturating_sub(start) as f32;
                (1.0 - (elapsed / self.duration_ms as f32).clamp(0.0, 1.0)).max(0.0)
            }
        }
    }

    /// `true` while a fade is in flight at `now_ms` (used to gate live-mode
    /// repaint scheduling; finished/never-started fades need no frames).
    pub fn is_active(&self, now_ms: u64) -> bool {
        self.start
            .is_some_and(|start| now_ms < start.saturating_add(self.duration_ms))
    }

    /// The instant this fade reaches 0 (`start + duration_ms`); `None` before
    /// it starts (F7: repaint scheduling snaps to this event).
    pub fn ends_at_ms(&self) -> Option<u64> {
        self.start
            .map(|start| start.saturating_add(self.duration_ms))
    }
}

#[cfg(test)]
mod tests;
