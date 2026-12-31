//! FUP3 headless verification harness (test-only, `#[ignore]`d so the
//! workspace gate never renders): the File Usage Sunburst modal through
//! the real `detail_shell` at 1:1 over a fixture arena carrying many
//! 0.0–1.0 GB slivers (the FUP1 streak stress set), saved as a PNG into
//! `refactor/research/v0134_ux/file_usage_polish_verify/`.
//!
//! One frame pins the whole FUP1–FUP3 story: zero vertical streaks (the
//! untextured mesh ring fills stay inside the disc), the single unified
//! top strip, no sunburst legend, no breadcrumb bridge line, the compact
//! 30px ledger rows and the clickable NAME/SIZE sort headers.
//!
//! Run: `cargo test -p ott-ui file_usage_polish_verify_png -- --ignored`

use std::path::Path;

use eframe::egui::{self, Pos2, Rect};
use egui_kittest::Harness;
use image::buffer::ConvertBuffer;
use ott_core::{
    DetailWindowMode, FileNode, NodeFlags, ScanSummary, DEFAULT_SUNBURST_DEPTH,
    DEFAULT_TREEMAP_DEPTH,
};

use crate::{
    theme,
    widgets::{
        detail_shell::{shell_geometry, show_detail_shell, ResolvedMode, ShellSpec},
        file_usage::{self, viz::VizDepths, FileUsageState, ScanState, TITLE},
    },
};

/// Decimal GB (the §9 contract unit).
const GB: u64 = 1_000_000_000;
/// Verification viewport (the research-sheet standard).
const SIZE: (f32, f32) = (1280.0, 760.0);
/// The shell's modal panel size (the app's `paint_file_usage_shell`).
const PANEL: (f32, f32) = (1120.0, 720.0);
/// Brightest luma allowed OUTSIDE the panel: the dimmed backdrop only —
/// an off-screen AA streak (the FUP1 bug) would blow past this ceiling.
const OUTER_LUMA_MAX: u8 = 0x60;

/// One fixture arena row (size in decimal GB, `files` = subtree files;
/// the story rows' dirs/skipped/boundary fields are tweaked by the caller).
fn node(parent: u32, name: &str, size_gb: f64, files: u64) -> FileNode {
    FileNode {
        parent,
        name: name.to_owned(),
        size_bytes: (size_gb * GB as f64) as u64,
        self_bytes: (size_gb * GB as f64) as u64,
        file_count: files,
        dir_count: 1,
        skipped: 0,
        flags: NodeFlags::empty(),
        direct_files: Vec::new(),
        other_files_bytes: 0,
        other_files_count: 0,
    }
}

/// The fixture: the §9 mock's headline branch (Projects + its subdivision,
/// Videos, `.cache`, misc, Downloads, the `/mnt/nas` boundary stub) plus
/// 24 small 0.05–0.95 GB volume slivers — the FUP1 streak stress set —
/// settled as a completed scan of a 512 GB volume (used = the tree total).
fn fixture() -> FileUsageState {
    let mut nodes = vec![
        node(u32::MAX, "~", 0.0, 214_690),
        node(0, "Projects", 52.3, 4_812),
        node(1, "models", 31.7, 0),
        node(1, "datasets", 18.5, 0),
        node(1, "over-the-top", 2.1, 0),
        node(0, "Videos", 31.0, 142),
        node(0, ".cache", 18.4, 210_331),
        node(0, "misc", 11.4, 0),
        node(0, "Downloads", 9.6, 1_204),
    ];
    nodes[0].dir_count = 34;
    nodes[0].skipped = 1;
    nodes[6].skipped = 1; // `.cache` — the r2 skip story
                          // The sliver set: 0.05–0.95 GB in 0.05 steps, cycled to 24 rows.
    for i in 0..24 {
        let gb = 0.05 * ((i % 19) + 1) as f64;
        nodes.push(node(0, &format!("vol_{i:02}"), gb, 1));
    }
    let mut nas = node(0, "/mnt/nas", 0.0, 0);
    nas.flags = NodeFlags::MOUNT_BOUNDARY;
    nodes.push(nas);
    // Root size = the children's sum (derivation-consistent, §9 rule).
    let total: u64 = nodes[1..].iter().map(|n| n.size_bytes).sum();
    nodes[0].size_bytes = total;
    nodes[0].self_bytes = total;
    let summary = ScanSummary {
        root: std::path::PathBuf::from("~"),
        total_bytes: total,
        total_files: 214_690,
        total_dirs: 34,
        skipped_dirs: 1,
        elapsed: std::time::Duration::from_millis(2_400),
        cancelled: false,
        capped: false,
        complete: true,
        top_files: Vec::new(),
    };
    let mut state =
        FileUsageState::from_arena("~", nodes, Vec::new(), Some(summary), ScanState::Completed);
    state.set_volume("512 GB");
    state.set_partition(total, 512 * GB);
    state
}

