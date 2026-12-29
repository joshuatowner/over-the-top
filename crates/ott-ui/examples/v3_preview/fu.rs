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
    let spec = ott_ui::widgets::detail_shell::ShellSpec {
        mode: ott_core::DetailWindowMode::InlineFull,
        title: ott_ui::widgets::file_usage::TITLE,
        meta: "",
        panel_size: egui::Vec2::new(1120.0, 720.0),
        id: "file_usage",
    };
    let opener = ott_ui::widgets::file_usage::NoopReveal;
    let _ = ott_ui::widgets::detail_shell::show_detail_shell(
        ui,
        ui.max_rect(),
        &spec,
        &mut |ui, rect| ott_ui::widgets::file_usage::render(ui, rect, state, &opener),
    );
}

/// FU4 target: the frame is deterministic mock data — one frame, ready.
pub(super) fn run_file_usage(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}
