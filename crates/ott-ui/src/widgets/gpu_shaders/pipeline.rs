//! The shared instanced SDF pipeline + `egui_wgpu` callback (SH2 skeleton,
//! SH4 multi-widget chaining).
//!
//! [`GpuSdfResources`] holds the one reusable pipeline (shared unit-quad
//! vertex buffer + per-widget instance/uniform buffers) and lives in egui's
//! shared [`CallbackResources`] type map: the first widget's `prepare`
//! inserts it, later widgets reuse it via
//! `callback_resources.get::<GpuSdfResources>()` — the SH1 plan §2 chaining
//! seam, realized in SH4: **one pipeline, many widgets**. Each widget keys
//! its own grow-only instance buffer + 32-byte uniform (and bind group) by
//! its widget ID, so widgets submitting callbacks in the same frame (e.g.
//! the network dotflow + the CPU dial temp orbit) never overwrite each
//! other's instances or viewport uniforms.
//!
//! Target format (SH5): the pipeline binds the render state's **actual**
//! target format, recorded from `eframe::CreationContext::wgpu_render_state`
//! at app construction ([`record_target_format`], called via
//! `theme::install`). The headless `egui_kittest` harness always renders to
//! `Rgba8Unorm` (`RenderState::create` without a surface ⇒
//! `egui_wgpu::preferred_framebuffer_format`) — the parity-critical path for
//! the SH3/SH4 PNG exports. Live-window surfaces report `Bgra8Unorm` first on
//! many X11/NVIDIA stacks; SH5's live run found a hardcoded `Rgba8Unorm`
//! pipeline fails wgpu's render-pass attachment validation there (fatal
//! frame-0 panic). The shader/blend contract is format-agnostic (premultiplied
//! gamma `vec4` — egui's own mesh-pipeline convention), so the pipeline's
//! `ColorTargetState` format is the only format-sensitive piece.
//!
//! The blend state is copied verbatim from egui's mesh pipeline
//! (premultiplied: color `One`/`OneMinusSrcAlpha`, alpha `OneMinusDstAlpha`/
//! `One`, both `Add`) so dots layer/composite exactly like CPU `Painter`
//! shapes (SH1 plan §3).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use eframe::egui::emath::Rect;
use eframe::egui_wgpu::wgpu;
use eframe::egui_wgpu::{Callback, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::epaint::PaintCallbackInfo;

use super::{DotInstance, SdfUniforms};

/// The WGSL source of the reusable instanced SDF shader (unit-tested for
/// syntax + validation in `tests.rs`).
pub const SDF_WGSL: &str = include_str!("sdf.wgsl");

/// SH5: the recorded render-target color format (see module docs). First
/// writer wins — one eframe context per process. `None` (nothing recorded,
/// e.g. standalone preview targets that never construct through a
/// `CreationContext`) means the offscreen parity default
/// [`wgpu::TextureFormat::Rgba8Unorm`].
static TARGET_FORMAT: OnceLock<wgpu::TextureFormat> = OnceLock::new();

/// Records the eframe render state's target format (SH5). Called from
/// `theme::install` — the per-construction context seam shared by every
/// `OverTheTopApp` constructor. No-op on a non-wgpu renderer
/// (`wgpu_render_state == None`): these wgpu callbacks only run on the wgpu
/// path anyway, and the [`wgpu::TextureFormat::Rgba8Unorm`] default keeps the
/// offscreen parity harnesses unchanged.
pub fn record_target_format(cc: &eframe::CreationContext<'_>) {
    if let Some(render_state) = &cc.wgpu_render_state {
        let _ = TARGET_FORMAT.set(render_state.target_format);
    }
}

/// The format the SDF pipeline is created with: the recorded live format or
/// the offscreen parity default (see [`pipeline_format`]).
fn target_format() -> wgpu::TextureFormat {
    pipeline_format(TARGET_FORMAT.get().copied())
}

/// The pure format decision (unit-tested in `tests.rs`): a recorded format
/// wins verbatim; `None` ⇒ `Rgba8Unorm`, the format the headless parity
/// harness always renders to.
pub(super) fn pipeline_format(recorded: Option<wgpu::TextureFormat>) -> wgpu::TextureFormat {
    recorded.unwrap_or(wgpu::TextureFormat::Rgba8Unorm)
}

/// Initial instance-buffer capacity (instances): wgpu rejects zero-sized
/// buffers, so even an empty first frame allocates this much (12 KB); the
/// buffer only grows from there (`prepare` rounds up on demand — egui's
/// `SlicedBuffer` doubling pattern).
const INITIAL_INSTANCE_CAPACITY: usize = 256;

/// One widget's GPU state hanging off the shared pipeline: its own grow-only
/// instance buffer + per-draw uniform buffer/bind group (SH4 — the per-widget
/// half of the chaining seam; the pipeline + unit quad stay shared).
struct WidgetGpuState {
    /// Grow-only instance buffer (`DotInstance` stride, instance slot 1).
    instance_buffer: wgpu::Buffer,
    /// Current instance capacity (items, ≥ [`INITIAL_INSTANCE_CAPACITY`]).
    instance_capacity: usize,
    /// 32-byte per-draw uniform buffer + its group-0 bind group.
    uniform_buffer: wgpu::Buffer,
    pub uniform_bind_group: wgpu::BindGroup,
}

/// The one reusable instanced SDF pipeline + its buffers, shared by every
/// widget through egui's `CallbackResources` type map (see module docs).
pub struct GpuSdfResources {
    /// Render pipeline: unit-quad vertex slot + `DotInstance` instance slot.
    pub pipeline: wgpu::RenderPipeline,
    /// Static 6-vertex unit quad in `[-1, 1]²` (vec2, vertex slot 0).
    pub unit_quad: wgpu::Buffer,
    /// Layout of the per-widget uniform bind groups (created once).
    uniform_bind_group_layout: wgpu::BindGroupLayout,
    /// Per-widget instance/uniform buffers, keyed by widget ID (SH4).
    widgets: HashMap<&'static str, WidgetGpuState>,
}

impl GpuSdfResources {
    /// Creates the shared pipeline + buffers on `device` (target format: the
    /// recorded live format or the `Rgba8Unorm` offscreen default — see module
    /// docs and [`target_format`]).
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gpu_sdf_shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SDF_WGSL)),
        });
        let uniform_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("gpu_sdf_uniform_bind_group_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(
                            std::mem::size_of::<SdfUniforms>() as u64,
                        ),
                    },
                    count: None,
                }],
            });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gpu_sdf_pipeline_layout"),
            bind_group_layouts: &[Some(&uniform_bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = create_pipeline(device, &shader, &pipeline_layout, target_format());
        let unit_quad = create_unit_quad(device, queue);
        Self {
            pipeline,
            unit_quad,
            uniform_bind_group_layout,
            widgets: HashMap::new(),
        }
    }

    /// The per-widget state for `widget_id`, creating its instance/uniform
    /// buffers on first use (grow-only from there; SH4 chaining: every widget
    /// that submits a [`GpuSdfCallback`] in a frame gets its own buffers).
    fn widget(&mut self, widget_id: &'static str, device: &wgpu::Device) -> &mut WidgetGpuState {
        if !self.widgets.contains_key(widget_id) {
            let (uniform_buffer, uniform_bind_group) =
                create_uniform_resources(device, &self.uniform_bind_group_layout);
            self.widgets.insert(
                widget_id,
                WidgetGpuState {
                    instance_buffer: create_instance_buffer(device, INITIAL_INSTANCE_CAPACITY),
                    instance_capacity: INITIAL_INSTANCE_CAPACITY,
                    uniform_buffer,
                    uniform_bind_group,
                },
            );
        }
        self.widgets
            .get_mut(widget_id)
            .expect("widget state inserted above")
    }

    /// The per-widget state recorded by `prepare` (`None` before the first
    /// `prepare` for that widget ID).
    fn widget_state(&self, widget_id: &str) -> Option<&WidgetGpuState> {
        self.widgets.get(widget_id)
    }
}

