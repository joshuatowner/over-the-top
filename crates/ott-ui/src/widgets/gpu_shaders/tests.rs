//! SH2 unit tests: the GPU-visible byte contract (instance/uniform POD
//! packing, alignment, `cast_slice` safety) + hermetic WGSL validation
//! (naga parse + validate — no GPU device required).

use bytemuck::Zeroable as _;
use eframe::egui::{pos2, vec2, Color32, Rect};

use super::pipeline::SDF_WGSL;
use super::*;

#[test]
fn pod_sizes_match_the_gpu_contract() {
    // SH1 plan §5: 48-byte instance POD, 32-byte per-draw uniform.
    assert_eq!(std::mem::size_of::<DotInstance>(), 48);
    assert_eq!(std::mem::align_of::<DotInstance>(), 4);
    assert_eq!(std::mem::size_of::<SdfUniforms>(), 32);
    // The wgpu instance-slot layout packs pos/size/color/shape contiguously
    // (`vertex_attr_array!` offsets 0/8/16/32) — the field sizes pin that.
    assert_eq!(std::mem::size_of::<[f32; 2]>(), 8);
    assert_eq!(std::mem::size_of::<[f32; 4]>(), 16);
    assert_eq!(std::mem::size_of::<u32>(), 4);
}

#[test]
fn instance_bytes_match_field_offsets() {
    // Pins the byte layout the WGSL vertex attributes read (pos @ 0,
    // size @ 8, color @ 16, shape @ 32, pad zeroed to 48).
    let inst = DotInstance::new(
        [1.0, 2.0],
        [3.0, 4.0],
        Color32::from_rgb(0x11, 0x22, 0x33),
        SHAPE_RECT,
    );
    let bytes = bytemuck::bytes_of(&inst);
    assert_eq!(bytes.len(), 48);
    assert_eq!(
        bytemuck::pod_read_unaligned::<[f32; 2]>(&bytes[0..8]),
        [1.0, 2.0]
    );
    assert_eq!(
        bytemuck::pod_read_unaligned::<[f32; 2]>(&bytes[8..16]),
        [3.0, 4.0]
    );
    let color = bytemuck::pod_read_unaligned::<[f32; 4]>(&bytes[16..32]);
    for (got, want) in color
        .iter()
        .zip(premultiplied_gamma(Color32::from_rgb(0x11, 0x22, 0x33)))
    {
        assert!((got - want).abs() < 1e-6);
    }
    assert_eq!(
        bytemuck::pod_read_unaligned::<u32>(&bytes[32..36]),
        SHAPE_RECT
    );
    assert!(bytes[36..].iter().all(|&b| b == 0));
}

#[test]
fn cast_slice_round_trips_instances() {
    // `bytemuck::cast_slice` is the exact upload path `prepare` uses:
    // byte-exact concatenation, readable back via `pod_read_unaligned`.
    let instances = vec![
        DotInstance::dot([10.0, 20.0], 2.0, Color32::from_rgb(0xFF, 0xFF, 0xFF)),
        DotInstance::new([1.5, -2.5], [4.0, 1.0], Color32::TRANSPARENT, SHAPE_RECT),
        DotInstance::dot(
            [0.0, 0.0],
            0.5,
            Color32::from_rgba_premultiplied(8, 16, 32, 64),
        ),
    ];
    let bytes = bytemuck::cast_slice(&instances);
    assert_eq!(bytes.len(), instances.len() * 48);
    let stride = std::mem::size_of::<DotInstance>();
    let back: Vec<DotInstance> = bytes
        .chunks_exact(stride)
        .map(bytemuck::pod_read_unaligned::<DotInstance>)
        .collect();
    assert_eq!(back, instances);
}

#[test]
fn zeroed_pods_are_all_zero_bytes() {
    // `Zeroable` (spare capacity in the grow-only buffer) is bit-zero.
    let inst = DotInstance::zeroed();
    assert!(bytemuck::bytes_of(&inst).iter().all(|&b| b == 0));
    let uniforms = SdfUniforms::zeroed();
    assert!(bytemuck::bytes_of(&uniforms).iter().all(|&b| b == 0));
}

