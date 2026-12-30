//! Headless real-widget layout preview for the `real-shape-layout-renders` loop (L2+).
//!
//! Renders the **actual** `ott-ui` widget painters (no wireframes) at explicit
//! preview rects onto offscreen PNGs via `egui_kittest`, fed by the
//! deterministic [`MockTelemetryProvider::preseeded`] stream. The production
//! dashboard layout (`app/mod.rs`, `layout/`) is **not** touched: this example
//! computes its own lattice-snapped rects per viewport so every aspect ratio
//! can be reviewed against `SHAPE_CONSTRAINTS.md`.
//!
//! Usage: `cargo run -p ott-ui --example layout_preview -- --var a|b|c`
//! ("Ledger & Storage Hero" = b, "GPU-Included Complete HUD" = c).

use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use image::buffer::ConvertBuffer;
use ott_core::{
    Config, HttpProbe, MockHttpProbe, MockPingProbe, MockTelemetryProvider, PingProbe,
    TelemetryProvider,
};
use ott_ui::anim::HEADLESS_TICK_MS;
use ott_ui::layout::{self, Panel};
use ott_ui::{format, theme, widgets};

/// Frames stepped before the final render. The pre-seed run (100) fills the
/// CPU history ring; stepping past it keeps pushing dotflow columns so the
/// network lanes read dense across the full width of every viewport (the
/// mock provider stays deterministic either way).
const RENDER_FRAMES: usize = 520;

/// The six review viewports (portrait, 16:10, 16:9, 21:9, 4K, 4:1). Output
/// files are prefixed with the variation letter chosen on the CLI.
const VIEWPORTS: [([u32; 2], &str); 6] = [
    ([900, 1400], "900x1400"),
    ([1440, 900], "1440x900"),
    ([1920, 1080], "1920x1080"),
    ([3440, 1440], "3440x1440"),
    ([3840, 2160], "3840x2160"),
    ([2400, 600], "2400x600"),
];

/// Per-axis lattice mapping for one preview viewport.
struct Lat {
    mx: f32,
    my: f32,
}

impl Lat {
    fn new(w: f32, h: f32) -> Self {
        Self {
            mx: layout::lattice_margin(w),
            my: layout::lattice_margin(h),
        }
    }

    /// Lattice rect for the cell span `[cx0,cx1) x [cy0,cy1)`.
    fn rect(&self, cx0: usize, cy0: usize, cx1: usize, cy1: usize) -> egui::Rect {
        egui::Rect::from_min_max(
            egui::pos2(
                layout::point_to_pixel(cx0 as f32, self.mx),
                layout::point_to_pixel(cy0 as f32, self.my),
            ),
            egui::pos2(
                layout::point_to_pixel(cx1 as f32, self.mx),
                layout::point_to_pixel(cy1 as f32, self.my),
            ),
        )
    }
}

/// Variation A — "Balanced Instrument": a lattice-snapped composition that
/// keeps the CPU dial square, Memory/Network in their dotflow sweet spots, the
/// process ledger tall, and the disk band wide enough for its Voronoi + list.
fn variation_a(w: f32, h: f32) -> Vec<(Panel, egui::Rect)> {
    let nx = layout::total_cells(w);
    let ny = layout::total_cells(h);
    let lat = Lat::new(w, h);
    let mut out: Vec<(Panel, egui::Rect)> = Vec::new();
    if h > w {
        // Portrait: CPU + probe bay on top, ledger right, matrix/flow left.
        let left_w = 10usize.min(nx.saturating_sub(7));
        let disk_y = ny.saturating_sub(3);
        let mid_bot = disk_y.saturating_sub(1);
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(7, 0, nx, 6)));
        out.push((Panel::Memory, lat.rect(0, 7, left_w, 13)));
        out.push((Panel::Network, lat.rect(0, 14, left_w, mid_bot)));
        out.push((Panel::Processes, lat.rect(left_w + 1, 7, nx, mid_bot)));
        out.push((Panel::Disk, lat.rect(0, disk_y, nx, ny)));
    } else if w > h * 3.0 {
        // Ultra-wide: one instrument row over a full-width disk band.
        let top_h = ny.saturating_sub(4);
        let disk_y = top_h + 1;
        out.push((Panel::Cpu, lat.rect(0, 0, 7, top_h)));
        let mut x = 8usize;
        out.push((Panel::Memory, lat.rect(x, 0, x + 10, top_h)));
        x += 11;
        out.push((Panel::Network, lat.rect(x, 0, x + 11, top_h)));
        x += 12;
        out.push((Panel::PingWeb, lat.rect(x, 0, x + 6, top_h)));
        x += 7;
        out.push((Panel::Processes, lat.rect(x, 0, nx, top_h)));
        out.push((Panel::Disk, lat.rect(0, disk_y, nx, ny)));
    } else {
        // Standard landscape: C4-style three columns over a bottom band.
        let disk_rows = 7usize.min(3usize.max((ny + 2) / 6));
        let rows_top = ny.saturating_sub(disk_rows + 1);
        let center_x = 7usize;
        let center_w = nx.saturating_sub(14);
        let right_x = nx.saturating_sub(6);
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::Memory, lat.rect(center_x, 0, center_x + center_w, 6)));
        out.push((
            Panel::Network,
            lat.rect(center_x, 7, center_x + center_w, rows_top),
        ));
        let ping_rows = rows_top.saturating_sub(7).min(6);
        if ping_rows >= 3 {
            out.push((Panel::PingWeb, lat.rect(0, 7, 6, 7 + ping_rows)));
        }
        out.push((Panel::Processes, lat.rect(right_x, 0, nx, rows_top)));
        out.push((Panel::Disk, lat.rect(0, rows_top + 1, nx, ny)));
    }
    out
}

