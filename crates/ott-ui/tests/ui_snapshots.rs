//! Headless `egui_kittest` snapshot harness.
//!
//! Renders [`OverTheTopApp`] with the SPEC §6.2 pre-seeded
//! [`MockTelemetryProvider`](ott_core::MockTelemetryProvider) at standard and
//! ultra-wide sizes via the wgpu (software) renderer and writes PNGs to
//! `refactor/poc/artifacts/`, then verifies exact dimensions, the pure
//! `#242424` charcoal background (the v1 dot lattice was removed upstream),
//! and — per T7 — strict monochrome enforcement: zero pixels of the retired
//! pastel accents.
//!
//! Per T8, every snapshot run steps the app until the rolling CPU history
//! ring holds the full [`PRESEED_SAMPLES`]-sample pre-seed run (never
//! near-empty). Per T12, the standard dashboard must also paint at least one
//! `#FFFFFF→#FF0000` hot-range pixel inside the `0.3r` temp-orbit band. Per
//! T19, the memory block-matrix is strictly 2-tier (active `#FFFFFF` / free
//! `rgb(50,50,50)`, matching v1 `graph.tsx` where buff/cache is commented
//! out) and must never paint mid-gray buff/cache cells.

use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use image::buffer::ConvertBuffer;
use ott_core::mock_provider::PRESEED_SAMPLES;
use ott_core::TelemetryProvider as _;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

/// The SPEC §6.2 pre-seeded deterministic mock provider (100 realistic
/// samples: 20–70% load band with spikes, non-uniform cores, mid-range GHz,
/// mixed white/hot temp orbit, ≈9.3 GiB active + ≈2 GiB buff/cache RAM).
fn provider() -> ProviderHandle {
    Arc::new(Mutex::new(Box::new(
        ott_core::MockTelemetryProvider::preseeded(),
    )))
}

/// Serializes GPU-bound snapshot work across tests.
///
/// Headless rendering creates one wgpu device per harness; on a single-GPU
/// box with no software rasterizer installed, parallel device creation
/// intermittently fails with `Device(OutOfMemory)` while VRAM is contended
/// by other local processes. One device at a time keeps renders reliable.
/// Poison is ignored (mirrors the provider-mutex pattern in `app.rs`): a
/// panicking test must not wedge the rest of the suite.
static GPU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gpu_lock() -> std::sync::MutexGuard<'static, ()> {
    GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Path of a rendered artifact under `refactor/poc/artifacts/`.
fn artifact_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts")
        .join(name)
}

/// W3: the active var_c layout rect for `panel` at `size` — the same
/// dispatch the app paints from (`layout::active_panels`, loop
/// `port-var-c-and-netbar`), with the GPU gate as given. GN6: the lens
/// gate mirrors the app (always true — the min-size floor + slot fits are
/// the only hide mechanisms); the battery gate stays off (the default mock
/// provider is battery-free, matching the app's probe).
fn active_rect(panel: ott_ui::layout::Panel, size: [f32; 2], gpu: bool) -> egui::Rect {
    let rects = ott_ui::layout::active_panels(
        egui::vec2(size[0], size[1]),
        ott_ui::layout::LayoutOptions {
            gpu_enabled: gpu,
            global_net_enabled: true,
            ..Default::default()
        },
    );
    rects
        .into_iter()
        .find(|(p, _)| *p == panel)
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("no {:?} rect in the active layout at {size:?}", panel))
}

/// Verify a PNG: exists, exact dimensions, contains the pure `#242424`
/// charcoal background (the corners — always outside every widget and the
/// retired lattice's 25px padding — must be exact BG with zero dot pixels),
/// and has more than 2 distinct RGB colors (non-blank render).
fn verify_artifact(path: &std::path::Path, width: u32, height: u32) {
    assert!(path.exists(), "artifact missing: {}", path.display());

    let img = image::open(path).expect("open PNG").to_rgb8();
    assert_eq!(
        (img.width(), img.height()),
        (width, height),
        "PNG dimensions must be exactly {width}x{height}"
    );

    let bg = image::Rgb([0x24, 0x24, 0x24]);
    let mut has_bg = false;
    let mut colors = std::collections::HashSet::new();
    for pixel in img.pixels() {
        if *pixel == bg {
            has_bg = true;
        }
        colors.insert(*pixel);
    }

    assert!(
        has_bg,
        "expected #242424 background pixels in {}",
        path.display()
    );
    // Dot-grid retirement gate: the corner pixels sit outside every widget
    // (and the old lattice's 25px minimum padding), so they must be exact
    // pure-BG charcoal — no #444444 dot stamps, no gradients.
    for corner in [
        img.get_pixel(2, 2),
        img.get_pixel(width - 3, 2),
        img.get_pixel(2, height - 3),
        img.get_pixel(width - 3, height - 3),
    ] {
        assert_eq!(
            *corner,
            bg,
            "corners must be pure #242424 charcoal (dot grid retired) in {}",
            path.display()
        );
    }
    assert!(
        colors.len() > 2,
        "render must be non-blank (>2 distinct colors), got {} in {}",
        colors.len(),
        path.display()
    );
}

/// Build + run a headless harness at `size` with the pre-seeded mock
/// provider, step exactly `total_frames` frames, render the final frame, and
/// save it to `artifacts/<name>` when `name` is `Some` (in-memory renders
/// keep stray per-test PNGs out of `artifacts/`).
fn render_frames(name: Option<&str>, size: [u32; 2], total_frames: usize) -> image::RgbImage {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(size[0] as f32, size[1] as f32))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    // Direct mode samples the provider once per frame — and the harness
    // itself runs one frame when built. Step until the run holds
    // `total_frames` samples so the rendered frame shows the pre-seed tail
    // on fully populated rings (SPEC §6.2: never render a near-empty ring).
    while harness.state().cpu_history_len() < total_frames {
        harness.step();
    }
    let rendered = harness.render().expect("wgpu render failed");
    let img: image::RgbImage = rendered.convert();

    if let Some(name) = name {
        let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts");
        std::fs::create_dir_all(&artifacts).expect("create artifacts dir");
        image::save_buffer(
            artifacts.join(name),
            img.as_raw(),
            img.width(),
            img.height(),
            image::ColorType::Rgb8,
        )
        .expect("save PNG");
    }
    img
}

/// Render the full [`PRESEED_SAMPLES`]-frame pre-seed run (O3: 100 frames,
/// one per dial segment).
fn render_frame(name: Option<&str>, size: [u32; 2]) -> image::RgbImage {
    render_frames(name, size, PRESEED_SAMPLES)
}

/// Count pixels close to `target` within per-channel tolerance `tol`.
fn count_near(img: &image::RgbImage, target: image::Rgb<u8>, tol: u8) -> usize {
    img.pixels()
        .filter(|p| (0..3).all(|c| p.0[c].abs_diff(target.0[c]) <= tol))
        .count()
}

/// Number of pixels that differ between two same-size images.
fn pixel_diff(a: &image::RgbImage, b: &image::RgbImage) -> usize {
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    a.pixels().zip(b.pixels()).filter(|(x, y)| x != y).count()
}

#[test]
fn dashboard_standard_snapshot() {
    render_frame(Some("dashboard_standard.png"), [1440, 900]);
    verify_artifact(&artifact_path("dashboard_standard.png"), 1440, 900);
}

#[test]
fn dashboard_ultrawide_snapshot() {
    render_frame(Some("dashboard_ultrawide.png"), [2400, 600]);
    verify_artifact(&artifact_path("dashboard_ultrawide.png"), 2400, 600);
}

/// M2: the HDMI-1 secondary-display anchor (3840×1100 physical ≈ 2560×733pt
/// @ 1.5× DPI, 3.49:1) — the 2-tier ultra-wide stacking with the GPU
/// collapsed: Memory reclaims the full column height and the right block
/// keeps its upper NETWORK + PING/WEB row over the horizontal PROCESS strip.
#[test]
fn dashboard_hdmi1_2560x733_snapshot() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(2560.0, 733.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, no_gpu_provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    let rendered = harness.render().expect("wgpu render failed");
    let img: image::RgbImage = rendered.convert();
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts");
    std::fs::create_dir_all(&artifacts).expect("create artifacts dir");
    image::save_buffer(
        artifacts.join("dashboard_hdmi1_2560x733.png"),
        img.as_raw(),
        img.width(),
        img.height(),
        image::ColorType::Rgb8,
    )
    .expect("save PNG");
    verify_artifact(&artifact_path("dashboard_hdmi1_2560x733.png"), 2560, 733);
}

/// M2: the GPU-on variant of the HDMI-1 anchor — the default mock reports a
/// GPU, so the slim 3c strip stacks directly beneath MEMORY.
#[test]
fn dashboard_hdmi1_2560x733_gpu_snapshot() {
    render_frame(Some("dashboard_hdmi1_2560x733_gpu.png"), [2560, 733]);
    verify_artifact(
        &artifact_path("dashboard_hdmi1_2560x733_gpu.png"),
        2560,
        733,
    );
}

/// M2: the GPU-off seam — the pre-seeded mock minus the GPU report, so the
/// app collapses the VRAM strip cleanly at the HDMI-1 anchor.
fn no_gpu_provider() -> ProviderHandle {
    Arc::new(Mutex::new(Box::new(GpuLess {
        inner: ott_core::MockTelemetryProvider::preseeded(),
    })))
}

/// [`ott_core::TelemetryProvider`] wrapper that delegates everything to the
/// inner pre-seeded mock except the GPU report (absent ⇒ strip collapses).
struct GpuLess {
    inner: ott_core::MockTelemetryProvider,
}

impl ott_core::TelemetryProvider for GpuLess {
    fn sample(&mut self) -> ott_core::SystemSnapshot {
        self.inner.sample()
    }
    fn sample_processes(&mut self) -> Vec<ott_core::ProcessGroup> {
        self.inner.sample_processes()
    }
    fn sample_network(&mut self) -> Option<ott_core::NetworkSnapshot> {
        self.inner.sample_network()
    }
    fn sample_disks(&mut self) -> Vec<ott_core::PartitionInfo> {
        self.inner.sample_disks()
    }
    fn system_info(&mut self) -> ott_core::SystemInfoSnapshot {
        self.inner.system_info()
    }
}

/// 4K export (3840×2160, exact dimensions asserted by `verify_artifact`):
/// the active var_c layout at UHD (headless direct mode keeps `ppp = 1.0`,
/// so the raw panel pixels are the artifact) so the disk band can be reviewed
/// at native 4K scale.
#[test]
fn dashboard_4k_snapshot() {
    render_frame(Some("dashboard_4k.png"), [3840, 2160]);
    verify_artifact(&artifact_path("dashboard_4k.png"), 3840, 2160);
}

/// W4: 1080p export (1920×1080) — the standard var_c composition at the most
/// common desktop ratio (PROCESS capped at 500px, B2: the 6c/300px instrument
/// band over the 6c/300px disk slack).
#[test]
fn dashboard_1080p_snapshot() {
    render_frame(Some("dashboard_1080p.png"), [1920, 1080]);
    verify_artifact(&artifact_path("dashboard_1080p.png"), 1920, 1080);
}

