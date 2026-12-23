//! SH3: the GPU dot layer — the network widget's dot middle tier submitted
//! as ONE instanced WGSL callback ([`GpuSdfCallback`]) over both lane bands
//! instead of CPU circle tessellation. Strictly behind `--features
//! gpu-shaders`: the default build never compiles this module.
//!
//! Parity contract (SH1 plan §6): the instances come from the widget's own
//! layout solver ([`lane_dot_instances`] → `lane_dot_centers` — the exact
//! centers the CPU tier tessellates), at `DOT_RADIUS` in `theme::PRIMARY`,
//! under the SH2 pipeline's premultiplied-gamma output + egui blend state.
//!
//! Layering: the callback is submitted after both lanes' back guides + front
//! lines and before the legend/guardrails. The dots never geometrically
//! overlap the front tier (the 10px tick bands and boundary lines sit a dot
//! radius clear of the lane rows), so the paint order stays visually
//! identical to the CPU path while the guardrails keep painting on top.
//!
//! One callback per widget per frame (both lanes ride it), keyed `"network"`
//! in the shared [`GpuSdfResources`](crate::widgets::gpu_shaders::pipeline::GpuSdfResources):
//! SH4 gave the shared instance/uniform buffers per-widget IDs, so this
//! callback coexists with other widgets' callbacks (e.g. the CPU dial temp
//! orbit) in the same frame — no cross-widget instance overwrites.

use eframe::egui::Painter;

use super::lanes::{lane_dot_instances, Lane};
use super::LaneGeometry;
use crate::widgets::gpu_shaders::pipeline::GpuSdfCallback;

/// Submit both lanes' dots as one instanced callback spanning the two lane
/// bands (`geo.up` ∪ `geo.down` — the shader maps the callback rect to the
/// full clip space, so dots outside it would clip away).
pub(super) fn paint_dot_layer(painter: &Painter, geo: &LaneGeometry, up: &Lane, down: &Lane) {
    let mut instances = Vec::new();
    instances.extend(lane_dot_instances(geo.up, false, up));
    instances.extend(lane_dot_instances(geo.down, true, down));
    if instances.is_empty() {
        return; // No dots this frame: skip the callback entirely.
    }
    let rect = geo.up.union(geo.down);
    // Instance positions are absolute painter space (the solver's output) →
    // the callback rect's local space (origin = rect min, SH2 POD contract).
    let (origin_x, origin_y) = (rect.min.x, rect.min.y);
    for inst in &mut instances {
        inst.pos = [inst.pos[0] - origin_x, inst.pos[1] - origin_y];
    }
    painter.add(GpuSdfCallback::new("network", rect, instances).into_paint_callback());
}