/// Variation B — "Ledger & Storage Hero": the process ledger claims the prime
/// width/height of every canvas, the disk band gets ≥360px of chart room on
/// the tall/1440p/4K canvases, the CPU dial stays a crisp 6–8c square, the
/// network stays bounded (≤8c tall, 56px Alt 2 legend), and Memory+Swap keeps
/// a clean horizontal band.
fn variation_b(w: f32, h: f32) -> Vec<(Panel, egui::Rect)> {
    let nx = layout::total_cells(w);
    let ny = layout::total_cells(h);
    let lat = Lat::new(w, h);
    let mut out: Vec<(Panel, egui::Rect)> = Vec::new();
    if h > w {
        // Portrait 900×1400 (17×27): instrument stack over a 5c ledger band
        // and a full-width 8c (400px) disk band — chart 360 + list ~449.
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(7, 0, nx, 6)));
        out.push((Panel::Memory, lat.rect(0, 7, nx, 10)));
        out.push((Panel::Network, lat.rect(0, 10, nx, 13)));
        out.push((Panel::Processes, lat.rect(0, 13, nx, 18)));
        out.push((Panel::Disk, lat.rect(0, 19, nx, ny)));
    } else if w > h * 3.0 {
        // Ultra-wide 2400×600 (47×11): one 6c instrument row over a full-width
        // 4c disk band (chart gate 140px met; the 4:1 canvas is outside the
        // ≥360px disk mandate).
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(7, 0, 13, 6)));
        out.push((Panel::Memory, lat.rect(14, 0, 24, 6)));
        out.push((Panel::Network, lat.rect(25, 0, 36, 6)));
        out.push((Panel::Processes, lat.rect(37, 0, nx, 6)));
        out.push((Panel::Disk, lat.rect(0, 7, nx, ny)));
    } else if ny >= 40 {
        // 4K 3840×2160 (75×42): one 8c instrument band over a full-width
        // ledger hero — the only hole-free fill for 42 lattice rows (a bounded
        // network cannot absorb the slack, the memory band stays horizontal).
        out.push((Panel::Cpu, lat.rect(0, 0, 8, 8)));
        out.push((Panel::PingWeb, lat.rect(9, 0, 17, 8)));
        out.push((Panel::Memory, lat.rect(18, 0, 30, 8)));
        out.push((Panel::Network, lat.rect(31, 0, 47, 8)));
        out.push((Panel::Disk, lat.rect(48, 0, nx, 8)));
        out.push((Panel::Processes, lat.rect(0, 9, nx, ny)));
    } else if ny >= 25 {
        // 21:9 3440×1440 (67×27): 7c dial, 8c-capped network, a 44×18
        // (2200×900) ledger hero and a full-width 8c (400px) disk band.
        out.push((Panel::Cpu, lat.rect(0, 0, 7, 7)));
        out.push((Panel::PingWeb, lat.rect(0, 8, 7, 16)));
        out.push((Panel::Memory, lat.rect(8, 0, 22, 7)));
        out.push((Panel::Network, lat.rect(8, 8, 22, 16)));
        out.push((Panel::Processes, lat.rect(23, 0, nx, 18)));
        out.push((Panel::Disk, lat.rect(0, 19, nx, ny)));
    } else if ny >= 19 {
        // 16:9 1920×1080 (37×20): an 18×11 (900×550) ledger hero with extra
        // name headroom and a full-width 8c (400px) disk band.
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(0, 7, 6, 10)));
        out.push((Panel::Memory, lat.rect(7, 0, 18, 6)));
        out.push((Panel::Network, lat.rect(7, 7, 18, 11)));
        out.push((Panel::Processes, lat.rect(19, 0, nx, 11)));
        out.push((Panel::Disk, lat.rect(0, 12, nx, ny)));
    } else {
        // 16:10 1440×900 (27×17): an 8×10 (400×500) ledger hero on the right
        // and a full-width 6c (300px) disk band (chart 300 + list ~1009).
        // The network needs ≥12c (600px): the Alt 2 legend bar's PEAK group
        // collides with the right-anchored UP/DN badges below ~530px.
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(0, 7, 6, 10)));
        out.push((Panel::Memory, lat.rect(7, 0, 16, 6)));
        out.push((Panel::Network, lat.rect(7, 7, 19, 11)));
        out.push((Panel::Processes, lat.rect(19, 0, nx, 10)));
        out.push((Panel::Disk, lat.rect(0, 11, nx, ny)));
    }
    out
}