/// W4: portrait export (900×1400) — the var_c portrait band stack (CPU dial +
/// Ping/Web on top, then Memory+Swap, bounded Network, Process ledger, tall
/// Disk Voronoi band).
#[test]
fn dashboard_portrait_snapshot() {
    render_frame(Some("dashboard_portrait.png"), [900, 1400]);
    verify_artifact(&artifact_path("dashboard_portrait.png"), 900, 1400);
}

/// T13: the CPU center readout must expose the integer overall usage and the
/// `CPU` title as `accesskit::Role::Label` nodes (egui painter text never
/// reaches the widget tree on its own — T4 API note). Stepped through the
/// full pre-seed run so the readout shows the last pre-seed sample, exactly
/// like the exported dashboards.
#[test]
fn cpu_readout_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    // The harness builds with one frame; step until the ring holds the full
    // pre-seed run (same fill contract as `render_frame`).
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);

    // The `CPU` title label (SPEC §3.2: 12px Exo Bold beneath the number).
    assert!(
        found.iter().any(|t| t == "CPU"),
        "missing CPU title label, got: {found:?}"
    );

    // The integer overall-usage readout (v1 `toFixed(0)`, no `%` glyph):
    // probe the same deterministic pre-seed sequence for the last sample.
    let mut probe = ott_core::MockTelemetryProvider::preseeded();
    let mut expected = String::new();
    for _ in 0..PRESEED_SAMPLES {
        expected = format!("{:.0}", probe.sample().cpu.overall * 100.0);
    }
    assert!(
        found.iter().any(|t| t == &expected),
        "missing integer CPU readout {expected:?}, got: {found:?}"
    );
}

/// Stepping the mock provider must change the rendered frame (non-zero diff).
/// Both frames render in memory — no stray per-test PNGs in `artifacts/`.
#[test]
fn stepping_mock_changes_frame() {
    let first = render_frame(None, [800, 600]);
    // Re-render with a provider that has already advanced 5 frames.
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(800.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            let mut mock = ott_core::MockTelemetryProvider::preseeded();
            for _ in 0..5 {
                mock.sample();
            }
            let handle: ProviderHandle = Arc::new(Mutex::new(Box::new(mock)));
            OverTheTopApp::with_direct_provider(cc, handle)
        });
    // Same fill-to-`PRESEED_SAMPLES` stepping as `render_frame`: the second
    // provider starts 5 samples in, so its rings end with a different
    // (shorter, shifted) history than the first render even though both end
    // on the same newest pre-seed sample.
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    let rendered = harness.render().expect("render");
    let second: image::RgbImage = rendered.convert();

    let diff = pixel_diff(&first, &second);
    assert!(diff > 0, "stepping the mock provider must change the frame");
}

/// Collect all accessibility labels/values in the widget tree.
fn collect_texts(node: &egui_kittest::Node<'_>, out: &mut Vec<String>) {
    use egui_kittest::kittest::NodeT as _;
    let ak = node.accesskit_node();
    for text in [ak.label().as_deref(), ak.value().as_deref()]
        .into_iter()
        .flatten()
    {
        out.push(text.to_owned());
    }
    for child in node.children() {
        collect_texts(&child, out);
    }
}

/// T35: queue a primary click at `pos` — hover + press + release, one frame
/// per event, so egui's potential-click state advances correctly.
fn click_at(harness: &mut Harness<OverTheTopApp>, pos: egui::Pos2) {
    harness.hover_at(pos);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
}

/// T15/T19: the memory header must expose the bold `MEMORY` title and the
/// binary `active / total` value pair as `accesskit::Role::Label` nodes.
/// Rendered for the pre-seed run; per T19 the calm 5s memory cadence pins
/// the header to the first pre-seed sample in this fast headless run.
#[test]
fn memory_readout_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    // The harness builds with one frame; step until the ring holds the full
    // pre-seed run (same fill contract as `render_frame`).
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);

    // The `MEMORY` title (SPEC §3.2: 15px Exo bold, header top-left).
    assert!(
        found.iter().any(|t| t == "MEMORY"),
        "missing MEMORY title, got: {found:?}"
    );

    // The header value pair (SPEC §5.2: `formatBinaryBytes(active) /
    // formatBinaryBytes(total)`). Per T19 the memory widget refreshes on its
    // own calm 5s cadence, and this headless run completes in microseconds —
    // so the header shows the FIRST pre-seed sample (the one that seeded the
    // cadence), exactly like a freshly launched dashboard's first 5 seconds.
    let mut probe = ott_core::MockTelemetryProvider::preseeded();
    let memory = probe.sample().memory;
    let expected = format!(
        "{} / {}",
        ott_ui::format::format_binary_bytes(memory.active),
        ott_ui::format::format_binary_bytes(memory.total)
    );
    assert!(
        found.iter().any(|t| t == &expected),
        "missing memory header values {expected:?}, got: {found:?}"
    );

    // R3: the swap tier exposes its `SWAP` sub-header and the `used / total`
    // readout (same first pre-seed sample, same binary-bytes grammar) as
    // accesskit labels.
    assert!(
        found.iter().any(|t| t == "SWAP"),
        "missing SWAP sub-header, got: {found:?}"
    );
    let expected_swap = format!(
        "{} / {}",
        ott_ui::format::format_binary_bytes(memory.swap_used),
        ott_ui::format::format_binary_bytes(memory.swap_total)
    );
    assert!(
        found.iter().any(|t| t == &expected_swap),
        "missing swap readout {expected_swap:?}, got: {found:?}"
    );
}

/// T19: the block matrix is strictly 2-tier (v1 `graph.tsx` maps only
/// `memoryActiveUsage`; the buff/cache entry is commented out): active
/// `#FFFFFF` and free `rgb(50,50,50)` cells inside the memory content box,
/// zero mid-gray buff/cache cells in the grid body, and zero bleed outside
/// the content box — the lattice gutter ring around the content box may only
/// hold pure-charcoal background pixels (the dot lattice is retired).
#[test]
fn memory_grid_two_tier_and_containment() {
    let img = render_frame(None, [1440, 900]);

    // W3: the standard 1440×900 layout is the var_c recipe — the memory
    // lattice rect comes straight from the active layout engine (center
    // column 11c × 6c, x∈[395,945], y∈[25,325]); the GPU-present mock
    // auto-shows the strip, so the gate matches the app's state. Content box
    // = rect − 20px width / 24px height; the grid body starts below the
    // reserved title-bar band (T4: the shared `TITLE_CONTENT_GAP` rhythm —
    // the tag glyphs' antialiasing may pass through mid-gray tones, so the
    // no-gray gate only covers the cell body).
    let memory_rect = active_rect(ott_ui::layout::Panel::Memory, [1440.0, 900.0], true);
    let lattice = (
        memory_rect.min.x,
        memory_rect.min.y,
        memory_rect.max.x,
        memory_rect.max.y,
    );
    let content_rect = ott_ui::widgets::memory::content_rect(memory_rect);
    let content = (
        content_rect.min.x,
        content_rect.min.y,
        content_rect.max.x,
        content_rect.max.y,
    );
    // T4: the grid body starts on the shared title-bar gap — the content
    // inset plus the reserved band (the remainder of `TITLE_CONTENT_GAP`).
    let body_top = content.1 + ott_ui::widgets::memory::HEADER_HEIGHT;
    let near = |p: &image::Rgb<u8>, t: [u8; 3]| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= 3);

    // R3: the swap tier's sub-header row rides inside the body; its
    // antialiased `INK_SUB` glyphs would pass through the no-gray band, so
    // exclude that row from the cache gate (same treatment as the top
    // header band). The swap cells themselves stay gated like the RAM ones.
    let mut probe = ott_core::MockTelemetryProvider::preseeded();
    let memory = probe.sample().memory;
    let swap_header = ott_ui::widgets::memory::swap_band_layout(content_rect, memory.swap_total)
        .map(|band| band.header.expand(2.0));

    let mut free = 0usize;
    let mut cache = 0usize;
    let mut active = 0usize;
    let mut bleed = 0usize;
    for (x, y, pixel) in img.enumerate_pixels() {
        let (px, py) = (x as f32, y as f32);
        if px < lattice.0 || px >= lattice.2 || py < lattice.1 || py >= lattice.3 {
            continue;
        }
        let in_content = px >= content.0 && px < content.2 && py >= content.1 && py < content.3;
        let in_body = in_content && py >= body_top;
        let in_swap_header = swap_header.is_some_and(|r| r.contains(egui::pos2(px, py)));
        // Q2/V-3: the MEMORY framing tag rides the gutter ring above the
        // content box (unified top-tag baseline with the neighbour columns);
        // its INK_SUB glyph antialiasing passes through the mid-gray cache
        // tolerance. That band is chrome-only by construction — the grid body
        // starts below the reserved title-bar band inside the content box —
        // so the bleed gate excludes it.
        let in_tag_band = px >= content.0 && px < content.2 && py >= lattice.1 && py < content.1;
        let is_free = near(pixel, [50, 50, 50]);
        let is_cache = near(pixel, [150, 150, 150]);
        let is_white = pixel.0.iter().all(|&c| c >= 250);
        if in_body {
            if is_free {
                free += 1;
            }
            if is_cache && !in_swap_header {
                cache += 1;
            }
            if is_white {
                active += 1;
            }
        }
        if (is_free || is_cache || is_white) && !in_content && !in_tag_band {
            bleed += 1;
        }
    }
    assert!(free > 1000, "expected free-cell pixels, got {free}");
    assert_eq!(
        cache, 0,
        "T19: no mid-gray buff/cache cells allowed in the grid body, got {cache}px"
    );
    assert!(
        active > 5000,
        "expected active white-cell pixels, got {active}"
    );
    assert_eq!(
        bleed, 0,
        "cell pixels leaked outside the content box ({bleed}px)"
    );
}

/// T7 monochrome enforcement: neither dashboard may contain a single pixel of
/// the retired pastel accents (`#699CC2` / `#9E69C2` / `#C269B9`), while the
/// pure-white `PRIMARY` foreground must be visibly painted.
#[test]
fn dashboards_are_monochrome_no_pastel_accents() {
    let pastels = [
        image::Rgb([0x69, 0x9C, 0xC2]), // retired CPU accent
        image::Rgb([0x9E, 0x69, 0xC2]), // retired RAM accent
        image::Rgb([0xC2, 0x69, 0xB9]), // retired swap accent
    ];
    let cases = [
        ("dashboard_standard.png", [1440u32, 900]),
        ("dashboard_ultrawide.png", [2400, 600]),
    ];
    for (name, size) in cases {
        render_frame(Some(name), size);
        verify_artifact(&artifact_path(name), size[0], size[1]);
        let img = image::open(artifact_path(name))
            .expect("open PNG")
            .to_rgb8();

        for pastel in pastels {
            let hits = count_near(&img, pastel, 8);
            assert_eq!(
                hits, 0,
                "{name}: forbidden pastel {pastel:?} painted ({hits}px)"
            );
        }
        let white = count_near(&img, image::Rgb([0xFF, 0xFF, 0xFF]), 4);
        assert!(
            white > 100,
            "{name}: expected PRIMARY #FFFFFF foreground pixels, got {white}"
        );
    }
}

