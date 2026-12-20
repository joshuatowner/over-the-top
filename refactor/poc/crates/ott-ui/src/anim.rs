//! Pure, deterministic, time-injected animation primitives (T20), mirroring
//! v1's motion layer:
//!
//! - [`LinearInterpolator`] — port of
//!   `src/ts/data/observable/linearInterpolatedObservable.ts`: tracks
//!   `(old_value, old_time) → (new_value, new_time)` and returns the value
//!   lagging one update period behind the source (`now - period`, clamped to
//!   `new_time`). v1 feeds it the CPU speed so the speed arc sweeps smoothly
//!   between polls instead of jumping.
//! - [`EaseValue`] — the 250ms CSS `ease-in-out` (`src/scss/cpu.scss`:
//!   `.cpu-cores-bar { transition: transform 250ms ease-in-out }`) applied to
//!   the per-core radial bars.
//! - [`FadeOut`] — the 5s wall-clock `1.0 → 0.0` fade (`src/scss/main.scss`:
//!   `.cpu-fade-out, .fade-out { animation: fadeOut 5s forwards }`, keyframe
//!   opacity 1 → 0, `forwards`).
//!
//! Every helper takes the current time (`now_ms`) as an argument — no
//! wall-clock reads inside — so live mode can drive them from the system
//! clock (with `ctx.request_repaint_after` scheduling) while headless
//! snapshots stay byte-deterministic under the frozen/virtual
//! [`HEADLESS_TICK_MS`] clock.

/// v1 `fadeOut` keyframe duration (`src/scss/main.scss:50-61`): opacity ramps
/// 1 → 0 over 5s and **stays** at 0 (`forwards`).
pub const FADE_DURATION_MS: u64 = 5_000;
/// v1 `.cpu-cores-bar` transition duration (`src/scss/cpu.scss:6-9`).
pub const EASE_DURATION_MS: u64 = 250;
/// Deterministic headless animation tick (ms per pushed sample). Chosen so
/// the 5s v1 fade spans exactly the 15-slot quarter-ring fade window of the
/// history ring — `ceil(FADE_DURATION_MS / 15)` — so frozen-time snapshots
/// show the full 1 → 0 fade ramp (the oldest slot landing at **exactly** 0.0)
/// instead of the truncated ramp a 1s-per-sample tick would produce. Live
/// mode ignores this constant and uses the wall clock.
pub const HEADLESS_TICK_MS: u64 = 334;

// ---------------------------------------------------------------------------
// LinearInterpolator (v1 `LinearInterpolatedObservable`)
// ---------------------------------------------------------------------------

/// Lagged linear interpolation of a value stream (v1
/// `linearInterpolatedObservable.ts`): keeps the previous `(value, time)`
/// pair and linearly walks from the old value toward the new one over the
/// **period between the last two updates**, evaluated at `now - period`
/// (clamped to `new_time`) — the rendered value therefore trails the source
/// by exactly one update period, which is what makes v1's speed arc sweep
/// smoothly between 1s polls.
///
/// Faithful to the v1 degenerate branches: before the first update the value
/// reads `0.0`; with only an old value (new cleared) it holds the old value;
/// two updates at the same timestamp collapse the period to zero and jump
/// straight to the new value (v1 would divide by zero here).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LinearInterpolator {
    old_value: Option<f32>,
    old_time: Option<u64>,
    new_value: Option<f32>,
    new_time: Option<u64>,
}

impl LinearInterpolator {
    /// A fresh interpolator: nothing received yet, reads [`Self::value_at`]
    /// as `0.0` (v1 `getUpdate` returns 0 with no old value).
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
                // hold the old value instead).
                let t = now_ms.saturating_sub(period).min(new_t);
                let percent = ((t - old_t) as f32 / period as f32).clamp(0.0, 1.0);
                old_v + (new_v - old_v) * percent
            }
            // v1: `else if (this.oldValue !== undefined) return this.oldValue`.
            (Some(old_v), _, _, _) => old_v,
            // v1: `else return 0`.
            _ => 0.0,
        }
    }

    /// `true` once the walk has caught up to the newest sample (the value
    /// will not change for any later `now`). Used to gate live-mode repaint
    /// scheduling: while un-settled, animations still need frames.
    pub fn is_settled(&self, now_ms: u64) -> bool {
        match (self.old_time, self.new_value, self.new_time) {
            (Some(old_t), Some(_), Some(new_t)) => {
                let period = new_t.saturating_sub(old_t);
                now_ms >= new_t.saturating_add(period)
            }
            _ => true,
        }
    }
}

// ---------------------------------------------------------------------------
// EaseValue (v1 `.cpu-cores-bar` 250ms ease-in-out transition)
// ---------------------------------------------------------------------------

