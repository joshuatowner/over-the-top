//! SH4: the GPU temp-orbit layer — the CPU dial's dense dot ring (one dot
//! per available sample on the `0.3r` orbit) submitted as ONE instanced WGSL
//! callback ([`GpuSdfCallback`]) instead of CPU circle tessellation.
//! Strictly behind `--features gpu-shaders`: the default build never
//! compiles this module (the CPU circle tier in [`super::temp`] stays the
//! default path, untouched).
//!
//! Parity contract (SH1 plan §6): the instances come from the widget's own
//! [`temp_dots`] solver — the exact dots the CPU tier tessellates (centers,
//! radii, white→red gradient colors, T20 fade alphas; zero duplicated layout
//! logic) — packed as [`DotInstance`] dots under the SH2 pipeline's
//! premultiplied-gamma output + egui blend state.
//!
//! Chaining (SH4 — the second widget on the shared pipeline): this callback
//! keys its per-widget instance/uniform buffers as `"cpu"` in the shared
//! [`GpuSdfResources`] (the network dotflow keys `"network"`), so both
//! widgets' callbacks coexist in one frame — one pipeline, many widgets
//! (SH1 plan §2).

use eframe::egui::{Rect, Vec2};

use crate::widgets::gpu_shaders::{pipeline::GpuSdfCallback, DotInstance};

use super::temp::{temp_dots, TEMP_ORBIT_FRACTION};
use super::{radial, SlotRing};

/// This widget's key in the shared [`GpuSdfResources`] per-widget state —
/// unique per widget instance in a frame (the SH4 chaining contract; the
/// dashboard paints exactly one CPU dial per frame).
pub(super) const WIDGET_ID: &str = "cpu";

/// The orbit's dots as GPU instances in absolute painter space: one
/// [`DotInstance`] per visible dot (alpha > 0 — the CPU tier's skip rule),
/// at the solver's exact centers/radii/colors. The shared [`temp_dots`]
/// solver is the single source of truth (zero duplicated layout logic); the
/// color is the CPU tier's exact math — gradient color × fade alpha.
pub(super) fn orbit_dot_instances(ring: &SlotRing, temps: &[Option<f32>]) -> Vec<DotInstance> {
    temp_dots(
        ring.radius,
        temps,
        ring.newest_slot,
        ring.fades,
        ring.now_ms,
    )
    .into_iter()
    .filter(|dot| dot.alpha > 0.0)
    .map(|dot| {
        let center = radial(ring.center, dot.angle, dot.radius);
        DotInstance::dot(
            [center.x, center.y],
            dot.dot_radius,
            dot.color.gamma_multiply(dot.alpha),
        )
    })
    .collect()
}

/// Submit the orbit's dots as one instanced callback over the orbit ring's
/// bounding box: every dot rides the `0.3r` ring, so the rect spans the ring
/// ± the largest dot radius + a feather margin (the shader maps the callback
/// rect to clip space — dots outside it would clip away).
pub(super) fn paint_orbit(ring: &SlotRing, temps: &[Option<f32>]) {
    let mut instances = orbit_dot_instances(ring, temps);
    if instances.is_empty() {
        return; // No visible dots this frame: skip the callback entirely.
    }
    let max_dot = instances
        .iter()
        .map(|inst| inst.size[0])
        .fold(0.0_f32, f32::max);
    let half = TEMP_ORBIT_FRACTION * ring.radius + max_dot + 2.0;
    let rect = Rect::from_center_size(ring.center, Vec2::splat(2.0 * half));
    // Instance positions are absolute painter space (the solver's output) →
    // the callback rect's local space (origin = rect min, SH2 POD contract).
    let (origin_x, origin_y) = (rect.min.x, rect.min.y);
    for inst in &mut instances {
        inst.pos = [inst.pos[0] - origin_x, inst.pos[1] - origin_y];
    }
    ring.painter
        .add(GpuSdfCallback::new(WIDGET_ID, rect, instances).into_paint_callback());
}