/// T25: the processes legend (`PROCESS` / `CPU` / `MEM`) and the mock row
/// names must appear as `accesskit` label nodes (painter text never reaches
/// the tree on its own — T4 API note).
#[test]
fn processes_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    for expected in [
        "PROCESS",
        "CPU",
        "MEM",
        "cargo",
        "chrome",
        "node",
        "ott-ui",
        "rust-analyzer",
    ] {
        assert!(
            found.iter().any(|t| t == expected),
            "missing processes label {expected:?}, got: {found:?}"
        );
    }
}

/// T25 pixel probes: the v1 value-cell usage tint
/// (`rgba(255,255,255, pct·12/255)` over `#242424`) must be painted on the
/// top row's CPU cell — `cargo` at 88% under the default CPU-desc sort — and
/// the `#AAA` legend rule must separate the header from the rows.
///
/// F6: the tint share is the **normalized** CPU — % of total system CPU
/// (0.88 here), not a raw per-core reading that could saturate the clamp.
#[test]
fn processes_tint_and_legend_rule_pixels() {
    let img = render_frame(None, [1440, 900]);

    // W3: the var_c right-column ledger — width-capped at 8c (400px) at
    // 1440×900, below the auto-shown 2c GPU strip (GPU-present mock).
    let rect = active_rect(ott_ui::layout::Panel::Processes, [1440.0, 900.0], true);
    let geo = ott_ui::widgets::processes::geometry(rect);
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);

    // Row 0 CPU cell: sample the empty left strip (R4 tightened the column
    // to 56px, so the right-aligned `88.00` now starts ~10px in).
    let expected = ott_ui::widgets::processes::cell_tint(0.88, false);
    let cell = ott_ui::widgets::processes::value_cell(&geo, 0, false);
    let exp = [expected.r(), expected.g(), expected.b()];
    let tint_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let px = *x as f32;
            let py = *y as f32;
            px >= cell.min.x + 2.0
                && px <= cell.min.x + 8.0
                && py >= cell.min.y + 10.0
                && py <= cell.min.y + 26.0
                && near(p, exp, 1)
        })
        .count();
    assert!(
        tint_hits > 60,
        "expected the 88% cargo tint {exp:?} in the row-0 CPU cell, got {tint_hits}px"
    );

    // The `#AAA` legend rule: one exact row of gray between header and rows.
    let rule_y = (rect.min.y + ott_ui::widgets::processes::LEGEND_HEIGHT - 1.0) as u32;
    let rule_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *y == rule_y
                && *x as f32 >= rect.min.x + 12.0
                && *x as f32 <= rect.max.x - 12.0
                && near(p, [170, 170, 170], 2)
        })
        .count();
    assert!(
        rule_hits > 100,
        "expected the #AAA legend rule at y={rule_y}, got {rule_hits}px"
    );
}

/// R4 pixel probes: the inline CPU micro-bar. Row 0 (`cargo`, 88% under the
/// default CPU-desc sort) must carry the `#FFFFFF` proportional fill; row 3
/// (`rust-analyzer`, 24.5%) must show the quiet `#333333` track in its
/// unfilled remainder — white-on-charcoal, never a pastel.
#[test]
fn process_cpu_microbar_pixels() {
    let img = render_frame(None, [1440, 900]);

    // GPU-present mock: the ledger sits below the auto-shown 2c GPU strip.
    let rect = active_rect(ott_ui::layout::Panel::Processes, [1440.0, 900.0], true);
    let geo = ott_ui::widgets::processes::geometry(rect);
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);

    // cargo row: 88% of the 18px track filled white.
    let bar = ott_ui::widgets::processes::bar_cell(&ott_ui::widgets::processes::value_cell(
        &geo, 0, false,
    ));
    let fill_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let px = *x as f32;
            let py = *y as f32;
            px >= bar.min.x + 1.0
                && px <= bar.min.x + 14.0
                && py >= bar.min.y
                && py <= bar.min.y + 2.0
                && near(p, [255, 255, 255], 2)
        })
        .count();
    assert!(
        fill_hits > 20,
        "expected the white 88% micro-bar fill on row 0, got {fill_hits}px"
    );

    // rust-analyzer row (24.5%): the track shows through past the fill.
    let bar3 = ott_ui::widgets::processes::bar_cell(&ott_ui::widgets::processes::value_cell(
        &geo, 3, false,
    ));
    let track = ott_ui::theme::FEATURE_BG;
    let track_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let px = *x as f32;
            let py = *y as f32;
            px >= bar3.min.x + 6.0
                && px <= bar3.max.x - 1.0
                && py >= bar3.min.y
                && py <= bar3.min.y + 2.0
                && near(p, [track.r(), track.g(), track.b()], 1)
        })
        .count();
    assert!(
        track_hits > 15,
        "expected the #333333 track remainder on row 3, got {track_hits}px"
    );
}

/// T27: the network legend (`NETWORK` title, mock interface, UP/DN rate
/// badges) must appear as `accesskit` label nodes (painter text never reaches
/// the tree on its own — T4 API note).
#[test]
fn network_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    for expected in ["NETWORK", "eth0"] {
        assert!(
            found.iter().any(|t| t == expected),
            "missing network label {expected:?}, got: {found:?}"
        );
    }
    for prefix in ["UP ", "DN "] {
        assert!(
            found.iter().any(|t| t.starts_with(prefix)),
            "missing {prefix:?} rate badge, got: {found:?}"
        );
    }
}

/// T27 pixel probes: inside the standard-layout network lanes the widget must
/// paint pure-white throughput dots and `#2B2B2B` guide dashes (v1
/// `.network-usage-dot` / `.guide-tertiary`), sampled away from the 10px
/// legend-tick bands so the probe only sees lane content.
#[test]
fn network_dots_and_guides_pixels() {
    let img = render_frame(None, [1440, 900]);

    // W3/B2: the var_c center column's bounded Network band (11c × 6c at
    // 1440×900 — the v1-minimum band the dual dotflow lanes read at). The
    // gate matches the app's GPU-present state (the band is unaffected).
    let rect = active_rect(ott_ui::layout::Panel::Network, [1440.0, 900.0], true);
    let content = ott_ui::widgets::network::content_rect(rect);
    let geo = ott_ui::widgets::network::lane_geometry(content);

    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);
    let mut white = 0usize;
    let mut guides = 0usize;
    for (x, y, pixel) in img.enumerate_pixels() {
        let px = x as f32;
        let py = y as f32;
        let in_up = px >= geo.up.min.x
            && px < geo.up.max.x
            && py >= geo.up.min.y + 10.0
            && py < geo.up.max.y - 1.0;
        let in_down = px >= geo.down.min.x
            && px < geo.down.max.x
            && py >= geo.down.min.y + 1.0
            && py < geo.down.max.y - 10.0;
        if !(in_up || in_down) {
            continue;
        }
        if near(pixel, [0xFF, 0xFF, 0xFF], 4) {
            white += 1;
        }
        if near(pixel, [0x2B, 0x2B, 0x2B], 2) {
            guides += 1;
        }
    }
    assert!(
        white > 200,
        "expected white dotflow dots in the network lanes, got {white}px"
    );
    assert!(
        guides > 100,
        "expected #2B2B2B guide dashes in the network lanes, got {guides}px"
    );
}

/// T28: the status widget must expose the `PING`/`WEB` titles and v1's fixed
/// probe targets as `accesskit` label nodes (painter text never reaches the
/// tree on its own — T4 API note).
#[test]
fn net_status_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    for expected in ["PING", "WEB", "8.8.8.8", "google.com"] {
        assert!(
            found.iter().any(|t| t == expected),
            "missing net-status label {expected:?}, got: {found:?}"
        );
    }
}

/// T28 error-state probe: with the default mock ping script (8 rows, `Err`
/// at rows 3 and 7) and v1's 2.5s cadence, ping fires every 8 headless
/// frames (2500ms ÷ 334ms tick). The O3 100-frame pre-seed run ends on
/// fire #13 = row 4 = Ok, so this probe steps to exactly 60 frames, where
/// the final fire (#8, frame 56) lands on row 7 = `Err` — the standard
/// dashboard must then contain red-dominant (`#c40606`-family) pixels
/// inside the PingWeb rect. The 5s fade may dim the ring, so the probe is
/// dominance-based.
#[test]
fn net_status_error_fill_pixel_probe() {
    let img = render_frames(None, [1440, 900], 60);

    // W3/B2: the var_c left-column probe pair below the dial (6c × 6c at
    // 1440×900 — the breathing B2 band). The gate matches the app's
    // GPU-present state (the band is unaffected).
    let rect = active_rect(ott_ui::layout::Panel::PingWeb, [1440.0, 900.0], true);

    let mut red = 0usize;
    for (x, y, p) in img.enumerate_pixels() {
        let px = x as f32;
        let py = y as f32;
        if px < rect.min.x || px >= rect.max.x || py < rect.min.y || py >= rect.max.y {
            continue;
        }
        // Red-dominant pixel: the monochrome palette paints R=G=B everywhere
        // else, so only the error fill can produce these.
        if p.0[0] >= 120 && p.0[1] <= 40 && p.0[2] <= 40 {
            red += 1;
        }
    }
    assert!(
        red > 50,
        "expected #c40606 error-fill pixels in the PingWeb rect, got {red}"
    );

    // R1/W3: the badge ring is a crisp 2.5px **stroked** hexagon — the red
    // pixels ride the ring band around the ping badge's circle, and the
    // interior stays hollow (charcoal background visible through the badge).
    // A solid filled ring would also paint red at mid-radius, so the
    // zero-interior gate is the stroked-vs-filled discriminator.
    let (ping_center, ping_radius) = ott_ui::widgets::net_status::badge_geometry(rect)[0];
    let mut ring = 0usize;
    let mut interior = 0usize;
    for (x, y, p) in img.enumerate_pixels() {
        let d = egui::pos2(x as f32, y as f32).distance(ping_center);
        if !(p.0[0] >= 120 && p.0[1] <= 40 && p.0[2] <= 40) {
            continue;
        }
        if (d - ping_radius).abs() <= 3.0 {
            ring += 1;
        }
        if d <= ping_radius * 0.6 {
            interior += 1;
        }
    }
    assert!(
        ring > 50,
        "expected the error ring on the stroked hexagon band, got {ring}px"
    );
    assert_eq!(
        interior, 0,
        "stroked hexagon interior must stay hollow (no fill), got {interior}px"
    );
}

