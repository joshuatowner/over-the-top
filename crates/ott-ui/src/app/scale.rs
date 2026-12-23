//! W3 (loop `port-var-c-and-netbar`): logical UI zoom for high-res / huge
//! raw-pixel displays.
//!
//! `var_c`'s proportions are tuned for the ~1440–1920pt desktop canvas (the
//! accepted 1440×900 / 1920×1080 anchor tables). On a huge raw-pixel monitor
//! — e.g. a 3840×2160 4K panel at the platform's 1× scale — the point
//! viewport balloons to 3840×2160 and every widget shrinks into a vast void.
//! Windowed runs (live poller or `--demo`) therefore apply a clean logical
//! zoom through [`egui::Context::set_pixels_per_point`], keeping the point
//! viewport inside [`SWEET_SPOT_MAX_PT`]. Headless snapshot runs use the
//! direct provider and never touch ppp (deterministic `ppp = 1.0`).
//!
//! Auto never *degrades* a canvas: the zoom only fires on giant canvases
//! (> [`AUTO_ZOOM_MIN_PT`]) and only when the zoomed viewport still keeps
//! [`SWEET_SPOT_MIN_PT`] of height — below that, var_c's band gates would
//! drop the net/ping panels (the accepted 2400×600 ultrawide row and
//! every ≤2400pt table stay untouched at ppp 1.0).

use eframe::egui;

/// var_c's sweet-spot maximum dimension in points — the 1920×1080 anchor of
/// the accepted layout tables.
pub const SWEET_SPOT_MAX_PT: f32 = 1920.0;

/// Auto-zoom gate: only canvases wider than 1.5× the sweet spot (2880pt —
/// 4K/5K/8K class) are "giant raw-pixel" monitors; the accepted 1440–2400pt
/// tables (incl. the 2400×600 ultrawide row and QHD windows) stay untouched.
pub const AUTO_ZOOM_MIN_PT: f32 = 2880.0;

/// Short-canvas floor: a zoomed viewport must keep at least the 1440×900
/// anchor's 900pt of height, or var_c's band gates would drop panels
/// (short standard windows lose the net/ping bands).
pub const SWEET_SPOT_MIN_PT: f32 = 900.0;

/// Sanity clamp on the explicit `ui_scale`: 0.5× zoom-out … 4× (8K at the
/// sweet spot) covers every sane display.
pub const MIN_UI_SCALE: f32 = 0.5;
pub const MAX_UI_SCALE: f32 = 4.0;

/// W3: resolve the pixels-per-point a windowed run should apply, or `None`
/// when the current setting is already right (no repaint churn).
///
/// * `configured > 0.0` — the explicit user scale (the user's choice wins),
///   clamped to [`MIN_UI_SCALE`]..=[`MAX_UI_SCALE`];
/// * `configured <= 0.0` (auto) — two gates, then a clean step:
///   1. the raw canvas (`point_size × current`) must exceed
///      [`AUTO_ZOOM_MIN_PT`] — giant-monitor class only;
///   2. the zoomed viewport must keep [`SWEET_SPOT_MIN_PT`] of height, so
///      the recipe never degrades into a dropped-panel layout;
///   3. target = the next clean 0.25 step of `physical / SWEET_SPOT_MAX_PT`
///      (a 4K panel lands exactly on 2.0 → 1920×1080pt), never shrinking
///      below `current` (the platform HiDPI scale is sacred).
pub fn resolve_pixels_per_point(
    configured: f32,
    current: f32,
    point_size: egui::Vec2,
) -> Option<f32> {
    let target = if configured > 0.0 {
        configured.clamp(MIN_UI_SCALE, MAX_UI_SCALE)
    } else {
        let physical_max = point_size.x.max(point_size.y).max(0.0) * current;
        if physical_max <= AUTO_ZOOM_MIN_PT {
            return None; // Not a giant canvas: the accepted tables stay.
        }
        let stepped = (physical_max / SWEET_SPOT_MAX_PT * 4.0).ceil() / 4.0;
        let physical_h = point_size.y.max(0.0) * current;
        if physical_h / stepped < SWEET_SPOT_MIN_PT {
            return None; // The zoom would degrade a short canvas.
        }
        stepped.max(current) // Auto only ever zooms IN.
    };
    if (target - current).abs() < 0.001 {
        None
    } else {
        Some(target)
    }
}

/// Apply the W3 logical zoom for one windowed frame: resolves
/// [`resolve_pixels_per_point`] against the current viewport and pushes it
/// through [`egui::Context::set_pixels_per_point`] (active at the next pass;
/// egui requests the repaint itself).
pub(super) fn apply_zoom(ctx: &egui::Context, configured: f32) {
    let point_size = ctx.viewport_rect().size();
    if let Some(target) = resolve_pixels_per_point(configured, ctx.pixels_per_point(), point_size) {
        ctx.set_pixels_per_point(target);
    }
}

