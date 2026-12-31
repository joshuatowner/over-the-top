//! FU4 file-usage target group split out of `main` for the workspace line
//! budget (pure code motion: the File Usage frame targets).
use eframe::egui;
use egui_kittest::Harness;

use super::PreviewApp;

/// FU4 target: the File Usage frame over the E12 §9 mock contract tree —
/// the chrome band (stats / breadcrumb / ledger) with the FU5 viz body
/// still reserved; one deterministic frame.
pub(super) fn build_file_usage_completed(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::FileUsage(Box::new(
        ott_ui::widgets::file_usage::FileUsageState::mock_completed(),
    ))
}

/// FU5 target: the same sheet in `[TREEMAP]` mode — the squarified
/// depth-2 tiling sanity shot (FU6 exports the verification pair).
pub(super) fn build_file_usage_treemap(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::file_usage::FileUsageState::mock_completed();
    state.select_mode(Some(ott_ui::widgets::file_usage::VizMode::Treemap.index()));
    PreviewApp::FileUsage(Box::new(state))
}

/// FU4 target: the indeterminate `SCANNING` treatment — six arena rows
/// landed plus a live progress tick (no percentage anywhere, E14 §3).
pub(super) fn build_file_usage_scanning(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::file_usage::FileUsageState::new("~");
    state.set_volume("512 GB");
    let tree = ott_core::mock_file_usage_tree();
    for (idx, node) in tree.nodes.iter().enumerate().take(6) {
        state.apply(&ott_core::ScanEvent::DirFinished(ott_core::DirFinished {
            idx: idx as u32,
            node: node.clone(),
        }));
    }
    state.apply(&ott_core::ScanEvent::Progress(ott_core::Progress {
        dirs_done: 312,
        files_done: 41_982,
        bytes_seen: 21_400_000_000,
        dirs_per_sec: 132,
    }));
    PreviewApp::FileUsage(Box::new(state))
}

/// The File Usage sheet through the real `detail_shell` chrome (full
/// viewport = the r2 sheet's full-bleed 1120×720 geometry).
pub(super) fn paint_file_usage(
    ui: &mut egui::Ui,
    state: &mut ott_ui::widgets::file_usage::FileUsageState,
) {
    paint_with_mode(ui, state, ott_core::DetailWindowMode::InlineFull);
}

/// FU5 target: the same sheet on the inline-modal surface — the expand
/// button's home. [`run_file_usage_expanded`] clicks it so the shell fills
/// the display area (the `expanded_modal.png` mock state).
pub(super) fn paint_file_usage_modal(
    ui: &mut egui::Ui,
    state: &mut ott_ui::widgets::file_usage::FileUsageState,
) {
    paint_with_mode(ui, state, ott_core::DetailWindowMode::InlineModal);
}

/// The shared sheet painter: one `detail_shell` surface at the r2 sheet's
/// 1120×720 panel geometry, `mode` picking full-bleed vs. the inline modal.
fn paint_with_mode(
    ui: &mut egui::Ui,
    state: &mut ott_ui::widgets::file_usage::FileUsageState,
    mode: ott_core::DetailWindowMode,
) {
    let spec = ott_ui::widgets::detail_shell::ShellSpec {
        mode,
        title: ott_ui::widgets::file_usage::TITLE,
        meta: "",
        panel_size: egui::Vec2::new(1120.0, 720.0),
        id: "file_usage",
    };
    let depths = ott_ui::widgets::file_usage::viz::VizDepths {
        sunburst: ott_core::DEFAULT_SUNBURST_DEPTH,
        treemap: ott_core::DEFAULT_TREEMAP_DEPTH,
    };
    let _ = ott_ui::widgets::detail_shell::show_detail_shell(
        ui,
        ui.max_rect(),
        &spec,
        &mut |ui, rect| ott_ui::widgets::file_usage::render(ui, rect, state, depths),
    );
}

/// FU5 target: the modal surface with the header expand button clicked
/// through — the shell fills the display area from the next frame (the
/// `expanded_modal.png` state at 1440×900).
pub(super) fn run_file_usage_expanded(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1440.0, 900.0));
    let geo = ott_ui::widgets::detail_shell::shell_geometry(
        ott_ui::widgets::detail_shell::ResolvedMode::InlineModal,
        screen,
        egui::Vec2::new(1120.0, 720.0),
        false,
    );
    let pos = geo.expand.center();
    harness.hover_at(pos);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
    // Park the pointer off-canvas: the deliverable stays cursor-free.
    harness.hover_at(egui::pos2(2000.0, 2000.0));
    harness.step();
}

/// FU4 target: the treemap over the `treemap.png` mock dataset — the
/// depth-2 nested containers (header strips + squarified children) at the
/// mock's canvas.
pub(super) fn build_file_usage_treemap_deep(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = deep_sunburst_state();
    state.select_mode(Some(ott_ui::widgets::file_usage::VizMode::Treemap.index()));
    PreviewApp::FileUsage(Box::new(state))
}

/// FU3 target: the Option A sunburst over a synthetic five-level tree —
/// the `sunburst_a.png` redesign dataset (`/data`, 12 ring-0 branches,
/// nested five deep under `videos`/`projects`): the depth-5 ring layout,
/// the muted branch hues and the wrapped legend at the mock's canvas.
pub(super) fn build_file_usage_sunburst_deep(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::FileUsage(Box::new(deep_sunburst_state()))
}

/// FU5 target: the sunburst_a dataset on the inline-modal surface — the
/// runner clicks the header expand, so the sheet lands in the mock's
/// expanded state (the stretched-pitch ledger filling the tall pane).
pub(super) fn build_file_usage_expanded(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::FileUsageModal(Box::new(deep_sunburst_state()))
}