/// A value easing from `from` to `to` over [`EASE_DURATION_MS`] with the CSS
/// `ease-in-out` cubic-bezier(0.42, 0, 0.58, 1) timing curve (v1
/// `cpu.scss`: `.cpu-cores-bar { transition: transform 250ms ease-in-out }`),
/// which drives the per-core radial bar scales.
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
    /// transition retargets from the *current* animated value, so
    /// mid-flight retargets stay continuous).
    pub fn retarget(&mut self, to: f32, now_ms: u64) {
        self.from = self.value_at(now_ms);
        self.to = to;
        self.start_ms = now_ms;
    }

    /// The eased value at `now_ms`: `from + (to - from) · ease(progress)`,
    /// progress clamped into 0..=1 (before the start / after the end the
    /// value holds its endpoints exactly).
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

// ---------------------------------------------------------------------------
// FadeOut (v1 `fadeOut 5s forwards`)
// ---------------------------------------------------------------------------

/// A wall-clock `1.0 → 0.0` fade (v1 `main.scss`: `animation: fadeOut 5s
/// forwards`, keyframe opacity 1 → 0): fully visible until [`Self::start`],
/// then linear to **exactly** 0.0 at `start + FADE_DURATION_MS` and held at
/// 0 afterwards (`forwards`). `None` (never flagged) reads 1.0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FadeOut(Option<u64>);

impl FadeOut {
    /// A fade that has not started (fully visible).
    pub fn new() -> Self {
        Self(None)
    }

    /// Begin (or restart) the fade at `now_ms`.
    pub fn start(&mut self, now_ms: u64) {
        self.0 = Some(now_ms);
    }

    /// Clear the flag (v1 removes the `cpu-fade-out` class when the slot is
    /// rewritten): back to fully visible, animation clock stopped.
    pub fn reset(&mut self) {
        self.0 = None;
    }

    /// Opacity at `now_ms`: 1.0 before/without a start, linear 1 → 0 across
    /// [`FADE_DURATION_MS`], clamped to exactly 0.0 afterwards.
    pub fn alpha_at(&self, now_ms: u64) -> f32 {
        match self.0 {
            None => 1.0,
            Some(start) => {
                let elapsed = now_ms.saturating_sub(start) as f32;
                (1.0 - (elapsed / FADE_DURATION_MS as f32).clamp(0.0, 1.0)).max(0.0)
            }
        }
    }