impl super::OverTheTopApp {
    /// W3: windowed runs (live poller or `--demo` timed repaint) keep var_c's
    /// sweet-spot proportions on huge raw-pixel displays; headless direct
    /// mode stays deterministic at `ppp = 1.0` and never touches the zoom.
    pub(super) fn apply_windowed_zoom(&self, ui: &egui::Ui) {
        if self.poller.is_none() && self.demo_repaint.is_none() {
            return;
        }
        apply_zoom(ui.ctx(), self.config.ui_scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auto on a 4K panel at 1×: 3840pt raw → exactly 2.0 (1920×1080pt,
    /// var_c's sweet spot — an accepted anchor table).
    #[test]
    fn auto_zooms_4k_to_two() {
        let got = resolve_pixels_per_point(0.0, 1.0, egui::vec2(3840.0, 2160.0));
        assert_eq!(got, Some(2.0));
    }

    /// Auto inside the accepted range (1440×900, 1920×1080, the 2400×600
    /// ultrawide row, QHD windows) is a no-op — no repaint churn, no
    /// degraded tables.
    #[test]
    fn auto_is_a_noop_inside_the_accepted_range() {
        for size in [
            egui::vec2(1440.0, 900.0),
            egui::vec2(1920.0, 1080.0),
            egui::vec2(2400.0, 600.0),
            egui::vec2(2560.0, 1440.0),
        ] {
            assert_eq!(
                resolve_pixels_per_point(0.0, 1.0, size),
                None,
                "{size:?} must not zoom"
            );
        }
    }

    /// Auto refuses any zoom that would push the viewport below the 900pt
    /// short-canvas floor (var_c's band gates would drop panels there).
    #[test]
    fn auto_refuses_zooms_that_would_degrade_short_canvases() {
        // 3440×1440 ultrawide at 1×: the 2.0 step would leave 1720×720pt —
        // too short for the standard regime's net/ping bands.
        assert_eq!(
            resolve_pixels_per_point(0.0, 1.0, egui::vec2(3440.0, 1440.0)),
            None
        );
        // 4K-width but short (3840×1080): the 2.0 step would leave 540pt.
        assert_eq!(
            resolve_pixels_per_point(0.0, 1.0, egui::vec2(3840.0, 1080.0)),
            None
        );
        // Just past the giant gate but far too short.
        assert_eq!(
            resolve_pixels_per_point(0.0, 1.0, egui::vec2(2900.0, 1000.0)),
            None
        );
    }

    /// Auto steps up in clean 0.25 quarters past the gates, and never
    /// shrinks below an already-applied scale.
    #[test]
    fn auto_steps_up_in_quarters_and_never_shrinks() {
        // 3000pt raw → 1.5625 steps → ceil to 1.75 (1714×1143pt, healthy).
        assert_eq!(
            resolve_pixels_per_point(0.0, 1.0, egui::vec2(3000.0, 2000.0)),
            Some(1.75)
        );
        // Already zoomed to 2.0 and the window shrank (1500×1000pt = 3000pt
        // raw): the step would ask for 1.75, but auto never shrinks — stays.
        assert_eq!(
            resolve_pixels_per_point(0.0, 2.0, egui::vec2(1500.0, 1000.0)),
            None
        );
        // 8K at 1× → exactly 4.0 (1920×1080pt).
        assert_eq!(
            resolve_pixels_per_point(0.0, 1.0, egui::vec2(7680.0, 4320.0)),
            Some(4.0)
        );
    }

    /// Explicit scales win over auto, clamp to the sanity band, and skip the
    /// apply when they match the current ppp.
    #[test]
    fn explicit_scale_clamps_and_skips_noops() {
        assert_eq!(
            resolve_pixels_per_point(1.5, 1.0, egui::vec2(1440.0, 900.0)),
            Some(1.5)
        );
        assert_eq!(
            resolve_pixels_per_point(99.0, 1.0, egui::vec2(1440.0, 900.0)),
            Some(MAX_UI_SCALE)
        );
        assert_eq!(
            resolve_pixels_per_point(-2.0, 1.0, egui::vec2(3840.0, 2160.0)),
            Some(2.0),
            "negative/zero falls back to auto"
        );
        // Explicit matching the current ppp: nothing to apply.
        assert_eq!(
            resolve_pixels_per_point(1.0, 1.0, egui::vec2(1440.0, 900.0)),
            None
        );
    }
}