/// Variation C — "GPU-Included Complete HUD": Variation B plus the real GPU
/// strip (mock 8 GiB @ 64.5%) in a collapsible slot — Opt C (2c strip above
/// PROCESS) on standard landscapes, a compact strip in portrait, a row-slot
/// column on the 4:1 canvas. Drop the Gpu rects to collapse back to B.
fn variation_c(w: f32, h: f32) -> Vec<(Panel, egui::Rect)> {
    let nx = layout::total_cells(w);
    let ny = layout::total_cells(h);
    let lat = Lat::new(w, h);
    let mut out: Vec<(Panel, egui::Rect)> = Vec::new();
    if h > w {
        // Portrait 900×1400 (17×27): compact 2c (100px, 83 bars) strip between
        // Network and the ledger; ledger keeps 4c, Disk 6c (300px, gate met).
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(7, 0, nx, 6)));
        out.push((Panel::Memory, lat.rect(0, 7, nx, 10)));
        out.push((Panel::Network, lat.rect(0, 10, nx, 13)));
        out.push((Panel::Gpu, lat.rect(0, 13, nx, 15)));
        out.push((Panel::Processes, lat.rect(0, 16, nx, 20)));
        out.push((Panel::Disk, lat.rect(0, 21, nx, ny)));
    } else if w > h * 3.0 {
        // Ultra-wide 2400×600 (47×11): 5c (250px → 21 bars) row-slot column
        // between Memory and Network; the ledger keeps 7c (350px) and the disk
        // band stays B's 4c (200px).
        out.push((Panel::Cpu, lat.rect(0, 0, 6, 6)));
        out.push((Panel::PingWeb, lat.rect(7, 0, 13, 6)));
        out.push((Panel::Memory, lat.rect(14, 0, 21, 6)));
        out.push((Panel::Gpu, lat.rect(22, 0, 27, 6)));
        out.push((Panel::Network, lat.rect(28, 0, 39, 6)));
        out.push((Panel::Processes, lat.rect(40, 0, nx, 6)));
        out.push((Panel::Disk, lat.rect(0, 7, nx, ny)));
    } else {
        // Standard landscape: B's composition, then Opt C — the top 2 cells of
        // the ledger column become the GPU strip (4K: a full-width 373-bar
        // strip over the ledger hero); the variable ledger absorbs the cells.
        let step = 2.0 * layout::LATTICE;
        for (panel, r) in variation_b(w, h) {
            if panel != Panel::Processes {
                out.push((panel, r));
                continue;
            }
            let shift = egui::vec2(0.0, step);
            let bottom = egui::Rect::from_min_max(r.min + shift, r.max);
            let gpu = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.min.y + step));
            out.push((Panel::Gpu, gpu));
            out.push((Panel::Processes, bottom));
        }
    }
    out
}