/// SPEC §6.3 pixel gate (T12): the pre-seeded mock's trailing temps sit in
/// the 80–95°C band, so the `0.3r` temp-orbit band must contain at least one
/// `#FFFFFF→#FF0000` hot-range pixel (red-dominant). The monochrome palette
/// paints R=G=B everywhere else, so any red-dominant pixel inside the band
/// can only come from a gradient temp dot.
#[test]
fn temp_orbit_band_contains_hot_gradient_pixels() {
    let img = render_frame(None, [1440, 900]);

    // var_c standard 1440×900 layout: the CPU dial keeps the v1 anchor cell
    // (0,0)–(6,6) → rect x∈[45,345], y∈[25,325] → dial center (195,175);
    // content side 276px → r = 276·145/300 ≈ 133.4. The temp dot ring rides
    // 0.3r ≈ 40.0px out with the v1 2-viewBox-unit (≈1.84px) dot radius;
    // +2px of antialiasing slack.
    let center = (195.0f32, 175.0f32);
    let r = 276.0 * 145.0 / 300.0;
    let band_outer = 0.3 * r + 2.0 * r / 145.0 + 2.0;

    let mut hot = 0usize;
    for (x, y, pixel) in img.enumerate_pixels() {
        let dx = x as f32 - center.0;
        let dy = y as f32 - center.1;
        if (dx * dx + dy * dy).sqrt() > band_outer {
            continue;
        }
        // Hot-range pixel: red channel clearly dominates green/blue (the
        // white→#FF0000 gradient; monochrome elsewhere has R=G=B).
        let (rc, gc, bc) = (pixel.0[0] as i32, pixel.0[1] as i32, pixel.0[2] as i32);
        if rc >= 150 && rc - gc.max(bc) >= 12 {
            hot += 1;
        }
    }
    assert!(
        hot > 0,
        "expected ≥1 #FFFFFF→#FF0000 hot temp-dot pixel in the 0.3r orbit band"
    );
}

/// T29: the disk list legend (`DISK` / `USAGE` / `CAPACITY` / `TYPE`) and the
/// mock partition rows (v1 reference `disk_list.png` values) must appear as
/// `accesskit` label nodes (painter text never reaches the tree on its own —
/// T4 API note). The `DISK` title rides the shared framing tag rule (R2),
/// which registers it as a label node exactly once.
#[test]
fn disk_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));

    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    for expected in [
        "DISK",
        "USAGE",
        "CAPACITY",
        "TYPE",
        "sdb2",
        "nvme0n1p6",
        "fuseblk",
        "ext4",
        "93.9%",
        "1.8 TB",
        "64.1%",
        "745.6 GB",
    ] {
        assert!(
            found.iter().any(|t| t == expected),
            "missing disk label {expected:?}, got: {found:?}"
        );
    }
    // No duplicate `DISK` title: the framing tag is the sole carrier, so the
    // label must appear exactly once in the semantic tree.
    assert_eq!(
        found.iter().filter(|t| t.as_str() == "DISK").count(),
        1,
        "the DISK title must appear exactly once, got: {found:?}"
    );
}

/// T29 pixel probe: the `#AAA` legend rule must separate the disk header from
/// the partition rows inside the standard-layout disk rect.
#[test]
fn disk_legend_rule_pixel_probe() {
    let img = render_frame(None, [1440, 900]);

    let rect = active_rect(ott_ui::layout::Panel::Disk, [1440.0, 900.0], true);
    // T4: the list composite sits below the shared title-bar gap.
    let rule_y = (rect.min.y
        + ott_ui::widgets::framing::TITLE_CONTENT_GAP
        + ott_ui::widgets::disk::LEGEND_HEIGHT
        - 1.0) as u32;
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);
    let rule_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *y == rule_y
                && *x as f32 >= rect.min.x + 12.0
                && *x as f32 <= rect.max.x - 12.0
                && near(p, [170, 170, 170], 2)
        })
        .count();
    assert!(
        rule_hits > 100,
        "expected the #AAA disk legend rule at y={rule_y}, got {rule_hits}px"
    );
}

/// T34 off-by-default verification (W3: active var_c layout; M2: the 2-tier
/// ultra-wide stacking): with the default config the layout has NO GPU panel
/// and the ultra-wide Memory band reclaims the strip's rows at the full
/// column height. Only the GPU-enabled layout gives the strip its 3c band
/// stacked directly beneath MEMORY (Memory gives up those rows; the width and
/// the right block stay anchored) — verified end-to-end by the render test
/// below, plus the md5 baseline of the regenerated artifacts.
#[test]
fn gpu_strip_absent_by_default() {
    let size = egui::vec2(2400.0, 600.0);

    let default_panels =
        ott_ui::layout::active_panels(size, ott_ui::layout::LayoutOptions::default());
    assert!(
        !default_panels
            .iter()
            .any(|(p, _)| *p == ott_ui::layout::Panel::Gpu),
        "default layout must not place a GPU panel"
    );
    let memory = active_rect(ott_ui::layout::Panel::Memory, [2400.0, 600.0], false);
    assert_eq!(
        memory.height(),
        550.0,
        "M2: GPU-off memory spans the full 11c column height (no disk band)"
    );
    assert_eq!(
        memory.width(),
        950.0,
        "GPU-off memory keeps the full 19c elastic band"
    );

    // The enabled layout is the only one that reserves the strip: the 3c GPU
    // band stacks directly beneath MEMORY (12c,8c)-(31c,11c), and Memory
    // gives up the strip's rows + gutter.
    let strip = active_rect(ott_ui::layout::Panel::Gpu, [2400.0, 600.0], true);
    assert_eq!(
        (strip.min, strip.max),
        (egui::pos2(625.0, 425.0), egui::pos2(1575.0, 575.0))
    );
    let gpu_memory = active_rect(ott_ui::layout::Panel::Memory, [2400.0, 600.0], true);
    assert_eq!(
        gpu_memory.width(),
        950.0,
        "GPU-on memory keeps the same width"
    );
    assert_eq!(
        gpu_memory.height(),
        350.0,
        "GPU-on memory gives up the 3c strip + 1c gutter"
    );
}

/// T34/F1: with a GPU-present provider (auto-on, no config toggle) the
/// ultra-wide row gains the VRAM bar strip — white (used) and
/// `rgb(50,50,50)` (free) 2px bar pixels inside the strip rect, and the
/// render exported as `dashboard_ultrawide_gpu.png` for visual review.
/// M2: the strip is the slim 3c band stacked directly beneath MEMORY;
/// Memory gives up the strip's rows (+ gutter) at the same width.
#[test]
fn gpu_enabled_ultrawide_vram_bars() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(2400.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            OverTheTopApp::with_direct_provider_config(cc, provider(), ott_core::Config::default())
        });
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    let rendered = harness.render().expect("wgpu render failed");
    let img: image::RgbImage = rendered.convert();

    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts");
    std::fs::create_dir_all(&artifacts).expect("create artifacts dir");
    image::save_buffer(
        artifacts.join("dashboard_ultrawide_gpu.png"),
        img.as_raw(),
        img.width(),
        img.height(),
        image::ColorType::Rgb8,
    )
    .expect("save PNG");

    let strip = active_rect(ott_ui::layout::Panel::Gpu, [2400.0, 600.0], true);
    let memory = active_rect(ott_ui::layout::Panel::Memory, [2400.0, 600.0], true);
    // M2 var_c ultra-wide 2-tier stacking: the GPU takes the slim 3c band
    // beneath MEMORY, so Memory gives up the strip rows + gutter (11c → 7c).
    assert_eq!(memory.width(), 950.0);
    assert_eq!(memory.height(), 350.0);

    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);
    let (mut white, mut free) = (0usize, 0usize);
    for (x, y, p) in img.enumerate_pixels() {
        let (px, py) = (x as f32, y as f32);
        if px < strip.min.x || px >= strip.max.x || py < strip.min.y || py >= strip.max.y {
            continue;
        }
        if near(p, [255, 255, 255], 4) {
            white += 1;
        }
        if near(p, [50, 50, 50], 3) {
            free += 1;
        }
    }
    // Mock GPU frame 0 (the cadence fires on frame 1 and pins): 64.5% of the
    // 23 bars (230px body on a 10px pitch) ride the white tier, the rest stay
    // free-gray.
    assert!(
        white > 1_000,
        "expected white used-VRAM bars in the strip, got {white}px"
    );
    assert!(
        free > 200,
        "expected rgb(50,50,50) free-VRAM bars in the strip, got {free}px"
    );
}

/// T34: the GPU header must expose the `GPU` title and the binary
/// `used / total` pair as `accesskit::Role::Label` nodes (painter text never
/// reaches the tree on its own — T4 API note). The GPU-present mock provider
/// auto-shows the strip; the calm 4s cadence pins the header to mock GPU
/// frame 0 in this fast headless run.
#[test]
fn gpu_readout_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(2400.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            OverTheTopApp::with_direct_provider_config(cc, provider(), ott_core::Config::default())
        });

    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    assert!(
        found.iter().any(|t| t == "GPU"),
        "missing GPU title label, got: {found:?}"
    );

    let mut mock = ott_core::MockTelemetryProvider::new();
    let gpu = mock.sample_gpu().expect("mock GPU always samples");
    let expected = format!(
        "{} / {}",
        ott_ui::format::format_binary_bytes(gpu.vram_used_bytes),
        ott_ui::format::format_binary_bytes(gpu.vram_total_bytes)
    );
    assert!(
        found.iter().any(|t| t == &expected),
        "missing GPU header values {expected:?}, got: {found:?}"
    );
}

/// Count the Voronoi cell tiers (used `#FFFFFF` / free `rgb(50,50,50)`)
/// inside a chart content rect.
fn chart_tier_pixels(img: &image::RgbImage, chart: egui::Rect) -> (usize, usize) {
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);
    let (mut used, mut free) = (0usize, 0usize);
    for (x, y, p) in img.enumerate_pixels() {
        let pos = egui::pos2(x as f32, y as f32);
        if !chart.contains(pos) {
            continue;
        }
        if near(p, [255, 255, 255], 4) {
            used += 1;
        }
        if near(p, [50, 50, 50], 3) {
            free += 1;
        }
    }
    (used, free)
}

/// Count the disk-band chrome right of the divider: the full-height `#444`
/// divider vline, the white partition-row text and the `#AAA` legend rule.
fn list_side_pixels(
    img: &image::RgbImage,
    rect: egui::Rect,
    div_x: f32,
    rule_y: u32,
) -> (usize, usize, usize) {
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);
    let (mut divider, mut white, mut rule) = (0usize, 0usize, 0usize);
    for (x, y, p) in img.enumerate_pixels() {
        let px = x as f32;
        let py = y as f32;
        if py < rect.min.y || py >= rect.max.y {
            continue;
        }
        if (px - div_x).abs() <= 1.0 && near(p, [68, 68, 68], 2) {
            divider += 1;
        }
        if px <= div_x {
            continue;
        }
        if near(p, [255, 255, 255], 4) {
            white += 1;
        }
        if y == rule_y && near(p, [170, 170, 170], 2) {
            rule += 1;
        }
    }
    (divider, white, rule)
}

