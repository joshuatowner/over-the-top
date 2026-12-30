//! Headless `panel_min_size(Panel)` audit renders for the
//! `min-size-visual-audit` loop (V1).
//!
//! Paints the **actual** `ott-ui` widget painters (no wireframes) — each at
//! the exact rect of its own [`layout::panel_min_size`] floor — fed by the
//! deterministic [`MockTelemetryProvider::preseeded`] stream, and saves:
//!
//! * one 1:1 PNG per panel (`min_cpu.png`, `min_memory.png`, …) whose pixel
//!   dimensions **are** the panel's `panel_min_size` rect (`pixels_per_point`
//!   1.0, canvas == floor rect), and
//! * `min_size_sheet_2x_after.png`: a labeled contact sheet showing all 7
//!   widgets at 2× nearest zoom inside `#4D4D4D` floor bounding boxes, so
//!   nothing blends into the `#242424` canvas. (V3: the sheet is the
//!   *after* copy — the pre-raise sheet is kept as `min_size_sheet_2x.png`.)
//!
//! The production dashboard is **not** touched: the example owns its harness
//! (one per panel) and mirrors the production single-panel framing + widget
//! dispatch of `app/panels.rs` (`paint_panel_framing` + `paint_panels`).
//!
//! Isolation note: the R2 top tag rule lets its glyphs ride half above the
//! rect top (they live in the production gutter); on an isolated floor-sized
//! canvas that overhang clips at the canvas edge. The `#4D4D4D` sheet boxes
//! mark exactly where the floor rect cuts the chrome.
//!
//! Usage: `cargo run -p ott-ui --example min_size_audit`
//! Output: `refactor/research/min_size_audit/`.

use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use ott_core::{
    Config, HttpProbe, MockHttpProbe, MockPingProbe, MockTelemetryProvider, PingProbe,
    TelemetryProvider,
};
use ott_ui::anim::HEADLESS_TICK_MS;
use ott_ui::layout::{self, Panel};
use ott_ui::{format, theme, widgets};

/// Frames stepped before the final render — the same deterministic warm-up
/// as `layout_preview.rs`: the pre-seeded run fills the CPU history ring and
/// stepping past it keeps the network dotflow columns dense.
const RENDER_FRAMES: usize = 520;

/// The seven audited panels: `(panel, output file stem, sheet label)`.
const PANELS: [(Panel, &str, &str); 7] = [
    (Panel::Cpu, "min_cpu", "CPU"),
    (Panel::Memory, "min_memory", "MEMORY"),
    (Panel::Network, "min_network", "NETWORK"),
    (Panel::PingWeb, "min_ping_web", "PING/WEB"),
    (Panel::Processes, "min_processes", "PROCESSES"),
    (Panel::Disk, "min_disk", "DISK"),
    (Panel::Gpu, "min_gpu", "GPU"),
];

