// SH2 GPU instanced shader POC — the reusable instanced SDF dot/rect shader.
//
// Grammar (SH1 plan §5): one unit quad per instance (vertex slot 0,
// `[-1, 1]²`) + one 48-byte `DotInstance` (instance slot 1: pos/size in
// widget-local points, premultiplied gamma 0–1 color, shape selector). The
// vertex stage maps local points through the callback-rect viewport uniform
// with a y-flip (wgpu NDC is y-up, screen y-down); the fragment stage
// feathers the SDF edge over one physical pixel and outputs premultiplied
// gamma — matching egui's gamma-framebuffer path + premultiplied blend state
// for CPU `Painter` parity. The `SdfUniforms`/instance byte layout mirrors
// the Rust PODs in `../mod.rs` (asserted in `../tests.rs`).

struct SdfUniforms {
    // Callback rect in physical px (x, y, w, h) — matches the Rust POD.
    viewport_px: vec4<f32>,
    pixels_per_point: f32,
    // Edge feather in points (≈ 1 physical px).
    aa_width_pt: f32,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: SdfUniforms;

const SHAPE_RECT: u32 = 1u;
// Corner radius of SHAPE_RECT as a fraction of the smaller half-extent.
const RECT_CORNER_FRACTION: f32 = 0.25;

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    // Point offset from the instance center (SDF input) + half-extents.
    @location(0) local_offset: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) color: vec4<f32>,
    // Integer varyings need explicit `flat` (no default interpolation).
    @interpolate(flat) @location(3) shape: u32,
};

// Signed distance from a point to the shape edge (negative = inside).
fn shape_sdf(local: vec2<f32>, half_size: vec2<f32>, shape: u32) -> f32 {
    if shape == SHAPE_RECT {
        let r = RECT_CORNER_FRACTION * min(half_size.x, half_size.y);
        let q = abs(local) - (half_size - vec2<f32>(r));
        return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    }
    // SHAPE_DOT: circle of radius `half_size.x`.
    return length(local) - half_size.x;
}

@vertex
fn vs_main(
    // Slot 0: unit-quad corner.
    @location(0) quad: vec2<f32>,
    // Slot 1 (instance): DotInstance fields (the pad bytes are never bound).
    @location(1) inst_pos: vec2<f32>,
    @location(2) inst_size: vec2<f32>,
    @location(3) inst_color: vec4<f32>,
    @location(4) inst_shape: u32,
) -> VertexOut {
    var out: VertexOut;
    // Feather margin so the quad covers the full anti-aliased edge band.
    let extent = inst_size + vec2<f32>(uniforms.aa_width_pt);
    let local_offset = quad * extent;
    // Widget-local points → px relative to the rect origin → NDC across the
    // rect viewport (y-flip: screen y grows down, NDC y grows up).
    let p_px = (inst_pos + local_offset) * uniforms.pixels_per_point;
    out.clip_position = vec4<f32>(
        2.0 * p_px.x / uniforms.viewport_px.z - 1.0,
        1.0 - 2.0 * p_px.y / uniforms.viewport_px.w,
        0.0,
        1.0,
    );
    out.local_offset = local_offset;
    out.half_size = inst_size;
    out.color = inst_color;
    out.shape = inst_shape;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let d = shape_sdf(in.local_offset, in.half_size, in.shape);
    // Linear coverage feather over `aa_width_pt` points (≈ 1 physical px).
    let coverage = clamp(0.5 - d / uniforms.aa_width_pt, 0.0, 1.0);
    // Premultiplied gamma output under egui's blend state (One /
    // OneMinusSrcAlpha) — the exact CPU `Painter` compositing math.
    return vec4<f32>(in.color.rgb * coverage, in.color.a * coverage);
}