/// T33/V4: tall-viewport snapshot (1800×1600, mirroring `v1_reference_tall.png`).
/// The var_c bottom disk band grows to 8 cells (400px) on this grid, so the
/// composite renders the Voronoi blob chart (360px cap) left of the divider
/// and the partition list right: the chart content carries the used/free cell
/// tiers, the `#444` divider a content-band vline, and the list side the
/// `#AAA` legend rule with white partition-row text.
#[test]
fn disk_blobs_tall_snapshot() {
    let img = render_frame(Some("dashboard_tall.png"), [1800, 1600]);
    verify_artifact(&artifact_path("dashboard_tall.png"), 1800, 1600);

    let rect = active_rect(ott_ui::layout::Panel::Disk, [1800.0, 1600.0], true);
    assert!(ott_ui::widgets::disk_blobs::chart_visible(rect));
    let chart =
        ott_ui::widgets::disk_blobs::content_rect(ott_ui::widgets::disk_blobs::chart_rect(rect));
    let div_x = ott_ui::widgets::disk_blobs::divider_rect(rect).center().x;
    // T4: the list composite (legend rule included) sits below the shared
    // title-bar gap.
    let rule_y = (rect.min.y
        + ott_ui::widgets::framing::TITLE_CONTENT_GAP
        + ott_ui::widgets::disk::LEGEND_HEIGHT
        - 1.0) as u32;
    let (used, free) = chart_tier_pixels(&img, chart);
    let (divider, white, rule) = list_side_pixels(&img, rect, div_x, rule_y);
    assert!(
        used > 2_000,
        "expected used-cell white pixels in the tall chart, got {used}px"
    );
    assert!(
        free > 200,
        "expected free-cell gray pixels in the tall chart, got {free}px"
    );
    assert!(
        divider > 100,
        "expected the full-height divider vline, got {divider}px"
    );
    assert!(
        white > 500,
        "expected white partition-row text right of the divider, got {white}px"
    );
    assert!(
        rule > 100,
        "expected the #AAA disk legend rule at y={rule_y}, got {rule}px"
    );
}

/// V4/W3/B2: the 1440×900 var_c disk band is the 3-cell (150px) slack strip
/// — the B2 floor that still sits comfortably over the 140px chart gate, so
/// the circular Voronoi clip carries there: the chart div (left), divider and
/// list coexist with zero overlap — the chart content carries the used and
/// free cell tiers, and the list side paints the white partition text and the
/// `#AAA` legend rule right of the divider.
#[test]
fn disk_voronoi_chart_in_standard_band() {
    let img = render_frame(None, [1440, 900]);

    let rect = active_rect(ott_ui::layout::Panel::Disk, [1440.0, 900.0], true);
    assert!(ott_ui::widgets::disk_blobs::chart_visible(rect));
    let chart =
        ott_ui::widgets::disk_blobs::content_rect(ott_ui::widgets::disk_blobs::chart_rect(rect));
    let div_x = ott_ui::widgets::disk_blobs::divider_rect(rect).center().x;
    // T4: the list composite (legend rule included) sits below the shared
    // title-bar gap.
    let rule_y = (rect.min.y
        + ott_ui::widgets::framing::TITLE_CONTENT_GAP
        + ott_ui::widgets::disk::LEGEND_HEIGHT
        - 1.0) as u32;
    let (used, free) = chart_tier_pixels(&img, chart);
    let (divider, white, rule) = list_side_pixels(&img, rect, div_x, rule_y);
    assert!(
        used > 500,
        "expected used-cell pixels in the 150px chart, got {used}px"
    );
    assert!(
        free > 50,
        "expected free-cell pixels in the 150px chart, got {free}px"
    );
    assert!(
        divider > 50,
        "expected the divider vline in the 150px band, got {divider}px"
    );
    assert!(
        white > 200,
        "expected partition-row text right of the divider, got {white}px"
    );
    assert!(
        rule > 50,
        "expected the #AAA legend rule right of the divider, got {rule}px"
    );
}

/// All accessibility labels currently in the widget tree.
fn texts_of(harness: &Harness<OverTheTopApp>) -> Vec<String> {
    let mut found = Vec::new();
    collect_texts(&harness.root(), &mut found);
    found
}

/// T35 hit targets for the modal flow: the chrome process row plus the
/// modal's PID row, Stop button, close ✕, banner band and table region —
/// all derived from the same pure geometry fns the painter uses.
struct DetailTargets {
    chrome_row: egui::Pos2,
    pid_row: egui::Rect,
    stop: egui::Pos2,
    close: egui::Pos2,
    banner_band: egui::Rect,
    table_region: egui::Rect,
}

fn detail_targets() -> DetailTargets {
    // W3: the active var_c ledger rect (right column, 8c capped at 1440×900,
    // below the auto-shown 2c GPU strip — the gate must match the app's
    // GPU-present state or the row clicks land on the strip).
    let list = ott_ui::widgets::processes::geometry(active_rect(
        ott_ui::layout::Panel::Processes,
        [1440.0, 900.0],
        true,
    ));
    let rows = ott_ui::widgets::processes::sorted_rows(
        &ott_core::reduce_by_name(&ott_core::mock_process_rows()),
        ott_core::ProcessSort::default(),
    );
    let idx = rows
        .iter()
        .position(|g| g.name == "chrome")
        .expect("chrome row in the mock table");
    let chrome_row = egui::pos2(
        list.name_x + 40.0,
        list.list.min.y + (idx as f32 + 0.5) * ott_ui::widgets::processes::ROW_HEIGHT,
    );

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let geo = ott_ui::widgets::process_detail::modal_geometry(screen, false, false);
    let geo_on = ott_ui::widgets::process_detail::modal_geometry(screen, true, false);
    DetailTargets {
        chrome_row,
        pid_row: ott_ui::widgets::process_detail::pid_row_rect(&geo, 1),
        stop: geo_on.buttons[0].center(),
        close: geo_on.close.center(),
        banner_band: geo_on.banner,
        table_region: egui::Rect::from_min_max(
            egui::pos2(geo.table_head.min.x, geo.table_head.min.y),
            egui::pos2(geo.table_head.max.x, geo_on.table_body.max.y),
        ),
    }
}

/// Renders + saves the modal-open frame (`artifacts/process_detail_modal.png`)
/// and probes the selected-row fill, the red no-op banner and the white
/// table text.
fn export_modal_artifact(harness: &mut Harness<OverTheTopApp>, t: &DetailTargets) {
    let rendered = harness.render().expect("wgpu render failed");
    let img: image::RgbImage = rendered.convert();
    assert_eq!((img.width(), img.height()), (1440, 900));
    let path = artifact_path("process_detail_modal.png");
    std::fs::create_dir_all(path.parent().expect("artifacts dir")).expect("create artifacts dir");
    image::save_buffer(
        path,
        img.as_raw(),
        img.width(),
        img.height(),
        image::ColorType::Rgb8,
    )
    .expect("save PNG");

    let near = |p: &image::Rgb<u8>, target: [u8; 3], tol: u8| {
        (0..3).all(|c| p.0[c].abs_diff(target[c]) <= tol)
    };
    // Selected PID-row fill `over(BG, 0.1)` = rgb(58, 58, 58), sampled at an
    // empty spot inside the row (between the PID and NAME columns).
    let sel = img.get_pixel(t.pid_row.min.x as u32 + 60, t.pid_row.center().y as u32);
    assert!(
        near(sel, [58, 58, 58], 2),
        "selected-row fill missing: {sel:?}"
    );

    let mut red = 0usize;
    let mut white = 0usize;
    for (x, y, p) in img.enumerate_pixels() {
        let pos = egui::pos2(x as f32, y as f32);
        let in_banner = t.banner_band.contains(pos);
        let in_table = t.table_region.contains(pos);
        if !in_banner && !in_table {
            continue;
        }
        let (r, g, b) = (p.0[0] as i32, p.0[1] as i32, p.0[2] as i32);
        if in_banner && r > 100 && r - g > 60 && r - b > 60 {
            red += 1;
        }
        if in_table && near(p, [255, 255, 255], 30) {
            white += 1;
        }
    }
    assert!(red > 20, "red no-op banner missing, got {red}px");
    assert!(white > 50, "white table text missing, got {white}px");
}

/// T35: the process-detail modal end-to-end — a process-row click opens the
/// centered overlay (group header, per-PID table, STOP/FORCE STOP buttons);
/// clicking a PID row selects it (labels switch to `STOP PID 1002`); Stop
/// executes the safe no-op handler raising the "KILL DISABLED — NO SIGNALS
/// ARE SENT" banner
/// with zero side effects (the process list survives untouched); ✕ and
/// Escape both close it. Exports the modal-open frame for the VLM check.
#[test]
fn process_detail_modal_open_select_kill_and_close() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    let t = detail_targets();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "chrome"),
        "no process list: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "STOP ALL"),
        "modal must start closed"
    );

    // 1. Row click opens the modal with the table head + ALL-target buttons.
    click_at(&mut harness, t.chrome_row);
    harness.step();
    let found = texts_of(&harness);
    for want in [
        "PID",
        "NAME",
        "CMD",
        "CPU",
        "MEM",
        "STOP ALL",
        "FORCE STOP ALL",
    ] {
        assert!(
            found.iter().any(|s| s == want),
            "modal open missing {want:?}"
        );
    }

    // 2. PID-row click selects (v1 toggle): buttons switch to the PID target.
    //    The row paints after the buttons, so the new labels land a frame late.
    click_at(&mut harness, t.pid_row.center());
    harness.step();
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "STOP PID 1002")
            && found.iter().any(|s| s == "FORCE STOP PID 1002"),
        "PID selection missing: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "STOP ALL"),
        "selection replaces ALL"
    );

    // 3. Stop runs the no-op kill: banner appears, nothing else changes.
    click_at(&mut harness, t.stop);
    harness.step();
    harness.step(); // one more frame: the banner paints after the click frame
    let found = texts_of(&harness);
    assert!(
        found
            .iter()
            .any(|s| s == "KILL DISABLED — NO SIGNALS ARE SENT"),
        "no-op banner missing: {found:?}"
    );
    assert!(
        found.iter().any(|s| s == "chrome"),
        "the no-op kill must not touch the process list"
    );

    // 4. Export the selected+banner frame for the VLM self-check.
    export_modal_artifact(&mut harness, &t);

    // 5./6. ✕ closes, reopen is fresh, Escape closes again.
    modal_closes(&mut harness, &t);
}