/// Audit app: owns the widget state + mock telemetry and paints ONE panel at
/// the full canvas (the canvas is built at the panel's exact floor size).
struct AuditApp {
    panel: Panel,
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

impl AuditApp {
    fn new(cc: &eframe::CreationContext<'_>, panel: Panel) -> Self {
        theme::install(cc);
        Self {
            panel,
            provider: MockTelemetryProvider::preseeded(),
            config: Config::default(),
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
        // sample between polls; take the mock card's frame-0 snapshot once.
        if self.gpu_snapshot.is_none() {
            self.gpu_snapshot = self.provider.sample_gpu();
        }
    }

    /// R2 framing grammar for the single audited panel (mirrors
    /// `app/panels.rs::paint_panel_framing`; no framed siblings in isolation,
    /// so the hero brackets keep all four corners).
    fn paint_framing(&self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter();
        match self.panel {
            Panel::Cpu | Panel::PingWeb => {
                widgets::framing::paint_corner_brackets(painter, rect);
            }
            Panel::Memory => {
                let mem = &self.snapshot.memory;
                let stat = format::format_binary_bytes(mem.active)
                    + " / "
                    + &format::format_binary_bytes(mem.total);
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, rect, "MEMORY", &stat);
            }
            Panel::Processes => {
                let stat = format!("{} PROCESSES", self.groups.len());
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, rect, "PROCESS", &stat);
            }
            Panel::Network => {
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, rect, "NETWORK", "");
            }
            Panel::Disk => {
                let (used, cap) = self
                    .partitions
                    .iter()
                    .fold((0u64, 0u64), |(u, c), p| (u + p.usage, c + p.capacity));
                let stat =
                    format::format_disk_bytes(used) + " / " + &format::format_disk_bytes(cap);
                widgets::framing::paint_top_tag_rule(ui.ctx(), painter, rect, "DISK", &stat);
            }
            Panel::Gpu => {
                // B4: the GPU tag rides the shared top rule only once the
                // first VRAM sample exists (production no-header state).
                if let Some(gpu) = self.gpu_snapshot.as_ref() {
                    let stat = format::format_binary_bytes(gpu.vram_used_bytes)
                        + " / "
                        + &format::format_binary_bytes(gpu.vram_total_bytes);
                    widgets::framing::paint_top_tag_rule(ui.ctx(), painter, rect, "GPU", &stat);
                }
            }
            Panel::Battery => {
                // BA5: the battery card carries its own identity strip — the
                // shared tag-rule chrome stays off (audit runs never place it).
            }
            Panel::GlobalNet => {
                // GN6: the embedded lens carries its own `GLOBAL NET`
                // identity band — the shared tag-rule chrome stays off
                // (audit runs never place it).
            }
        }
    }

    /// Dispatch the audited panel to its real painter at the full canvas
    /// (mirrors `app/panels.rs::paint_panels`).
    fn paint_widget(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);
        match self.panel {
            Panel::Cpu => widgets::cpu::paint(widgets::cpu::CpuPaint {
                ctx: ui.ctx(),
                painter: &painter,
                rect,
                snapshot: &self.snapshot.cpu,
                history: &self.cpu_history,
                anims: &self.cpu_anims,
                now_ms: self.now_ms,
            }),
            Panel::Memory => widgets::memory::paint(
                ui.ctx(),
                &painter,
                rect,
                &self.snapshot.memory,
                &mut self.memory_cell_meshes,
            ),
            Panel::Network => widgets::network::paint(ui.ctx(), &painter, rect, &mut self.network),
            Panel::PingWeb => widgets::net_status::paint(
                ui.ctx(),
                &painter,
                rect,
                &mut self.net_status,
                self.now_ms,
            ),
            Panel::Processes => {
                let mut child = egui::Ui::new(
                    ui.ctx().clone(),
                    egui::Id::unique("processes_panel"),
                    egui::UiBuilder::new().max_rect(rect),
                );
                widgets::processes::paint(
                    &mut child,
                    &self.groups,
                    self.snapshot.memory.total,
                    &mut self.sort,
                );
            }
            Panel::Disk => {
                self.disk_hovered = None;
                // No modal overlay in the audit harness — always interactive.
                widgets::disk_blobs::paint_display(
                    ui,
                    rect,
                    &mut self.disk_blobs,
                    &self.partitions,
                    &mut self.disk_hovered,
                    true,
                );
            }
            Panel::Gpu => widgets::gpu::paint(ui.ctx(), &painter, rect, self.gpu_snapshot.as_ref()),
            // BA5: never placed in audit runs (default layout options).
            Panel::Battery => {}
            // GN6: never placed in audit runs (default layout options).
            Panel::GlobalNet => {}
        }
    }
}

impl eframe::App for AuditApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let screen = ui.max_rect();
        widgets::dot_grid::paint(ui, screen);
        self.advance();
        self.paint_framing(ui);
        self.paint_widget(ui);
    }
}

/// One rendered 1:1 panel kept in memory for the contact sheet.
#[derive(Clone)]
struct SheetCell {
    label: &'static str,
    /// The panel's exact `panel_min_size` floor (1:1 pixels).
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

// ── Contact sheet geometry ────────────────────────────────────────────────
/// Outer margin around the sheet content.
const SHEET_MARGIN: f32 = 24.0;
/// Gap between packed cells.
const SHEET_GAP: f32 = 24.0;
/// Label row height above each cell image (name line + dims line).
const SHEET_LABEL_H: f32 = 32.0;
/// Title row height at the sheet top.
const SHEET_TITLE_H: f32 = 36.0;
/// Maximum row width the greedy flow packer may fill.
const SHEET_MAX_ROW_W: f32 = 1560.0;
/// Zoom factor applied to every 1:1 render on the sheet.
const SHEET_ZOOM: f32 = 2.0;

/// Greedy left-to-right flow packer: cells fill rows until the next cell
/// would exceed `max_row_w`, then wrap to a new row. Returns each cell's
/// top-left offset within the content box and the content size.
fn flow_pack(sizes: &[(u32, u32)], max_row_w: f32) -> (Vec<(f32, f32)>, (f32, f32)) {
    let mut pos = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut row_h, mut row_end): (f32, f32, f32, f32) = (0.0, 0.0, 0.0, 0.0);
    for (i, &(w, h)) in sizes.iter().enumerate() {
        let (w, h) = (w as f32, h as f32 + SHEET_LABEL_H);
        if i > 0 && x + w > max_row_w {
            // Seal the finished row's width before wrapping — the content
            // width is the widest row, not the last one.
            row_end = row_end.max(x - SHEET_GAP);
            x = 0.0;
            y += row_h + SHEET_GAP;
            row_h = 0.0;
        }
        pos.push((x, y));
        x += w + SHEET_GAP;
        row_h = row_h.max(h);
    }
    row_end = row_end.max(x - SHEET_GAP);
    (pos, (row_end, y + row_h))
}

/// Sheet app: paints the `#242424` canvas, the 2× nearest-zoom panel images
/// inside `#4D4D4D` floor boxes, and their `W×H` labels.
struct SheetApp {
    cells: Vec<SheetCell>,
    tex: Vec<egui::TextureHandle>,
}

