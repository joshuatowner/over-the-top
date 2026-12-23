//! SH2 GPU instanced shader POC — the reusable instanced SDF dot/rect
//! grammar shared by every widget (Network dotflow, CPU dial ring).
//!
//! **Strictly feature-gated**: this module only exists under
//! `--features gpu-shaders` (off by default), so the default CPU `Painter`
//! build never compiles it and stays behavior-identical.
//!
//! Widgets pack [`DotInstance`] PODs (positions/sizes/colors in
//! widget-local points) and submit them through [`pipeline::GpuSdfCallback`],
//! an `egui_wgpu::CallbackTrait` that uploads the instance buffer in
//! `prepare` and draws inside egui's own render pass in `paint` — offloading
//! dense CPU tessellation onto one reusable instanced WGSL pipeline.
//!
//! Pixel-parity contract (SH1 plan §3/§5): instance colors are `Color32`
//! bytes expanded to **premultiplied gamma 0–1** floats
//! ([`premultiplied_gamma`]); the shader outputs `color × coverage` in gamma
//! space (egui's preferred non-sRGB target path) under egui's exact
//! premultiplied blend state. AA is *visual* parity, not bit parity (SDF
//! feather vs. tessellator edge).

pub mod pipeline;

use eframe::egui::{Color32, Rect};

/// `DotInstance::shape` selector: signed-distance circle (radius `size.x`).
pub const SHAPE_DOT: u32 = 0;
/// `DotInstance::shape` selector: rounded rect (corner radius = ¼ of the
/// smaller half-extent — the POC's single reusable grammar).
pub const SHAPE_RECT: u32 = 1;

/// One instanced dot/segment — the POC's single shared POD (48 bytes,
/// align 4 → `bytemuck::Pod`, `cast_slice`-safe). The byte layout pins the
/// wgpu instance-slot attribute offsets in [`pipeline`] (0/8/16/32);
/// `tests.rs` asserts both.
///
/// Positions/sizes are in **widget-local points** (origin = the callback
/// rect min); the shader scales by `pixels_per_point` and maps through the
/// callback-rect viewport, so it is DPI-exact at any scale.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DotInstance {
    /// Center in widget-local points.
    pub pos: [f32; 2],
    /// Half-extents in points (circle: `[r, r]`).
    pub size: [f32; 2],
    /// Premultiplied gamma 0–1 (`Color32` bytes / 255 — see
    /// [`premultiplied_gamma`]).
    pub color: [f32; 4],
    /// Shape selector: [`SHAPE_DOT`] or [`SHAPE_RECT`].
    pub shape: u32,
    /// Padding to 48 bytes (keeps the POD 16-byte-friendly for wgpu).
    pub _pad: [u32; 3],
}

impl DotInstance {
    /// A dot/segment instance: `pos`/`size` in points, `color` a [`Color32`]
    /// expanded to premultiplied gamma 0–1, `shape` a [`SHAPE_DOT`]/
    /// [`SHAPE_RECT`] selector.
    pub fn new(pos: [f32; 2], size: [f32; 2], color: Color32, shape: u32) -> Self {
        Self {
            pos,
            size,
            color: premultiplied_gamma(color),
            shape,
            _pad: [0; 3],
        }
    }

    /// A [`SHAPE_DOT`] instance (square half-extents `[r, r]`).
    pub fn dot(pos: [f32; 2], radius: f32, color: Color32) -> Self {
        Self::new(pos, [radius, radius], color, SHAPE_DOT)
    }
}

/// `Color32` → premultiplied gamma 0–1 floats: the exact byte expansion
/// egui's mesh shader performs (`unpack_color` in `egui.wgsl`), so GPU
/// instances composite identically to CPU `Painter` shapes.
pub fn premultiplied_gamma(color: Color32) -> [f32; 4] {
    color.to_normalized_gamma_f32()
}

/// Per-draw uniform (32 bytes): the callback rect in physical pixels plus
/// the DPI/feather scalars the vertex + fragment stages need. Mirrors the
/// `SdfUniforms` struct in `sdf.wgsl` (field offsets 0/16/20/24).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SdfUniforms {
    /// Callback rect in physical px `(x, y, w, h)` — the same rounded
    /// viewport egui sets on the render pass
    /// ([`ViewportInPixels`](eframe::epaint::ViewportInPixels)).
    pub viewport_px: [f32; 4],
    /// High-DPI scale factor.
    pub pixels_per_point: f32,
    /// Edge feather in points (≈1 physical px) — the SDF coverage width.
    pub aa_width_pt: f32,
    /// Padding to 32 bytes.
    pub _pad: [f32; 2],
}

impl SdfUniforms {
    /// Uniforms for a callback rect at `pixels_per_point`: the viewport is
    /// the same rounded/clamped pixel rect egui dispatches the callback with
    /// (`ViewportInPixels::from_points`), and the feather is one physical
    /// pixel expressed in points.
    pub fn new(rect: Rect, pixels_per_point: f32, screen_size_px: [u32; 2]) -> Self {
        let vp =
            eframe::epaint::ViewportInPixels::from_points(&rect, pixels_per_point, screen_size_px);
        Self {
            viewport_px: [
                vp.left_px as f32,
                vp.top_px as f32,
                vp.width_px as f32,
                vp.height_px as f32,
            ],
            pixels_per_point,
            aa_width_pt: 1.0 / pixels_per_point,
            _pad: [0.0; 2],
        }
    }
}

#[cfg(test)]
mod tests;