#[test]
fn premultiplied_gamma_matches_egui_unpack_color() {
    // egui.wgsl `unpack_color`: bytes/255, gamma space, premultiplied —
    // the CPU↔GPU color-parity expansion.
    let got = premultiplied_gamma(Color32::from_rgba_premultiplied(255, 128, 64, 200));
    let want = [255.0, 128.0, 64.0, 200.0].map(|v| v / 255.0);
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-6);
    }
    // Opaque white (the dotflow dot color) stays exactly 1.0.
    assert_eq!(
        premultiplied_gamma(Color32::from_rgb(255, 255, 255)),
        [1.0, 1.0, 1.0, 1.0]
    );
}

#[test]
fn uniform_new_rounds_the_callback_rect_viewport() {
    // `SdfUniforms::new` mirrors `ViewportInPixels::from_points` (the rect
    // egui sets on the pass): rounded to whole pixels, clamped to the
    // screen, feather = 1 physical px in points.
    let rect = Rect::from_min_size(pos2(10.2, 20.7), vec2(100.0, 50.0));
    let u = SdfUniforms::new(rect, 1.5, [1920, 1080]);
    // round(1.5·10.2)=15, round(1.5·20.7)=31, width = round(1.5·110.2)−15=150,
    // height = round(1.5·70.7)−31=75.
    assert_eq!(u.viewport_px, [15.0, 31.0, 150.0, 75.0]);
    assert_eq!(u.pixels_per_point, 1.5);
    assert!((u.aa_width_pt - 1.0 / 1.5).abs() < 1e-6);
    assert_eq!(u._pad, [0.0; 2]);
    // Clamped to the screen like egui's viewport math.
    let clipped = SdfUniforms::new(
        Rect::from_min_size(pos2(-50.0, -50.0), vec2(80.0, 80.0)),
        1.0,
        [100, 100],
    );
    assert_eq!(clipped.viewport_px, [0.0, 0.0, 30.0, 30.0]);
}

#[test]
fn pipeline_format_records_the_live_target_or_defaults_offscreen() {
    // SH5 seam: the pipeline's color-target format is the recorded live
    // render-state format (e.g. the Bgra8Unorm X11/NVIDIA swapchain that
    // crashed the hardcoded Rgba8Unorm pipeline) or, when nothing was
    // recorded (offscreen parity harnesses, standalone preview targets),
    // the Rgba8Unorm the headless kittest surface always uses.
    use eframe::egui_wgpu::wgpu;
    assert_eq!(
        super::pipeline::pipeline_format(None),
        wgpu::TextureFormat::Rgba8Unorm
    );
    assert_eq!(
        super::pipeline::pipeline_format(Some(wgpu::TextureFormat::Bgra8Unorm)),
        wgpu::TextureFormat::Bgra8Unorm
    );
}

#[test]
fn wgsl_parses_and_validates() {
    // Hermetic WGSL gate (SH2 task's naga path): front-end parse (syntax +
    // IR) then full validation — no GPU device required.
    let module = naga::front::wgsl::parse_str(SDF_WGSL)
        .unwrap_or_else(|err| panic!("sdf.wgsl failed to parse: {err}"));
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::default(),
        naga::valid::Capabilities::default(),
    );
    validator
        .validate(&module)
        .unwrap_or_else(|err| panic!("sdf.wgsl failed validation: {err:?}"));
    // The entry points `pipeline.rs` binds (`vs_main`/`fs_main`).
    let names: Vec<&str> = module
        .entry_points
        .iter()
        .map(|ep| ep.name.as_str())
        .collect();
    assert!(names.contains(&"vs_main"), "got {names:?}");
    assert!(names.contains(&"fs_main"), "got {names:?}");
}