    /// `true` while a fade is in flight at `now_ms` (used to gate live-mode
    /// repaint scheduling; finished/never-started fades need no frames).
    pub fn is_active(&self, now_ms: u64) -> bool {
        self.0
            .is_some_and(|start| now_ms < start.saturating_add(FADE_DURATION_MS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -- LinearInterpolator (v1 linearInterpolatedObservable.ts) ------------

    #[test]
    fn interpolator_lags_one_period_then_walks_old_to_new() {
        let mut it = LinearInterpolator::new();
        // v1: with no old value yet, reads 0.
        assert_eq!(it.value_at(0), 0.0);
        // First update: still reads 0 (oldValue undefined in v1).
        it.update(0.2, 0);
        assert_eq!(it.value_at(0), 0.0);
        assert_eq!(
            it.value_at(1_000),
            0.0,
            "single sample: nothing to interpolate"
        );
        // Second update at t=1000: period = 1000, the walk runs 0→0.2 over
        // [1000, 2000] evaluated at now - period.
        it.update(0.8, 1_000);
        // Start of the lag window: holds the OLD value.
        assert!((it.value_at(1_000) - 0.2).abs() < 1e-6);
        assert!((it.value_at(1_000) - it.value_at(0)).abs() < 1e-6);
        // Mid window: halfway between old and new.
        assert!((it.value_at(1_500) - 0.5).abs() < 1e-6);
        // End of the window: exactly the new value (clamped at new_time).
        assert!((it.value_at(2_000) - 0.8).abs() < 1e-6);
        // Past the window: holds the new value.
        assert!((it.value_at(9_000) - 0.8).abs() < 1e-6);
        // Settled exactly when the walk catches up (now >= new + period).
        assert!(!it.is_settled(1_999));
        assert!(it.is_settled(2_000));
    }

    #[test]
    fn interpolator_clamps_and_degenerates() {
        let mut it = LinearInterpolator::new();
        it.update(1.0, 500);
        it.update(0.0, 500); // zero period: jump straight to the new value.
        assert!((it.value_at(500) - 0.0).abs() < 1e-6);
        assert!((it.value_at(9_999) - 0.0).abs() < 1e-6);
        assert!(it.is_settled(500), "zero period settles immediately");

        let mut it = LinearInterpolator::new();
        it.update(1.0, 0);
        it.update(0.0, 1_000);
        // Pre-update `now` never extrapolates below the old value.
        assert!((it.value_at(0) - 1.0).abs() < 1e-6);
        // Monotone walk across the window.
        let mut prev = f32::MAX;
        for now in (0..=2_000u64).step_by(100) {
            let v = it.value_at(now);
            assert!(v <= prev + 1e-6);
            assert!((0.0..=1.0).contains(&v));
            prev = v;
        }
    }

    // -- EaseValue (v1 250ms ease-in-out) ------------------------------------

    #[test]
    fn ease_value_hits_start_mid_end_exactly() {
        let mut e = EaseValue::new();
        assert_eq!(e.value_at(0), 0.0, "v1 bars start at scale 0");
        e.retarget(1.0, 100);
        // Start: holds `from`.
        assert!((e.value_at(100) - 0.0).abs() < 1e-6);
        // Mid: the symmetric ease-in-out curve maps 0.5 → 0.5.
        assert!((e.value_at(100 + EASE_DURATION_MS / 2) - 0.5).abs() < 1e-3);
        // End: exactly `to`, and held afterwards.
        assert!((e.value_at(100 + EASE_DURATION_MS) - 1.0).abs() < 1e-6);
        assert!((e.value_at(100 + 10 * EASE_DURATION_MS) - 1.0).abs() < 1e-6);
        assert!(!e.is_settled(100 + EASE_DURATION_MS - 1));
        assert!(e.is_settled(100 + EASE_DURATION_MS));
    }

    #[test]
    fn ease_value_curve_is_monotone_s_and_clamps() {
        // The bezier itself: endpoints exact, symmetric midpoint, monotone.
        assert!((ease_in_out(0.0)).abs() < 1e-6);
        assert!((ease_in_out(1.0) - 1.0).abs() < 1e-6);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-3);
        let mut prev = -1.0f32;
        for i in 0..=100 {
            let y = ease_in_out(i as f32 / 100.0);
            assert!(y >= prev - 1e-6, "ease must be monotone");
            assert!((-1e-6..=1.0 + 1e-6).contains(&y));
            prev = y;
        }
        // Ease-in-out is slower than linear at the start, faster mid… and
        // clamps outside [0,1] progress.
        let mut e = EaseValue::new();
        e.retarget(10.0, 0);
        assert!(e.value_at(60) < 6.0, "ease-in starts slow");
        assert!((e.value_at(0) - 0.0).abs() < 1e-6);
        assert!((e.value_at(99_999) - 10.0).abs() < 1e-6);
        // Mid-flight retarget continues from the current animated value.
        let mut e = EaseValue::new();
        e.retarget(1.0, 0);
        let midway = e.value_at(125);
        e.retarget(0.0, 125);
        assert!(
            (e.value_at(125) - midway).abs() < 1e-6,
            "continuous retarget"
        );
        assert!((e.value_at(375) - 0.0).abs() < 1e-6);
    }

    // -- FadeOut (v1 fadeOut 5s forwards) ------------------------------------

    #[test]
    fn fade_out_ramps_one_to_exactly_zero_over_five_seconds() {
        let f = FadeOut::new();
        assert_eq!(f.alpha_at(0), 1.0, "unflagged reads fully visible");
        assert!(!f.is_active(0));

        let mut f = FadeOut::new();
        f.start(1_000);
        // Just flagged: still fully visible (v1 animation starts at opacity 1).
        assert_eq!(f.alpha_at(1_000), 1.0);
        assert!(f.is_active(1_000));
        // Quarter / half / four-fifths of the 5s window.
        assert!((f.alpha_at(1_000 + 1_250) - 0.75).abs() < 1e-6);
        assert!((f.alpha_at(1_000 + 2_500) - 0.5).abs() < 1e-6);
        assert!((f.alpha_at(1_000 + 4_000) - 0.2).abs() < 1e-6);
        // EXACTLY 0.0 at the 5s mark — and held at 0 (`forwards`).
        assert_eq!(f.alpha_at(1_000 + FADE_DURATION_MS), 0.0);
        assert_eq!(f.alpha_at(1_000 + 10 * FADE_DURATION_MS), 0.0);
        assert!(!f.is_active(1_000 + FADE_DURATION_MS));
        // Monotone ramp into zero, never negative.
        let mut prev = f32::MAX;
        for elapsed in (0..=FADE_DURATION_MS).step_by(50) {
            let a = f.alpha_at(1_000 + elapsed);
            assert!(a <= prev + 1e-6);
            assert!((0.0..=1.0).contains(&a));
            prev = a;
        }
    }

    #[test]
    fn fade_out_reset_restarts_and_pre_start_reads_one() {
        let mut f = FadeOut::new();
        f.start(0);
        assert_eq!(f.alpha_at(0), 1.0);
        // Restarting mid-fade re-arms the clock from 1.0.
        f.start(3_000);
        assert_eq!(f.alpha_at(3_000), 1.0);
        assert!((f.alpha_at(5_500) - 0.5).abs() < 1e-6);
        // Reset clears the flag (slot rewritten): visible again.
        f.reset();
        assert_eq!(f.alpha_at(8_000), 1.0);
        assert!(!f.is_active(8_000));
    }
}