/// The verification app: the fixture through the real shell (the app's
/// `paint_file_usage_shell` grammar — Auto mode, empty meta, stable id).
struct VerifyApp {
    state: FileUsageState,
}

impl eframe::App for VerifyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let depths = VizDepths {
            sunburst: DEFAULT_SUNBURST_DEPTH,
            treemap: DEFAULT_TREEMAP_DEPTH,
        };
        let spec = ShellSpec {
            mode: DetailWindowMode::Auto,
            title: TITLE,
            meta: "",
            panel_size: egui::Vec2::new(PANEL.0, PANEL.1),
            id: "file_usage",
        };
        let _ = show_detail_shell(ui, ui.max_rect(), &spec, &mut |ui, rect| {
            file_usage::render(ui, rect, &mut self.state, depths)
        });
    }
}

/// The FUP3 verification shot (manual, `--ignored`): renders the modal,
/// asserts the exact 1:1 size, a non-blank frame and — the streak gate —
/// zero bright pixels outside the panel (only the dimmed backdrop may
/// live there), then saves the PNG for visual review.
#[test]
#[ignore = "manual headless render into refactor/research/v0134_ux/file_usage_polish_verify/"]
fn file_usage_polish_verify_png() {
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::Vec2::new(SIZE.0, SIZE.1))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            theme::install(cc);
            VerifyApp { state: fixture() }
        });
    harness.step();
    harness.step();
    let rendered = harness.render().expect("wgpu render failed");
    assert_eq!(
        (rendered.width(), rendered.height()),
        (SIZE.0 as u32, SIZE.1 as u32),
        "rendered size must be exactly 1:1 with the target canvas"
    );
    // The streak gate: outside the resolved panel only the dimmed backdrop
    // may live — an off-screen AA spike would blow past the luma ceiling.
    let gray: image::GrayImage = rendered.convert();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::Vec2::new(SIZE.0, SIZE.1));
    let panel = shell_geometry(
        ResolvedMode::InlineModal,
        screen,
        egui::Vec2::new(PANEL.0, PANEL.1),
        false,
    )
    .panel;
    let mut colors = std::collections::HashSet::new();
    for (i, px) in gray.pixels().enumerate() {
        colors.insert(*px);
        let (x, y) = ((i as u32) % gray.width(), (i as u32) / gray.width());
        let inside = x as f32 >= panel.min.x
            && (x + 1) as f32 <= panel.max.x
            && y as f32 >= panel.min.y
            && (y + 1) as f32 <= panel.max.y;
        if !inside {
            assert!(
                px.0[0] <= OUTER_LUMA_MAX,
                "bright pixel ({x},{y}) outside the panel — an AA streak escaped"
            );
        }
    }
    assert!(colors.len() > 2, "render must be non-blank");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../refactor/research/v0134_ux/file_usage_polish_verify");
    std::fs::create_dir_all(&dir).expect("create verify dir");
    let path = dir.join("file_usage_sunburst_modal_1280x760.png");
    rendered.save(&path).expect("save PNG");
    println!("rendered {}", path.display());
}