/// Preview app: owns the widget state + mock telemetry and paints the
/// variation rects. Mirrors the production direct-mode sampling cadence.
struct PreviewApp {
    var: char,
    provider: MockTelemetryProvider,
    config: Config,
    cpu_history: widgets::cpu::CpuHistory,
    cpu_anims: widgets::cpu::CpuAnims,
    anim_clock_ms: u64,
    now_ms: u64,
    memory_cell_meshes: widgets::memory::CellMeshCache,
    network: widgets::network::NetworkState,
    net_status: widgets::net_status::NetStatusState,
    ping_probe: MockPingProbe,
    web_probe: MockHttpProbe,
    ping_cadence: ott_ui::app::UpdateCadence,
    web_cadence: ott_ui::app::UpdateCadence,
    disk_blobs: widgets::disk_blobs::DiskBlobsState,
    // DF1: unique `(label, mount_point)` row-hover key.
    disk_hovered: Option<(String, String)>,
    gpu_snapshot: Option<ott_core::GpuSnapshot>,
    partitions: Vec<ott_core::PartitionInfo>,
    groups: Vec<ott_core::ProcessGroup>,
    sort: ott_core::ProcessSort,
    snapshot: ott_core::SystemSnapshot,
}

impl PreviewApp {
    fn new(cc: &eframe::CreationContext<'_>, var: char) -> Self {
        theme::install(cc);
        let config = Config::default();
        Self {
            var,
            provider: MockTelemetryProvider::preseeded(),
            config,
            cpu_history: widgets::cpu::CpuHistory::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES),
            cpu_anims: widgets::cpu::CpuAnims::with_capacity(ott_core::DEFAULT_HISTORY_SAMPLES),
            anim_clock_ms: 0,
            now_ms: 0,
            memory_cell_meshes: widgets::memory::CellMeshCache::default(),
            network: widgets::network::NetworkState::new(Duration::from_secs(2)),
            net_status: widgets::net_status::NetStatusState::new(),
            ping_probe: MockPingProbe::new(),
            web_probe: MockHttpProbe::new(),
            ping_cadence: ott_ui::app::UpdateCadence::new(Duration::from_millis(2_500)),
            web_cadence: ott_ui::app::UpdateCadence::new(Duration::from_millis(10_000)),
            disk_blobs: widgets::disk_blobs::DiskBlobsState::default(),
            disk_hovered: None,
            gpu_snapshot: None,
            partitions: Vec::new(),
            groups: Vec::new(),
            sort: ott_core::ProcessSort::default(),
            snapshot: ott_core::SystemSnapshot::zeroed(),
        }
    }

    /// Advance one deterministic frame (mirrors production direct mode).
    fn advance(&mut self) {
        let now = self.anim_clock_ms;
        self.snapshot = self.provider.sample();
        self.groups = self.provider.sample_processes();
        if let Some(net) = self.provider.sample_network() {
            self.network.push(&net, now);
        }
        self.partitions = self.provider.sample_disks();
        let slot = self.cpu_history.next_slot();
        self.cpu_history
            .push(self.snapshot.cpu.overall, self.snapshot.cpu.temp);
        self.cpu_anims.on_push(slot, &self.snapshot.cpu, now);
        self.anim_clock_ms = now + HEADLESS_TICK_MS;
        self.now_ms = now;
        if self.ping_cadence.due(now) {
            let r = self.ping_probe.ping(&self.config.ping_target);
            self.net_status.push_ping(&r, now);
        }
        if self.web_cadence.due(now) {
            let r = self.web_probe.check(&self.config.web_target);
            self.net_status.push_web(&r, now);
        }
        // The GPU widget has no animation state — production pins the last
        // sample between polls. Take the mock card's frame-0 snapshot once
        // (8 GiB @ 64.5%, the documented white/gray bar mix) and hold it.
        if self.gpu_snapshot.is_none() {
            self.gpu_snapshot = self.provider.sample_gpu();
        }
    }
}

impl eframe::App for PreviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let screen = ui.max_rect();
        widgets::dot_grid::paint(ui, screen);
        self.advance();
        let rects = match self.var {
            'b' => variation_b(screen.size().x, screen.size().y),
            'c' => variation_c(screen.size().x, screen.size().y),
            _ => variation_a(screen.size().x, screen.size().y),
        };
        paint_framing(
            ui,
            &rects,
            &self.snapshot.memory,
            &self.partitions,
            self.groups.len(),
        );
        paint_widgets(ui, &rects, self);
    }
}