/// Uniform buffer + bind group (group 0, binding 0) for the per-draw
/// [`SdfUniforms`].
fn create_uniform_resources(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu_sdf_uniforms"),
        size: std::mem::size_of::<SdfUniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gpu_sdf_uniform_bind_group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &uniform_buffer,
                offset: 0,
                size: None,
            }),
        }],
    });
    (uniform_buffer, uniform_bind_group)
}

/// The reusable render pipeline: vertex slot 0 = unit quad (vec2 per
/// vertex), vertex slot 1 = [`DotInstance`] (48-byte stride, per instance —
/// the `vertex_attr_array!` packed offsets 0/8/16/32 match the POD field
/// offsets; `tests.rs` pins the bytes). Blend state mirrors egui's mesh
/// pipeline exactly (premultiplied alpha). `format` is the render pass's
/// color attachment format (SH5: the recorded live target — `Rgba8Unorm`
/// offscreen, `Bgra8Unorm` on many live X11/NVIDIA swapchains); the shader
/// contract is format-agnostic, only the attachment binding is not.
fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gpu_sdf_pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<[f32; 2]>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<DotInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        1 => Float32x2, // pos   @ 0
                        2 => Float32x2, // size  @ 8
                        3 => Float32x4, // color @ 16
                        4 => Uint32,    // shape @ 32
                    ],
                }),
            ],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            unclipped_depth: false,
            conservative: false,
            cull_mode: None,
            front_face: wgpu::FrontFace::default(),
            polygon_mode: wgpu::PolygonMode::default(),
            strip_index_format: None,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The shared static unit quad (two CCW triangles covering `[-1, 1]²`,
/// vertex slot 0 — every widget's instances ride the same quad).
fn create_unit_quad(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Buffer {
    let quad_vertices: [[f32; 2]; 6] = [
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ];
    let unit_quad = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu_sdf_unit_quad"),
        size: (quad_vertices.len() * std::mem::size_of_val(quad_vertices.as_slice())) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&unit_quad, 0, bytemuck::cast_slice(&quad_vertices));
    unit_quad
}

/// A fresh instance buffer with room for `capacity` instances (vertex slot
/// 1; wgpu rejects zero-sized buffers, so even an empty first frame
/// allocates).
fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu_sdf_instances"),
        size: (capacity * std::mem::size_of::<DotInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Per-frame instance submission: the widget ID keying this callback's
/// per-widget buffers + the widget-owned [`DotInstance`] list + the callback
/// rect it was emitted for. [`CallbackTrait::prepare`] uploads (growing the
/// buffer only when needed); [`CallbackTrait::paint`] draws
/// `0..6 × instances.len()` inside egui's render pass.
pub struct GpuSdfCallback {
    /// Key of this widget's instance/uniform buffers in the shared
    /// [`GpuSdfResources`] — **must be unique per widget instance within a
    /// frame** (two dials in one frame need two IDs), or their callbacks
    /// would share (and overwrite) one buffer pair (SH4 chaining contract).
    widget_id: &'static str,
    rect: Rect,
    instances: Vec<DotInstance>,
}

impl GpuSdfCallback {
    /// A callback for `widget_id` (the per-widget GPU-state key — unique per
    /// widget instance in a frame) for `rect` (widget-local points, origin =
    /// `rect.min`) carrying `instances`.
    pub fn new(widget_id: &'static str, rect: Rect, instances: Vec<DotInstance>) -> Self {
        Self {
            widget_id,
            rect,
            instances,
        }
    }

    /// Self into the dispatchable paint shape (`Shape::Callback`) — the
    /// widget-side one-liner for SH3/SH4 (`painter.add(...)` accepts it).
    pub fn into_paint_callback(self) -> eframe::egui::epaint::PaintCallback {
        Callback::new_paint_callback(self.rect, self)
    }
}

impl CallbackTrait for GpuSdfCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // First widget inserts the shared resources; later widgets (SH4)
        // reuse the same entry — one pipeline, many widgets (SH1 plan §2).
        if callback_resources.get::<GpuSdfResources>().is_none() {
            callback_resources.insert(GpuSdfResources::new(device, queue));
        }
        let res = callback_resources
            .get_mut::<GpuSdfResources>()
            .expect("GpuSdfResources inserted above");

        // Per-widget state (SH4 chaining): this widget's own buffers,
        // created on first use — widgets in the same frame never overwrite
        // each other's instances or viewport uniforms.
        let state = res.widget(self.widget_id, device);

        // Grow-only instance buffer; every frame's instances ride it.
        if self.instances.len() > state.instance_capacity {
            let capacity = self
                .instances
                .len()
                .next_power_of_two()
                .max(INITIAL_INSTANCE_CAPACITY);
            state.instance_buffer = create_instance_buffer(device, capacity);
            state.instance_capacity = capacity;
        }
        if !self.instances.is_empty() {
            queue.write_buffer(
                &state.instance_buffer,
                0,
                bytemuck::cast_slice(&self.instances),
            );
        }

        // Per-draw uniform: the rounded callback-rect viewport egui
        // dispatches with + the DPI/feather scalars (SH1 plan §5).
        let uniforms = SdfUniforms::new(self.rect, screen.pixels_per_point, screen.size_in_pixels);
        queue.write_buffer(
            &state.uniform_buffer,
            0,
            bytemuck::cast_slice(std::slice::from_ref(&uniforms)),
        );
        Vec::new()
    }

    fn paint(
        &self,
        info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let count = self.instances.len();
        if count == 0 {
            return; // Nothing to draw (the buffer holds last frame's data).
        }
        let res = callback_resources
            .get::<GpuSdfResources>()
            .expect("prepare runs before paint (egui Renderer::update_buffers)");
        let state = res
            .widget_state(self.widget_id)
            .expect("prepare ran for this widget_id");

        // Explicit scissor from the clip rect (egui already set one from the
        // same clip; cheap + robust against upstream dispatch changes).
        let clip = info.clip_rect_in_pixels();
        render_pass.set_scissor_rect(
            clip.left_px as u32,
            clip.top_px as u32,
            clip.width_px as u32,
            clip.height_px as u32,
        );

        render_pass.set_pipeline(&res.pipeline);
        render_pass.set_bind_group(0, &state.uniform_bind_group, &[]);
        render_pass.set_vertex_buffer(0, res.unit_quad.slice(..));
        render_pass.set_vertex_buffer(1, state.instance_buffer.slice(..));
        render_pass.draw(0..6, 0..count as u32);
    }
}