/// T35 close mechanics: ✕ drops the modal (and its kill feedback), a reopen
/// starts fresh, and Escape closes it too.
fn modal_closes(harness: &mut Harness<OverTheTopApp>, t: &DetailTargets) {
    // ✕ closes the modal (state dropped → labels gone next frame).
    click_at(harness, t.close);
    harness.step();
    harness.step();
    let found = texts_of(harness);
    assert!(
        !found.iter().any(|s| s == "STOP ALL"),
        "✕ must close the modal"
    );
    assert!(
        !found
            .iter()
            .any(|s| s == "KILL DISABLED — NO SIGNALS ARE SENT"),
        "closing must reset the kill feedback"
    );

    // Reopen fresh, then Escape closes it.
    click_at(harness, t.chrome_row);
    harness.step();
    assert!(
        texts_of(harness).iter().any(|s| s == "STOP ALL"),
        "modal must reopen"
    );
    harness.key_down(egui::Key::Escape);
    harness.event(egui::Event::Key {
        key: egui::Key::Escape,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
        repeat: false,
        physical_key: None,
    });
    harness.step();
    assert!(
        !texts_of(harness).iter().any(|s| s == "STOP ALL"),
        "Escape must close the modal"
    );
}

/// S3: send one key tap (press via `key_down` + release event) and step one
/// frame, the same mechanics the T35 Escape-close uses.
fn key_tap(harness: &mut Harness<OverTheTopApp>, key: egui::Key) {
    harness.key_down(key);
    harness.event(egui::Event::Key {
        key,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
        repeat: false,
        physical_key: None,
    });
}

/// Render + save the current frame to `artifacts/<name>` and return the
/// decoded image for pixel probes.
fn export_detail_artifact(harness: &mut Harness<OverTheTopApp>, name: &str) -> image::RgbImage {
    let rendered = harness.render().expect("wgpu render failed");
    let img: image::RgbImage = rendered.convert();
    let path = artifact_path(name);
    std::fs::create_dir_all(path.parent().expect("artifacts dir")).expect("create artifacts dir");
    image::save_buffer(
        path,
        img.as_raw(),
        img.width(),
        img.height(),
        image::ColorType::Rgb8,
    )
    .expect("save PNG");
    img
}

/// S3/W3 + F6c: the row keys the opened System Info modal must carry —
/// the hero banner + the four section titles + every present row key (the
/// SI1 Tier B rows + the eight expansion rows) + the roomy footer hint.
/// F6c: the expanded sheet now caps at screen − 100 on the 900px screen,
/// so the content rect (711px) crosses the roomy bound and the roomy
/// ladder — with its footer hint — rides along (the existing height-driven
/// rhythm grammar).
const SYSINFO_MODAL_KEYS: [&str; 35] = [
    "ott@ott-demo",
    "MEMORY",
    "HARDWARE",
    "OS & KERNEL",
    "GRAPHICS & DISPLAY",
    "NETWORK & STORAGE",
    "OS",
    "KERNEL",
    "HOSTNAME",
    "UPTIME",
    "DESKTOP",
    "BOOT MODE",
    "BOARD",
    "BIOS",
    "SYSTEM MODEL",
    "CPU MODEL",
    "ARCH",
    "CORES",
    "CACHE",
    "MAX FREQUENCY",
    "RAM TOTAL",
    "SWAP TOTAL",
    "TIMEZONE",
    "SHELL",
    "GPU MODEL",
    "GPU DRIVER",
    "VRAM TOTAL",
    "DISPLAY",
    "LOCAL IP",
    "INTERFACE",
    "GATEWAY",
    "MAC",
    "SDB2",
    "NVME0N1P6",
    "ESC · RETURN TO DASHBOARD",
];

/// S3/W3: `i` opens the System Info shell at 1440×900 as the centered
/// InlineModal (the black-alpha backdrop dims the corners while the panel
/// keeps `#242424`); the Var C surface exposes the hero header + the four
/// grouped section titles and the mock identity rows as `Role::Label`
/// nodes; `Esc` closes it. Exports `artifacts/sysinfo_modal.png` for the
/// VLM self-check.
#[test]
fn sysinfo_modal_open_close_and_export() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    assert!(
        !texts_of(&harness).iter().any(|s| s == "NETWORK & STORAGE"),
        "shell must start closed"
    );

    // 1. `i` opens the modal with the full W3 grammar: the neofetch hero
    // card + the four grouped sections carrying the SI1 Tier B rows. DF11:
    // the hero's top banner is the Fastfetch pair in original case
    // (`ott@ott-demo`, dim `@`). F6c: the eight present expansion rows
    // join their sections; BATTERY + TERMINAL stay omitted (the §5
    // desktop-launch omission grammar pinned in the art).
    key_tap(&mut harness, egui::Key::I);
    harness.step();
    let found = texts_of(&harness);
    for want in SYSINFO_MODAL_KEYS {
        assert!(
            found.iter().any(|s| s == want),
            "modal open missing {want:?}"
        );
    }
    for absent in ["BATTERY", "TERMINAL"] {
        assert!(
            !found.iter().any(|s| s == absent),
            "the desktop-launch mock must omit {absent:?}"
        );
    }

    // 2. Export the modal-open frame for the VLM self-check.
    let img = export_detail_artifact(&mut harness, "sysinfo_modal.png");
    assert_eq!((img.width(), img.height()), (1440, 900));
    let near = |p: &image::Rgb<u8>, target: [u8; 3], tol: u8| {
        (0..3).all(|c| p.0[c].abs_diff(target[c]) <= tol)
    };
    // InlineModal discriminator: the dimmed backdrop darkens the screen
    // corners (black-alpha 140 over the dashboard) below plain #242424,
    // while the panel (F6c: the expanded sheet now caps at screen − 100
    // and the roomy-ladder unified scroll absorbs the 113px overflow)
    // keeps the BG fill at an empty spot below the right column's last
    // row (screen y 699) and above the pinned footer band (y 794).
    let corner = img.get_pixel(10, 10);
    assert!(
        corner.0.iter().sum::<u8>() < 3 * 0x24,
        "modal backdrop must dim the corners: {corner:?}"
    );
    let panel = img.get_pixel(900, 720);
    assert!(
        near(panel, [0x24, 0x24, 0x24], 6),
        "modal panel BG missing: {panel:?}"
    );

    // 3. Escape closes the shell.
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "NETWORK & STORAGE"),
        "Escape must close the System Info shell"
    );
}

/// F1: the universal expand button end-to-end — the System Info modal's
/// framed header button expands the panel to fill the display (the panel
/// BG reaches into the ring the standard modal left dimmed, while the tiny
/// outer margin stays dimmed) and the glyph switches to Restore; a second
/// click restores the standard centered modal.
#[test]
fn sysinfo_modal_expand_fills_display_and_restores() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    key_tap(&mut harness, egui::Key::I);
    harness.step();

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let geometry = |expanded: bool| {
        ott_ui::widgets::detail_shell::shell_geometry(
            ott_ui::widgets::detail_shell::ResolvedMode::InlineModal,
            screen,
            egui::Vec2::new(960.0, ott_ui::widgets::sysinfo::needed_panel_height(&snap)),
            expanded,
        )
    };
    let std_geo = geometry(false);
    let exp_geo = geometry(true);
    let near = |p: &image::Rgb<u8>, target: [u8; 3], tol: u8| {
        (0..3).all(|c| p.0[c].abs_diff(target[c]) <= tol)
    };
    let dimmed = |p: image::Rgb<u8>| p.0.iter().sum::<u8>() < 3 * 0x24;
    let probe = |h: &mut Harness<OverTheTopApp>, x: u32, y: u32| -> image::Rgb<u8> {
        let img: image::RgbImage = h.render().expect("wgpu render").convert();
        *img.get_pixel(x, y)
    };

    // Standard modal: the ring outside the panel is dimmed backdrop, and the
    // header carries the maximize glyph's `Expand` label.
    assert!(
        dimmed(probe(&mut harness, 5, 450)),
        "the standard modal must leave a dimmed margin"
    );
    assert!(texts_of(&harness).iter().any(|s| s == "Expand"));

    // Expand: the click frame toggles, the next frame fills the display —
    // the side band (1410..1430) the standard modal left dimmed is now panel
    // BG, the 10px outer margin stays dimmed, and the glyph reads `Restore`.
    click_at(&mut harness, std_geo.expand.center());
    harness.step();
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "Restore") && !found.iter().any(|s| s == "Expand"),
        "the glyph must switch to Restore: {found:?}"
    );
    assert_eq!(
        exp_geo.panel.min.x, 10.0,
        "the expanded panel keeps the tiny outer margin"
    );
    assert!(
        near(&probe(&mut harness, 1420, 450), [0x24, 0x24, 0x24], 6),
        "the expanded panel BG must reach the side band"
    );
    assert!(
        dimmed(probe(&mut harness, 5, 450)),
        "the margin stays dimmed"
    );

    // Restore: a second click on the (moved) button shrinks back to the
    // standard centered modal.
    click_at(&mut harness, exp_geo.expand.center());
    harness.step();
    harness.step();
    assert!(
        texts_of(&harness).iter().any(|s| s == "Expand"),
        "the glyph must switch back to Expand"
    );
    assert!(
        dimmed(probe(&mut harness, 1420, 450)),
        "the side band must dim again once restored"
    );
}

/// B6/W3: on a short viewport the forced InlineModal caps at `screen − 100`
/// (the fitted panel does not fit 480px) and the unified scroll body moves
/// beneath the pinned footer: wheel-scrolling moves the content (the hero
/// card's bold header scrolls away with the body) while the footer band
/// stays put.
#[test]
fn sysinfo_modal_short_screen_caps_panel_and_scrolls_ledger() {
    let _gpu = gpu_lock();
    let config = ott_core::Config {
        detail_window_mode: ott_core::DetailWindowMode::InlineModal,
        ..ott_core::Config::default()
    };
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1200.0, 480.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider_config(cc, provider(), config));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    key_tap(&mut harness, egui::Key::I);
    harness.step();

    // The capped geometry: 480 − 2·50 = 380 tall, centered (y 50..430);
    // content rect y 119..410, unified scroll viewport y 119..374 over the
    // 728px hero+grid content (208px-tall Var 1 card — DF11/OPT 1: 403px
    // wide, crest alone left + the `ott@ott-demo` banner band right + 16 gap
    // + 504 grid on the compact ladder — the 291px content rect stays under
    // the roomy bound), pinned footer band y 374..410.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 480.0));
    let snap = ott_core::MockTelemetryProvider::new().system_info();
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineModal,
        screen,
        egui::Vec2::new(960.0, ott_ui::widgets::sysinfo::needed_panel_height(&snap)),
        false,
    );
    assert_eq!(
        geo.panel.height(),
        380.0,
        "the short screen must cap the panel at screen − 100"
    );
    assert_eq!(geo.content.min.y, 119.0);

    let before: image::RgbImage = harness.render().expect("wgpu render").convert();
    // Wheel over the scroll body (the hero card zone) — egui only routes
    // the delta to the scroll viewport under the pointer. The 200px delta
    // parks the content so the probe band below lands on the empty gap
    // between the card's bottom edge and the grid's first section title.
    harness.hover_at(egui::Pos2::new(600.0, 250.0));
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -200.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..60 {
        harness.step();
    }
    let after: image::RgbImage = harness.render().expect("wgpu render").convert();

    let bright_count = |img: &image::RgbImage, x0: u32, y0: u32, x1: u32, y1: u32| -> usize {
        (x0..x1)
            .flat_map(|x| (y0..y1).map(move |y| img.get_pixel(x, y)))
            .filter(|p| p.0.iter().all(|&c| c >= 200))
            .count()
    };
    // 1. Before: the hero card's white value column (Var 1: DF11/OPT 1 —
    //    the crest-alone column is narrower, the measured `ott@ott-demo`
    //    banner (97px) stays under the key↔value pair, so the card is 403px
    //    wide, centered → x 398–802, card top y 119, first two rows cy
    //    186/208 with the values' hard left edge at x ≈ 606) sits at the top
    //    of the scroll content. The band x 610–760 / y 176–214 catches both
    //    white value rows.
    assert!(
        bright_count(&before, 610, 176, 760, 214) > 20,
        "the hero card must start at the scroll-content top before scrolling"
    );
    // 2. After the wheel: the card scrolled away (clipped above the
    //    viewport, bottom edge at y 127) — the band lands between the right
    //    column's title rule (y 171, dark #4D4D4D, now clear above the
    //    band's top) and the first rows' keys (dim #9A9A9A), and the
    //    right-aligned values end far right of the band, so nothing bright
    //    remains.
    assert_eq!(
        bright_count(&after, 610, 176, 760, 214),
        0,
        "wheel-scrolling must move the hero card off-screen"
    );
    // 3. The pinned footer band (+ the panel's bottom pad) never moves.
    for y in 376..430 {
        for x in 0..1200 {
            assert_eq!(
                before.get_pixel(x, y),
                after.get_pixel(x, y),
                "the footer band must stay pinned while the ledger scrolls (y = {y})"
            );
        }
    }
}