/// R2 framing grammar: brackets on the hero instruments, tag rules on the
/// grid/ledger panels (mirrors `app/panels.rs`).
fn paint_framing(
    ui: &mut egui::Ui,
    rects: &[(Panel, egui::Rect)],
    mem: &ott_core::MemorySnapshot,
    partitions: &[ott_core::PartitionInfo],
    n_processes: usize,
) {
    let painter = ui.painter();
    for (panel, r) in rects {
        match panel {
            Panel::Cpu | Panel::PingWeb => widgets::framing::paint_corner_brackets(painter, *r),
            Panel::Memory => {
                let content = widgets::memory::content_rect(*r);
                let tag = egui::Rect::from_min_max(
                    egui::pos2(content.min.x, content.min.y + 6.0),
                    content.max,
                );
                let stat = format::format_binary_bytes(mem.active)
                    + " / "
                    + &format::format_binary_bytes(mem.total);
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, tag, "MEMORY", &stat);
            }
            Panel::Processes => {
                let stat = format!("{n_processes} PROCESSES");
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, *r, "PROCESS", &stat);
            }
            Panel::Network => {
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, *r, "NETWORK", "");
            }
            Panel::Disk => {
                let (used, cap) = partitions
                    .iter()
                    .fold((0u64, 0u64), |(u, c), p| (u + p.usage, c + p.capacity));
                let stat =
                    format::format_disk_bytes(used) + " / " + &format::format_disk_bytes(cap);
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, *r, "DISK", &stat);
            }
            Panel::Gpu | Panel::Battery | Panel::GlobalNet => {}
        }
    }
}

/// Dispatch every panel to its real painter at the explicit rect.
fn paint_widgets(ui: &mut egui::Ui, rects: &[(Panel, egui::Rect)], app: &mut PreviewApp) {
    for (panel, r) in rects {
        let painter = ui.painter_at(*r);
        match panel {
            Panel::Cpu => widgets::cpu::paint(widgets::cpu::CpuPaint {
                ctx: ui.ctx(),
                painter: &painter,
                rect: *r,
                snapshot: &app.snapshot.cpu,
                history: &app.cpu_history,
                anims: &app.cpu_anims,
                now_ms: app.now_ms,
            }),
            Panel::Memory => widgets::memory::paint(
                ui.ctx(),
                &painter,
                *r,
                &app.snapshot.memory,
                &mut app.memory_cell_meshes,
            ),
            Panel::Network => widgets::network::paint(ui.ctx(), &painter, *r, &mut app.network),
            Panel::PingWeb => {
                widgets::net_status::paint(ui.ctx(), &painter, *r, &mut app.net_status, app.now_ms)
            }
            Panel::Processes => {
                let mut child = egui::Ui::new(
                    ui.ctx().clone(),
                    egui::Id::unique("processes_panel"),
                    egui::UiBuilder::new().max_rect(*r),
                );
                widgets::processes::paint(
                    &mut child,
                    &app.groups,
                    app.snapshot.memory.total,
                    &mut app.sort,
                );
            }
            Panel::Disk => {
                let (blobs, hov) = (&mut app.disk_blobs, &mut app.disk_hovered);
                // No modal overlay in the preview harness — always interactive.
                widgets::disk_blobs::paint_display(ui, *r, blobs, &app.partitions, hov, true);
            }
            Panel::Gpu => widgets::gpu::paint(ui.ctx(), &painter, *r, app.gpu_snapshot.as_ref()),
            Panel::Battery => {}   // BA5: never placed in preview runs.
            Panel::GlobalNet => {} // GN6: never placed in preview runs.
        }
    }
}

/// Parses the `--var <a|b|c>` CLI flag (defaults to `a`).
fn variant_arg() -> char {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(v) = arg.strip_prefix("--var=") {
            return v.chars().next().unwrap_or('a');
        }
        if arg == "--var" {
            if let Some(v) = args.next() {
                return v.chars().next().unwrap_or('a');
            }
        }
    }
    'a'
}

fn main() {
    let var = variant_arg();
    let prefix = format!("var_{var}");
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../research/real_shape_renders")
        .join(&prefix);
    std::fs::create_dir_all(&out_dir).expect("create output dir");
    for ([w, h], name) in VIEWPORTS {
        let mut harness = Harness::builder()
            .wgpu()
            .with_size(egui::Vec2::new(w as f32, h as f32))
            .with_pixels_per_point(1.0)
            .build_eframe(|cc| PreviewApp::new(cc, var));
        for _ in 0..RENDER_FRAMES {
            harness.step();
        }
        let rendered = harness.render().expect("wgpu render failed");
        let img: image::RgbImage = rendered.convert();
        let file = format!("{prefix}_{name}.png");
        image::save_buffer(
            out_dir.join(&file),
            img.as_raw(),
            img.width(),
            img.height(),
            image::ColorType::Rgb8,
        )
        .expect("save PNG");
        drop(harness);
        println!("rendered {file} ({}x{})", img.width(), img.height());
    }
}
