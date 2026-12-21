//! Headless `egui_kittest` snapshot harness.
//!
//! Renders [`OverTheTopApp`] with the SPEC §6.2 pre-seeded
//! [`MockTelemetryProvider`](ott_core::MockTelemetryProvider) at standard and
//! ultra-wide sizes via the wgpu (software) renderer and writes PNGs to
//! `refactor/poc/artifacts/`, then verifies exact dimensions, the `#242424`
//! background, the `#444444` dot lattice, and — per T7 — strict monochrome
//! enforcement: zero pixels of the retired pastel accents.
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

/// Verify a PNG: exists, exact dimensions, contains the `#242424` background
/// and the `#444444` dot lattice, and has more than 2 distinct RGB colors
/// (non-blank render).
fn verify_artifact(path: &std::path::Path, width: u32, height: u32) {
    assert!(path.exists(), "artifact missing: {}", path.display());

    let img = image::open(path).expect("open PNG").to_rgb8();
    assert_eq!(
        (img.width(), img.height()),
        (width, height),
        "PNG dimensions must be exactly {width}x{height}"
    );

    let bg = image::Rgb([0x24, 0x24, 0x24]);
    let dots = image::Rgb([0x44, 0x44, 0x44]);
    let mut has_bg = false;
    let mut dot_hits = 0usize;
    let mut colors = std::collections::HashSet::new();
    for pixel in img.pixels() {
        if *pixel == bg {
            has_bg = true;
        }
        if (0..3).all(|c| pixel.0[c].abs_diff(dots.0[c]) <= 8) {
            dot_hits += 1;
        }
        colors.insert(*pixel);
    }

    assert!(
        has_bg,
        "expected #242424 background pixels in {}",
        path.display()
    );
    assert!(
        dot_hits > 200,
        "expected #444444 dot-lattice pixels in {}, got {dot_hits}",
        path.display()
    );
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
}

/// T19: the block matrix is strictly 2-tier (v1 `graph.tsx` maps only
/// `memoryActiveUsage`; the buff/cache entry is commented out): active
/// `#FFFFFF` and free `rgb(50,50,50)` cells inside the memory content box,
/// zero mid-gray buff/cache cells in the grid body, and zero bleed outside
/// the content box — the lattice gutter ring around the content box may only
/// hold background and dot-lattice pixels (the `#444444` dots sit far outside
/// every tier tolerance).
#[test]
fn memory_grid_two_tier_and_containment() {
    let img = render_frame(None, [1440, 900]);

    // Standard 1440×900 memory lattice rect (SPEC §4.2): x∈[395,1395],
    // y∈[25,325]; content box = rect − 20px width / 24px height →
    // x∈[405,1385], y∈[37,313]; the grid body starts below the 20px header
    // row at y=57 (the header's antialiased text glyphs may pass through
    // mid-gray tones, so the no-gray gate only covers the cell body).
    let lattice = (395.0f32, 25.0f32, 1395.0f32, 325.0f32);
    let content = (405.0f32, 37.0f32, 1385.0f32, 313.0f32);
    let body_top = 57.0f32;
    let near = |p: &image::Rgb<u8>, t: [u8; 3]| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= 3);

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
        let is_free = near(pixel, [50, 50, 50]);
        let is_cache = near(pixel, [150, 150, 150]);
        let is_white = pixel.0.iter().all(|&c| c >= 250);
        if in_body {
            if is_free {
                free += 1;
            }
            if is_cache {
                cache += 1;
            }
            if is_white {
                active += 1;
            }
        }
        if (is_free || is_cache || is_white) && !in_content {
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

    let layout = ott_ui::layout::Layout::compute(egui::Vec2::new(1440.0, 900.0));
    let rect = layout
        .rect(ott_ui::layout::Panel::Processes)
        .expect("processes rect at 1440x900");
    let geo = ott_ui::widgets::processes::geometry(rect);
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);

    // Row 0 CPU cell: sample the empty left part (value text is right-aligned).
    let expected = ott_ui::widgets::processes::cell_tint(0.88, false);
    let cell = ott_ui::widgets::processes::value_cell(&geo, 0, false);
    let exp = [expected.r(), expected.g(), expected.b()];
    let tint_hits = img
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let px = *x as f32;
            let py = *y as f32;
            px >= cell.min.x + 3.0
                && px <= cell.min.x + 30.0
                && py >= cell.min.y + 12.0
                && py <= cell.min.y + 24.0
                && near(p, exp, 1)
        })
        .count();
    assert!(
        tint_hits > 50,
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

    let layout = ott_ui::layout::Layout::compute(egui::Vec2::new(1440.0, 900.0));
    let rect = layout
        .rect(ott_ui::layout::Panel::Network)
        .expect("network rect at 1440x900");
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

    let layout = ott_ui::layout::Layout::compute(egui::Vec2::new(1440.0, 900.0));
    let rect = layout
        .rect(ott_ui::layout::Panel::PingWeb)
        .expect("pingweb rect at 1440x900");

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
}