impl eframe::App for SheetApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let screen = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, theme::BG);
        painter.text(
            egui::pos2(SHEET_MARGIN, SHEET_MARGIN),
            egui::Align2::LEFT_TOP,
            "panel_min_size AUDIT (V3 floors) - every widget at its exact floor, 2x nearest zoom, #4D4D4D box = floor rect",
            theme::exo_bold(theme::LABEL_SIZE),
            theme::PRIMARY,
        );
        if self.tex.is_empty() {
            self.tex = self
                .cells
                .iter()
                .map(|c| {
                    ui.ctx().load_texture(
                        c.label,
                        egui::ColorImage::from_rgba_unmultiplied(
                            [c.w as usize, c.h as usize],
                            &c.rgba,
                        ),
                        egui::TextureOptions::NEAREST,
                    )
                })
                .collect();
        }
        let sizes: Vec<(u32, u32)> = self
            .cells
            .iter()
            .map(|c| {
                (
                    (c.w as f32 * SHEET_ZOOM) as u32,
                    (c.h as f32 * SHEET_ZOOM) as u32,
                )
            })
            .collect();
        let (pos, _) = flow_pack(&sizes, SHEET_MAX_ROW_W);
        for (i, cell) in self.cells.iter().enumerate() {
            let x = SHEET_MARGIN + pos[i].0;
            let y = SHEET_MARGIN + SHEET_TITLE_H + pos[i].1;
            // Two-line label (name over `WxH`) so even the 60px-wide GPU
            // cell keeps its label inside its own column — single-line
            // labels wider than a cell would collide with the neighbour.
            painter.text(
                egui::pos2(x, y),
                egui::Align2::LEFT_TOP,
                cell.label,
                theme::exo_bold(theme::LABEL_SIZE),
                theme::PRIMARY,
            );
            painter.text(
                egui::pos2(x, y + 16.0),
                egui::Align2::LEFT_TOP,
                format!("{}x{} min", cell.w, cell.h),
                theme::exo(theme::LABEL_SIZE),
                theme::INK_SUB,
            );
            let dst = egui::Rect::from_min_size(
                egui::pos2(x, y + SHEET_LABEL_H),
                egui::vec2(cell.w as f32 * SHEET_ZOOM, cell.h as f32 * SHEET_ZOOM),
            );
            painter.image(
                self.tex[i].id(),
                dst,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            painter.rect_stroke(
                dst,
                0.0,
                egui::Stroke::new(2.0, theme::GUIDE_PRIMARY),
                egui::StrokeKind::Middle,
            );
        }
    }
}

fn main() {
    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/min_size_audit");
    std::fs::create_dir_all(&out_dir).expect("create output dir");
    let mut cells: Vec<SheetCell> = Vec::new();
    for (panel, stem, label) in PANELS {
        let min = layout::panel_min_size(panel);
        // Panic isolation: a painter that dies at its own floor is a finding
        // for the audit, not a reason to lose the remaining panels + sheet.
        let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut harness = Harness::builder()
                .wgpu()
                .with_size(egui::vec2(min.x, min.y))
                .with_pixels_per_point(1.0)
                .build_eframe(|cc| AuditApp::new(cc, panel));
            for _ in 0..RENDER_FRAMES {
                harness.step();
            }
            let img = harness.render().expect("wgpu render failed");
            drop(harness);
            img
        }));
        let img = match rendered {
            Ok(img) => img,
            Err(_) => {
                eprintln!("PANIC: {label} painter failed at its {stem} floor - panel omitted");
                continue;
            }
        };
        assert_eq!(
            (img.width(), img.height()),
            (min.x as u32, min.y as u32),
            "{stem}: rendered size must equal the exact panel_min_size rect"
        );
        let path = out_dir.join(format!("{stem}.png"));
        img.save(&path).expect("save PNG");
        println!("rendered {stem}.png ({}x{})", img.width(), img.height());
        cells.push(SheetCell {
            label,
            w: min.x as u32,
            h: min.y as u32,
            rgba: img.into_raw(),
        });
    }
    let sizes: Vec<(u32, u32)> = cells
        .iter()
        .map(|c| {
            (
                (c.w as f32 * SHEET_ZOOM) as u32,
                (c.h as f32 * SHEET_ZOOM) as u32,
            )
        })
        .collect();
    let (_, content) = flow_pack(&sizes, SHEET_MAX_ROW_W);
    let sheet_w = (content.0 + 2.0 * SHEET_MARGIN).ceil() as u32;
    let sheet_h = (content.1 + SHEET_TITLE_H + 2.0 * SHEET_MARGIN).ceil() as u32;
    let mut harness = Harness::builder()
        .wgpu()
        .with_size(egui::vec2(sheet_w as f32, sheet_h as f32))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| {
            theme::install(cc);
            SheetApp {
                cells: cells.clone(),
                tex: Vec::new(),
            }
        });
    harness.step();
    harness.step();
    let img = harness.render().expect("wgpu render failed");
    img.save(out_dir.join("min_size_sheet_2x_after.png"))
        .expect("save sheet PNG");
    println!(
        "rendered min_size_sheet_2x_after.png ({}x{}), {} panel(s)",
        img.width(),
        img.height(),
        cells.len()
    );
}