/// S3/W3: at 900×600 `Auto` switches to the full-viewport HUD (whole-screen
/// `#242424` fill, no dimmed backdrop, roomier header chrome) with the same
/// Var C surface; `Esc` closes. Exports `artifacts/sysinfo_full.png`.
#[test]
fn sysinfo_full_viewport_at_compact_size_and_export() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(900.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    key_tap(&mut harness, egui::Key::I);
    harness.step();
    let found = texts_of(&harness);
    // The 900×600 content rect (531px tall) takes the compact ladder, so the
    // footer carries the compact hint; the surface discriminator is the
    // whole-screen BG fill probed below.
    for want in [
        "HARDWARE",
        "OS & KERNEL",
        "GRAPHICS & DISPLAY",
        "NETWORK & STORAGE",
        "GPU MODEL",
        "ESC · CLOSE",
    ] {
        assert!(
            found.iter().any(|s| s == want),
            "full view open missing {want:?}"
        );
    }

    let img = export_detail_artifact(&mut harness, "sysinfo_full.png");
    assert_eq!((img.width(), img.height()), (900, 600));
    // InlineFull discriminator: the whole viewport is the BG-filled HUD, so
    // the corners are exactly #242424 (no backdrop dim, no dot lattice).
    let corner = img.get_pixel(5, 5);
    assert!(
        (0..3).all(|c| corner.0[c].abs_diff(0x24) <= 2),
        "full view must fill the viewport with BG: {corner:?}"
    );

    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "MEMORY & SWAP"),
        "Escape must close the full-viewport System Info view"
    );
}

/// The S2/v4 settings label grammar, asserted when the shell opens: the
/// shell title, the 150px category rail (caption + five items), the
/// first-viewport ledger rows (the FILE section's rows ride below the fold
/// at the 520px modal height) with their segment labels, and the pinned
/// footer's RESET/SAVE band.
const SETTINGS_FORM_LABELS: [&str; 25] = [
    "SETTINGS",
    "CATEGORIES",
    "POLLING",
    "NETWORK",
    "DISPLAY",
    "ALERT RULES",
    "FILE",
    "POLL INTERVAL",
    "HISTORY SAMPLES",
    "MEMORY POLL INTERVAL",
    "PROCESS POLL INTERVAL",
    "GPU POLL INTERVAL",
    "MS",
    "INTERFACE",
    "PING TARGET",
    "WEB URL TARGET",
    "WINDOW MODE",
    "AUTO",
    "INLINE",
    "WINDOW",
    "CLOCK FORMAT",
    "12H",
    "24H",
    "RESET",
    "SAVE",
];

/// Count `#c40606` error-accent pixels (within tolerance 6) in a frame.
fn count_error_accent(img: &image::RgbImage) -> usize {
    img.pixels()
        .filter(|p| (0..3).all(|c| p.0[c].abs_diff([0xC4, 0x06, 0x06][c]) <= 6))
        .count()
}

/// S2/v4: `,` opens the Settings shell at 1440×900 as the InlineModal with
/// the v4 grammar (150px category rail + single-column ledger + pinned
/// RESET/SAVE footer); the form carries no steppers — typing `00` into the
/// HISTORY SAMPLES box (buffer `100`, cursor at the tail → `10000`) pushes
/// it past the 10-1000 ring bound and raises the red `#c40606` validation
/// banner; RESET clears it back; `Esc` closes. Exports
/// `artifacts/settings_modal.png` for the VLM self-check.
#[test]
fn settings_modal_validate_reset_close_and_export() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    assert!(
        !texts_of(&harness).iter().any(|s| s == "POLLING"),
        "settings must start closed"
    );

    // 1. `,` opens the modal with the v4 grammar (rail + ledger + footer).
    key_tap(&mut harness, egui::Key::Comma);
    harness.step();
    let found = texts_of(&harness);
    for want in SETTINGS_FORM_LABELS {
        assert!(
            found.iter().any(|s| s == want),
            "settings open missing {want:?}"
        );
    }

    // 2. The v4 form types directly: click the HISTORY SAMPLES text box
    //    (focus) and type `00` — the `100` buffer grows to `10000`, past
    //    the ring bound, and trips the validation banner. The click target
    //    comes from the same pure layout the widget paints from.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
    let shell = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineModal,
        screen,
        egui::Vec2::new(
            ott_ui::widgets::settings::MODAL_PANEL.0,
            ott_ui::widgets::settings::MODAL_PANEL.1,
        ),
        false,
    );
    let fields = ott_ui::widgets::settings::layout(shell.content);
    let history = ott_ui::widgets::settings::find_row(
        &fields,
        ott_ui::widgets::settings::RowKind::Numeric(ott_ui::widgets::settings::Field::History),
    )
    .expect("the HISTORY SAMPLES row");
    click_at(&mut harness, history.control.center());
    harness.step();
    harness.event(egui::Event::Text("00".to_owned()));
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found
            .iter()
            .any(|s| s == "history_samples = 10000 must be 10-1000"),
        "validation banner missing after the out-of-range edit: {found:?}"
    );

    // 3. Park the pointer in the dimmed corner (the harness burns the hover
    //    position into the frame) and export the invalid-state frame for the
    //    VLM self-check; probe the reserved #c40606 error accent.
    harness.hover_at(egui::Pos2::new(10.0, 10.0));
    harness.step();
    let img = export_detail_artifact(&mut harness, "settings_modal.png");
    assert_eq!((img.width(), img.height()), (1440, 900));
    let red = count_error_accent(&img);
    assert!(
        red > 50,
        "expected #c40606 banner/box-border pixels, got {red}"
    );

    // 4. RESET clears the banner — the buffers re-sync from the restored
    //    defaults and the dim status line takes over the footer.
    click_at(&mut harness, fields.reset_btn.center());
    harness.step();
    harness.step();
    let found = texts_of(&harness);
    assert!(
        !found.iter().any(|s| s.starts_with("history_samples =")),
        "reset must clear the banner: {found:?}"
    );
    assert!(
        found.iter().any(|s| s.starts_with("defaults restored")),
        "reset must report the restored defaults: {found:?}"
    );

    // 5. Escape closes the shell.
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "POLLING"),
        "Escape must close the Settings shell"
    );
}

/// S5: the three detail surfaces are mutually exclusive — the System Info
/// and Settings shells replace each other (only one shell open at a time),
/// the T35 process modal owns the overlay slot while open (the `i`/`,`
/// toggles are ignored under it), and `Esc` closes the topmost surface.
#[test]
fn detail_surfaces_mutually_exclusive() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    // 1. `i` opens System Info; `,` replaces it with Settings; `i` swaps
    //    back — the two shells never coexist.
    key_tap(&mut harness, egui::Key::I);
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "NETWORK & STORAGE"),
        "`i` must open the System Info shell: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "POLLING"),
        "Settings must not coexist with System Info: {found:?}"
    );

    key_tap(&mut harness, egui::Key::Comma);
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "POLLING"),
        "`,` must open the Settings shell: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "MEMORY & SWAP"),
        "Settings must replace System Info: {found:?}"
    );

    key_tap(&mut harness, egui::Key::I);
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "NETWORK & STORAGE"),
        "`i` must swap back to System Info: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "POLLING"),
        "System Info must replace Settings: {found:?}"
    );

    // Esc closes the open shell (topmost — the only surface).
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "MEMORY & SWAP"),
        "Escape must close the System Info shell"
    );

    // 2. The T35 process modal owns the overlay slot: while it is open the
    //    `i`/`,` toggles are ignored and `Esc` closes the modal itself.
    let t = detail_targets();
    click_at(&mut harness, t.chrome_row);
    harness.step();
    assert!(
        texts_of(&harness).iter().any(|s| s == "STOP ALL"),
        "process modal must open from the row click"
    );

    key_tap(&mut harness, egui::Key::I);
    harness.step();
    key_tap(&mut harness, egui::Key::Comma);
    harness.step();
    let found = texts_of(&harness);
    assert!(
        !found.iter().any(|s| s == "MEMORY & SWAP"),
        "`i` must be ignored under the T35 modal: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "POLLING"),
        "`,` must be ignored under the T35 modal: {found:?}"
    );
    assert!(
        found.iter().any(|s| s == "STOP ALL"),
        "the T35 modal must survive the ignored toggles: {found:?}"
    );

    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "STOP ALL"),
        "Escape must close the topmost T35 modal"
    );
}