/// One synthetic tree row: name, size in decimal-GB tenths, children.
struct DeepRow {
    name: &'static str,
    tenths: u64,
    kids: Vec<DeepRow>,
}

/// One tree row (the constructor for the nested literals below).
fn row(name: &'static str, tenths: u64, kids: Vec<DeepRow>) -> DeepRow {
    DeepRow { name, tenths, kids }
}

/// The `sunburst_a.png` dataset as nested rows (parent sizes = the child
/// sums, the area-honest contract). Split across builders for the
/// workspace 80-line function lint, like the §9 mock tree itself.
fn deep_rows() -> Vec<DeepRow> {
    let mut kids = deep_projects();
    kids.extend(deep_videos());
    kids.extend(deep_tail());
    vec![row("data", 1824, kids)]
}

/// The `projects` branch (five levels deep under `checkpoints`).
fn deep_projects() -> Vec<DeepRow> {
    vec![row(
        "projects",
        468,
        vec![
            row(
                "models",
                221,
                vec![
                    row(
                        "checkpoints",
                        138,
                        vec![row("llm-70b", 87, vec![]), row("vision-xl", 51, vec![])],
                    ),
                    row("embeddings", 83, vec![]),
                ],
            ),
            row(
                "datasets",
                159,
                vec![
                    row(
                        "corpus-a",
                        99,
                        vec![row("shards", 90, vec![]), row("manifest", 9, vec![])],
                    ),
                    row("corpus-b", 60, vec![]),
                ],
            ),
            row("over-the-top", 88, vec![]),
        ],
    )]
}

/// The `videos` branch (five levels deep under `q3`).
fn deep_videos() -> Vec<DeepRow> {
    vec![row(
        "videos",
        402,
        vec![
            row(
                "raw",
                265,
                vec![
                    row(
                        "2026",
                        166,
                        vec![
                            row(
                                "q3",
                                96,
                                vec![row("cam-a", 54, vec![]), row("cam-b", 42, vec![])],
                            ),
                            row("q4", 70, vec![]),
                        ],
                    ),
                    row("2025", 99, vec![]),
                ],
            ),
            row("exports", 137, vec![]),
        ],
    )]
}

/// The remaining ten ring-0 branches (the leaf-heavy tail).
fn deep_tail() -> Vec<DeepRow> {
    vec![
        row(
            ".cache",
            286,
            vec![
                row("pip", 109, vec![]),
                row("uv", 84, vec![]),
                row("thumbnails", 93, vec![]),
            ],
        ),
        row(
            "downloads",
            194,
            vec![row("iso", 126, vec![]), row("archives", 68, vec![])],
        ),
        row(
            "pictures",
            131,
            vec![row("2026", 86, vec![]), row("scans", 45, vec![])],
        ),
        row("backup", 104, vec![]),
        row("music", 71, vec![]),
        row("vm-images", 60, vec![]),
        row("src", 42, vec![]),
        row("misc", 28, vec![]),
        row("logs", 22, vec![]),
        row("tmp", 16, vec![]),
    ]
}

/// Emit the synthetic tree pre-order (parents first, the streaming-safe
/// order) into a completed `FileUsageState` over the `/data` mount.
fn deep_sunburst_state() -> ott_ui::widgets::file_usage::FileUsageState {
    let mut nodes: Vec<ott_core::FileNode> = Vec::new();
    emit_deep(&deep_rows(), u32::MAX, &mut nodes);
    // Self-inclusive subtree dir counts (the §9 contract grammar, reverse
    // pre-order settles children first) so the hub agrees with the band.
    for idx in (0..nodes.len()).rev() {
        let mut dirs = 1u64;
        for n in &nodes {
            if n.parent == idx as u32 {
                dirs += n.dir_count;
            }
        }
        nodes[idx].dir_count = dirs;
    }
    let summary = ott_core::ScanSummary {
        root: std::path::PathBuf::from("/data"),
        total_bytes: nodes[0].size_bytes,
        total_files: 0,
        total_dirs: nodes.len() as u64,
        skipped_dirs: 0,
        elapsed: std::time::Duration::from_millis(900),
        cancelled: false,
        capped: false,
        complete: true,
        top_files: vec![],
    };
    let mut state = ott_ui::widgets::file_usage::FileUsageState::from_arena(
        "/data",
        nodes,
        vec![],
        Some(summary),
        ott_ui::widgets::file_usage::ScanState::Completed,
    );
    // The mock's top band: /DATA 182.4 / 256.0 GiB (71 %).
    state.set_volume("256 GB");
    state.set_partition(182_400_000_000, 256_000_000_000);
    state
}

/// Recursive pre-order emit of the synthetic rows into the arena.
fn emit_deep(rows: &[DeepRow], parent: u32, nodes: &mut Vec<ott_core::FileNode>) {
    for r in rows {
        let idx = nodes.len() as u32;
        nodes.push(ott_core::FileNode {
            parent,
            name: r.name.to_owned(),
            size_bytes: r.tenths * 100_000_000,
            self_bytes: r.tenths * 100_000_000,
            file_count: 0,
            dir_count: 1,
            skipped: 0,
            flags: ott_core::NodeFlags::empty(),
            direct_files: Vec::new(),
            other_files_bytes: 0,
            other_files_count: 0,
        });
        emit_deep(&r.kids, idx, nodes);
    }
}

/// FU4 target: the frame is deterministic mock data — one frame, ready.
pub(super) fn run_file_usage(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}