/// SPEC §6.3 pixel gate (T12): the pre-seeded mock's trailing temps sit in
/// the 80–95°C band, so the `0.3r` temp-orbit band must contain at least one
/// `#FFFFFF→#FF0000` hot-range pixel (red-dominant). The monochrome palette
/// paints R=G=B everywhere else, so any red-dominant pixel inside the band
/// can only come from a gradient temp dot.
#[test]
fn temp_orbit_band_contains_hot_gradient_pixels() {
    let img = render_frame(None, [1440, 900]);

    // Standard 1440×900 layout (SPEC §4.2): CPU rect x∈[45,345], y∈[25,325]
    // → dial center (195,175); content side 276px → r = 276·145/300 ≈ 133.4.
    // The temp dot ring rides 0.3r ≈ 40.0px out with the v1 2-viewBox-unit
    // (≈1.84px) dot radius; +2px of antialiasing slack.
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
/// T4 API note).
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
}

/// T29 pixel probe: the `#AAA` legend rule must separate the disk header from
/// the partition rows inside the standard-layout disk rect.
#[test]
fn disk_legend_rule_pixel_probe() {
    let img = render_frame(None, [1440, 900]);

    let layout = ott_ui::layout::Layout::compute(egui::Vec2::new(1440.0, 900.0));
    let rect = layout
        .rect(ott_ui::layout::Panel::Disk)
        .expect("disk rect at 1440x900");
    let rule_y = (rect.min.y + ott_ui::widgets::disk::LEGEND_HEIGHT - 1.0) as u32;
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

/// T34 off-by-default verification: with the default config the layout has
/// NO GPU panel and memory keeps its full 11-cell height — nothing is
/// reserved for the strip, so the exported dashboards stay byte-identical
/// when no GPU is on. Only the GPU-enabled layout shrinks memory to 8 cells
/// and adds the 2-cell strip rect (verified end-to-end by the render test
/// below, plus the md5 baseline of the regenerated artifacts).
#[test]
fn gpu_strip_absent_by_default() {
    let size = egui::Vec2::new(2400.0, 600.0);

    let default_layout = ott_ui::layout::Layout::compute(size);
    assert!(
        default_layout.rect(ott_ui::layout::Panel::Gpu).is_none(),
        "default layout must not place a GPU panel"
    );
    let memory = default_layout
        .rect(ott_ui::layout::Panel::Memory)
        .expect("memory rect");
    assert_eq!(
        memory.height(),
        550.0,
        "GPU-off memory keeps the full 11-cell height (v1 row.tsx)"
    );

    // The enabled layout is the only one that reserves the strip: v1
    // `engine/row.tsx` places it at `totalHeight - padding * 2` with the
    // memory width, shrinking memory by 3 cells.
    let gpu_layout = ott_ui::layout::Layout::compute_with_options(
        size,
        ott_ui::layout::LayoutOptions { gpu_enabled: true },
    );
    let strip = gpu_layout
        .rect(ott_ui::layout::Panel::Gpu)
        .expect("gpu rect in the enabled layout");
    assert_eq!(
        (strip.min, strip.max),
        (egui::pos2(625.0, 475.0), egui::pos2(1475.0, 575.0))
    );
    let gpu_memory = gpu_layout
        .rect(ott_ui::layout::Panel::Memory)
        .expect("memory rect");
    assert_eq!(
        gpu_memory.height(),
        400.0,
        "GPU-on memory shrinks to 8 cells"
    );
}

/// T34: with `gpu_enabled` the ultra-wide row gains the VRAM strip — white
/// (used) and `rgb(50,50,50)` (free) bar pixels inside the strip rect, memory
/// shrunk to 8 cells (v1 `engine/row.tsx`: `totalHeight - padding * 3`), and
/// the render exported as `dashboard_ultrawide_gpu.png` for visual review.
#[test]
fn gpu_enabled_ultrawide_vram_bars() {
    let _gpu = gpu_lock();
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(2400.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            OverTheTopApp::with_direct_provider_config(
                cc,
                provider(),
                ott_core::Config {
                    gpu_enabled: true,
                    ..ott_core::Config::default()
                },
            )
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

    let layout = ott_ui::layout::Layout::compute_with_options(
        egui::Vec2::new(2400.0, 600.0),
        ott_ui::layout::LayoutOptions { gpu_enabled: true },
    );
    let strip = layout.rect(ott_ui::layout::Panel::Gpu).expect("gpu rect");
    let memory = layout
        .rect(ott_ui::layout::Panel::Memory)
        .expect("memory rect");
    // v1 row engine: the GPU strip steals 3 cells of memory height (gutter +
    // 2-cell strip), so memory shrinks from 11 to 8 cells (400px).
    assert_eq!(memory.height(), 400.0);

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
    // 83 bars ride the white tier, the rest stay free-gray.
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
/// reaches the tree on its own — T4 API note). The calm 4s cadence pins the
/// header to mock GPU frame 0 in this fast headless run.
#[test]
fn gpu_readout_semantic_text_present() {
    // No `.wgpu()`: this test only inspects the accesskit tree and never
    // calls `render()`, so the lazy renderer never creates a GPU device.
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(2400.0, 600.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            OverTheTopApp::with_direct_provider_config(
                cc,
                provider(),
                ott_core::Config {
                    gpu_enabled: true,
                    ..ott_core::Config::default()
                },
            )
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

/// T33: tall-viewport snapshot (1800×1600, mirroring `v1_reference_tall.png`)
/// — the disk panel is 850px tall, so the ≥400px gate renders the Voronoi blob
/// chart beside the list: used white cells, free `rgb(50,50,50)` cells and
/// `#4D4D4D` disk borders must all paint inside the viewBox content box.
#[test]
fn disk_blobs_tall_snapshot() {
    let img = render_frame(Some("dashboard_tall.png"), [1800, 1600]);
    verify_artifact(&artifact_path("dashboard_tall.png"), 1800, 1600);

    let layout = ott_ui::layout::Layout::compute(egui::Vec2::new(1800.0, 1600.0));
    let rect = layout
        .rect(ott_ui::layout::Panel::Disk)
        .expect("disk rect at 1800x1600");
    assert!(ott_ui::widgets::disk_blobs::chart_visible(rect));
    let content =
        ott_ui::widgets::disk_blobs::content_rect(ott_ui::widgets::disk_blobs::chart_rect(rect));
    let near =
        |p: &image::Rgb<u8>, t: [u8; 3], tol: u8| (0..3).all(|c| p.0[c].abs_diff(t[c]) <= tol);

    let (mut white, mut free, mut border) = (0usize, 0usize, 0usize);
    for (x, y, p) in img.enumerate_pixels() {
        let (px, py) = (x as f32, y as f32);
        if px < content.min.x || px >= content.max.x || py < content.min.y || py >= content.max.y {
            continue;
        }
        if near(p, [255, 255, 255], 4) {
            white += 1;
        }
        if near(p, [50, 50, 50], 3) {
            free += 1;
        }
        if near(p, [0x4D, 0x4D, 0x4D], 2) {
            border += 1;
        }
    }
    assert!(
        white > 20_000,
        "expected white used cells in the blob chart, got {white}px"
    );
    assert!(
        free > 2_000,
        "expected rgb(50,50,50) free cells in the blob chart, got {free}px"
    );
    assert!(
        border > 200,
        "expected #4D4D4D disk borders in the blob chart, got {border}px"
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
    let layout = ott_ui::layout::Layout::compute_with_options(
        egui::vec2(1440.0, 900.0),
        ott_ui::layout::LayoutOptions::default(),
    );
    let list = ott_ui::widgets::processes::geometry(
        layout
            .rect(ott_ui::layout::Panel::Processes)
            .expect("processes rect at 1440x900"),
    );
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
    let geo = ott_ui::widgets::process_detail::modal_geometry(screen, false);
    let geo_on = ott_ui::widgets::process_detail::modal_geometry(screen, true);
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
/// executes the safe no-op handler raising the "Kill disabled in POC" banner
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
        found.iter().any(|s| s == "Kill disabled in POC"),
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
        !found.iter().any(|s| s == "Kill disabled in POC"),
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