/// GN6: the embedded dashboard lens → pop-out flow — the trigger chip on
/// the seated `Panel::GlobalNet` lane opens the full Global Network shell
/// over the **same** shared state (the shell's ledger meta carries the
/// sampled 18-row table), and `Esc` closes back to the embedded preview.
#[test]
fn global_net_popout_opens_and_closes() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    // 1. The embedded lens is seated: the `GLOBAL NET` tag + the live
    //    count readout (NC6: the single `<N> ACTIVE` metric over the
    //    shared state's established connections) are in the tree.
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "GLOBAL NET"),
        "embedded lens missing: {found:?}"
    );
    assert!(
        found.iter().any(|s| s == "12 ACTIVE"),
        "count readout missing: {found:?}"
    );
    assert!(
        !found.iter().any(|s| s == "GLOBAL NETWORK"),
        "the pop-out shell must start closed"
    );

    // 2. The trigger click opens the full shell over the shared state —
    //    the shell title + the ledger meta (the sampled table's row count)
    //    prove the shell renders the embedded lens's very state.
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let lane = active_rect(ott_ui::layout::Panel::GlobalNet, [1440.0, 900.0], true);
    let trigger = ott_ui::widgets::global_network::embedded::embedded_layout(&ctx, lane, {
        // The lens layout only measures text widths; any state of the
        // right shape resolves the trigger chip's anchor.
        &mock_global_net_state()
    })
    .trigger;
    click_at(&mut harness, trigger.center());
    harness.step();
    harness.step();
    let found = texts_of(&harness);
    assert!(
        found.iter().any(|s| s == "GLOBAL NETWORK"),
        "pop-out shell missing after the trigger click: {found:?}"
    );
    assert!(
        found.iter().any(|s| s == "18 rows · 1 Hz"),
        "the shell must render the shared sampled state: {found:?}"
    );

    // 3. `Esc` closes back to the embedded preview.
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    harness.step();
    let found = texts_of(&harness);
    assert!(
        !found.iter().any(|s| s == "GLOBAL NETWORK"),
        "Escape must close the pop-out shell"
    );
    assert!(
        found.iter().any(|s| s == "GLOBAL NET"),
        "the embedded lens must return after the close"
    );
}

/// The mock surface state for the trigger-anchor measurement above (the
/// lens layout only measures text widths — the E15 §6 mock resolves the
/// same anchors the production state would).
fn mock_global_net_state() -> ott_ui::widgets::global_network::GlobalNetworkState {
    ott_ui::widgets::global_network::GlobalNetworkState::mock()
}

/// DF2: the DIAG tab renders the finalized first-party-DNS topology
/// end-to-end through the real pop-out path — the tab click flips the hub
/// selection, the body paints the framed `LOCAL / ROUTER / INTERNET`
/// chain, the Circle-in-Circle `DNS` fork node and the quiet `IPv6` +
/// `RE-TEST` bar. The lane readings themselves are host-dependent (the
/// auto-spawned sweep probes for real), so only the chrome grammar is
/// pinned here.
#[test]
fn diag_tab_renders_the_first_party_dns_topology() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }

    // Open the pop-out (the same trigger click as the close test above).
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let lane = active_rect(ott_ui::layout::Panel::GlobalNet, [1440.0, 900.0], true);
    let trigger = ott_ui::widgets::global_network::embedded::embedded_layout(&ctx, lane, {
        &mock_global_net_state()
    })
    .trigger;
    click_at(&mut harness, trigger.center());
    harness.step();
    harness.step();

    // Click the DIAG cell of the hub tab bar (the same geometry the shell
    // resolves: modal panel → content → hub layout → even toggle cells).
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineModal,
        screen,
        egui::Vec2::new(1280.0, 760.0),
        false,
    );
    let hub = ott_ui::widgets::global_network::hub::hub_layout(geo.content);
    let tabs = ott_ui::widgets::global_network::hub::visible_tabs(&ott_core::net_wifi::detect());
    let toggle = ott_ui::widgets::global_network::hub::tab_toggle_rect(&ctx, hub.tabs, &tabs);
    let cell_w = toggle.width() / tabs.len().max(1) as f32;
    let diag = tabs
        .iter()
        .position(|t| *t == ott_ui::widgets::global_network::hub::HubTab::Diag)
        .expect("the DIAG tab is always visible");
    click_at(
        &mut harness,
        egui::Pos2::new(
            toggle.min.x + cell_w * (diag as f32 + 0.5),
            toggle.center().y,
        ),
    );
    harness.step();
    harness.step();

    let found = texts_of(&harness);
    for expected in ["LOCAL", "ROUTER", "INTERNET", "DNS", "IPv6"] {
        assert!(
            found.iter().any(|s| s == expected),
            "the DIAG tab must render {expected}: {found:?}"
        );
    }
    // The prominent re-test control: `RE-TEST` at rest, `RUNNING...`
    // while the auto-spawned sweep is in flight.
    assert!(
        found.iter().any(|s| s == "RE-TEST") || found.iter().any(|s| s == "RUNNING..."),
        "the DIAG bar must carry the re-test control: {found:?}"
    );
}

/// AL4/T9: `Alt+A` toggles the unified title bar chrome end-to-end — the
/// binding lives in the rail's paint pass, so the state flip proves the key
/// event reached the surface: OFF by default (the snapshot suite stays
/// untouched), ON after the tap (the band reserves + reflows), back
/// OFF after the second tap (the exact bar-free layout returns).
#[test]
fn alt_a_toggles_the_title_bar_chrome() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    assert!(
        !harness.state().alerts_bar_enabled(),
        "the bar starts OFF (the config default)"
    );

    // The tap: kittest queues the alt-modifier-down event, the key press
    // and the modifier-up (one frame per event — the binding reads
    // `key_pressed(A) && modifiers.alt`, and egui tracks modifiers via
    // `ModifiersChanged` events exactly like the real backends).
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };
    for _ in 0..2 {
        harness.key_down_modifiers(alt, egui::Key::A);
        harness.key_up(egui::Key::A);
        harness.step();
    }
    // One tap flipped it ON, the second flipped it back OFF.
    assert!(
        !harness.state().alerts_bar_enabled(),
        "two Alt+A taps must return the bar to its default state"
    );

    // A single tap lands ON.
    harness.key_down_modifiers(alt, egui::Key::A);
    harness.key_up(egui::Key::A);
    harness.step();
    assert!(
        harness.state().alerts_bar_enabled(),
        "Alt+A turns the bar ON"
    );
}

/// AL5/T9/W1b: the alert group expands the drawer end-to-end — the group
/// click opens the dropdown (the rail's dispatch routes the hit to
/// [`DrawerHit`](ott_ui::widgets::alerts_drawer::DrawerHit)::Drawer) and
/// `Esc` closes it back to the bare rail (the drawer yields the overlay slot
/// like every shell).
#[test]
fn alerts_chip_expands_the_drawer_and_esc_closes() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    // The bar ON (the Alt+A contract above).
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };
    harness.key_down_modifiers(alt, egui::Key::A);
    harness.key_up(egui::Key::A);
    harness.step();
    assert!(harness.state().alerts_bar_enabled());
    assert!(
        !harness.state().alerts_drawer_open(),
        "the drawer starts closed"
    );

    // The alert group click expands the drawer (the group's rect is the
    // shared pure layout — the same rect the painter hits).
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let chip = ott_ui::widgets::header::alerts_rect(
        &ctx,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0)),
        0,
    );
    click_at(&mut harness, chip.center());
    harness.step();
    harness.step();
    assert!(
        harness.state().alerts_drawer_open(),
        "the count chip expands the drawer"
    );

    // P3 (Var 4B): the floating card geometry end-to-end (the probe lives
    // in the helper below — the test stays inside the line lint).
    assert_var4b_card_floats(&mut harness, &ctx);

    // `Esc` closes it (no shell owns the slot — the drawer's own binding).
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    harness.step();
    assert!(
        !harness.state().alerts_drawer_open(),
        "Esc closes the drawer"
    );
    assert!(
        harness.state().alerts_bar_enabled(),
        "the bar survives the drawer's close"
    );
}

/// P3 (Var 4B): the floating card's pixel probe — the 8px gap band below
/// the bar must stay clean air (zero stem line) and the crisp 1px
/// `#4D4D4D` top border must seat exactly 8px under the bar band, right
/// edge under the alert group.
fn assert_var4b_card_floats(harness: &mut Harness<OverTheTopApp>, ctx: &egui::Context) {
    let img: image::RgbImage = harness.render().expect("render").convert();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let anchor = ott_ui::widgets::header::alerts_rect(ctx, screen, 0);
    let right = anchor
        .max
        .x
        .min(1440.0 - ott_ui::widgets::alerts_drawer::MARGIN);
    let left = (right - ott_ui::widgets::alerts_drawer::FEED_W)
        .max(ott_ui::widgets::alerts_drawer::MARGIN);
    let near_border = |p: &image::Rgb<u8>| {
        p.0[0].abs_diff(0x4D) <= 2 && p.0[1].abs_diff(0x4D) <= 2 && p.0[2].abs_diff(0x4D) <= 2
    };
    let (x0, x1) = ((left as u32) + 8, (right as u32) - 8);
    let mut gap_stem = 0;
    for y in 45u32..52 {
        for x in x0..x1 {
            if near_border(img.get_pixel(x, y)) {
                gap_stem += 1;
            }
        }
    }
    assert_eq!(
        gap_stem, 0,
        "the 8px gap below the bar must stay clean air (zero stem)"
    );
    let mut border_px = 0;
    for x in x0..x1 {
        if near_border(img.get_pixel(x, 52)) {
            border_px += 1;
        }
    }
    assert!(
        border_px >= (x1 - x0) - 4,
        "the crisp 1px #4D4D4D top border must seat at y=52, got {border_px} of {}",
        x1 - x0
    );
}

/// The hostname title opens the SysInfo shell end-to-end: the bar's left
/// title is the host identity's Fastfetch-matched `user@hostname` (the mock
/// machine's `ott@ott-demo`, sampled through the never-block provider
/// lock), and clicking its hit rect dispatches the same SysInfo open/toggle
/// action as the `i` binding; `Esc` closes it back to the bare rail.
#[test]
fn hostname_title_click_opens_the_sysinfo_shell() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider()));
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    // The bar ON (the Alt+A contract above).
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };
    harness.key_down_modifiers(alt, egui::Key::A);
    harness.key_up(egui::Key::A);
    harness.step();
    assert!(harness.state().alerts_bar_enabled());

    // The hostname title's rect — the shared pure layout (the same rect the
    // painter hits); the mock identity's halves are `ott` / `ott-demo`.
    let ctx = egui::Context::default();
    ctx.set_fonts(ott_ui::theme::font_definitions());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let title = ott_ui::widgets::header::title_rect(&ctx, screen, "ott", "ott-demo");
    assert!(
        !texts_of(&harness).iter().any(|s| s == "NETWORK & STORAGE"),
        "the shell must start closed"
    );

    // The title click opens the shell (one frame for the click event, one
    // for the shell's per-frame snapshot re-sample).
    click_at(&mut harness, title.center());
    harness.step();
    harness.step();
    assert!(
        texts_of(&harness).iter().any(|s| s == "NETWORK & STORAGE"),
        "the hostname title opens the SysInfo shell"
    );

    // `Esc` closes it (the shell owns the overlay slot while open, so the
    // title's toggle seam is the key binding + the ✕ here).
    key_tap(&mut harness, egui::Key::Escape);
    harness.step();
    harness.step();
    assert!(
        !texts_of(&harness).iter().any(|s| s == "NETWORK & STORAGE"),
        "Esc closes the SysInfo shell"
    );
    assert!(
        harness.state().alerts_bar_enabled(),
        "the bar survives the shell's close"
    );
}
