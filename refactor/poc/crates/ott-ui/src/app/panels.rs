//! Panel dispatch and the T35 process-detail modal overlay for
//! [`OverTheTopApp`] — split out of `mod.rs` to keep it under the file-size
//! gate.

use eframe::egui;

use super::OverTheTopApp;
use crate::{layout, widgets};

impl OverTheTopApp {
    /// Dispatches every layout panel to its widget (T21+ arms).
    pub(super) fn paint_panels(
        &mut self,
        ui: &mut egui::Ui,
        rects: &[(layout::Panel, egui::Rect)],
        snapshot: &ott_core::SystemSnapshot,
        now_ms: u64,
    ) {
        for (panel, rect) in rects {
            // Borderless floating widgets (§3.3): no frames, title bars, or
            // borders — each widget paints directly onto the dot-lattice
            // canvas within its exact lattice rect.
            let painter = ui.painter_at(*rect);
            match panel {
                layout::Panel::Cpu => {
                    widgets::cpu::paint(widgets::cpu::CpuPaint {
                        ctx: ui.ctx(),
                        painter: &painter,
                        rect: *rect,
                        snapshot: &snapshot.cpu,
                        history: &self.cpu_history,
                        anims: &self.cpu_anims,
                        now_ms,
                    });
                }
                layout::Panel::Memory => {
                    // T19: render the cadence-gated memory snapshot (refreshed
                    // on the calm 5s cadence), never the per-poll one.
                    let zeroed = ott_core::SystemSnapshot::zeroed();
                    let memory = self.memory_snapshot.as_ref().unwrap_or(&zeroed.memory);
                    widgets::memory::paint(
                        ui.ctx(),
                        &painter,
                        *rect,
                        memory,
                        &mut self.memory_permutations,
                    );
                }
                layout::Panel::Processes => {
                    // T25: interactive list — needs a real child ui (scroll
                    // area, hover, sort buttons), not a painter-at.
                    let max_mem = self
                        .memory_snapshot
                        .as_ref()
                        .map_or(snapshot.memory.total, |m| m.total);
                    let mut child = egui::Ui::new(
                        ui.ctx().clone(),
                        egui::Id::unique("processes_panel"),
                        egui::UiBuilder::new().max_rect(*rect),
                    );
                    // T35: a row click opens the process-detail modal.
                    let opened = widgets::processes::paint(
                        &mut child,
                        &self.process_groups,
                        max_mem,
                        &mut self.process_sort,
                    );
                    if let Some(name) = opened {
                        self.process_detail =
                            Some(widgets::process_detail::ProcessDetailState::open(&name));
                    }
                }
                layout::Panel::Network => {
                    // T27: dotflow lanes + legend row (painter-only, no
                    // interactivity — same never-block fetch as processes).
                    widgets::network::paint(ui.ctx(), &painter, *rect, &mut self.network);
                }
                layout::Panel::PingWeb => {
                    // T28: hexagon status badges (painter-only floater).
                    let st = &mut self.net_status;
                    widgets::net_status::paint(ui.ctx(), &painter, *rect, st, now_ms);
                }
                layout::Panel::Disk => {
                    // T33: v1 `DiskDisplay` — blob chart + divider + list.
                    self.disk_hovered = None;
                    widgets::disk_blobs::paint_display(
                        ui,
                        *rect,
                        &mut self.disk_blobs,
                        &self.disk_partitions,
                        &mut self.disk_hovered,
                    );
                }
                layout::Panel::Gpu => {
                    // T34: VRAM bar strip (`None` renders v1's pre-first-update
                    // gray strip with no header).
                    widgets::gpu::paint(ui.ctx(), &painter, *rect, self.gpu_snapshot.as_ref());
                }
            }
        }
    }

    /// T35: paints the open process-detail modal on top of everything and
    /// restores/drops the state. Auto-closes when the group leaves the
    /// process list (the mock table never does).
    pub(super) fn paint_process_detail_modal(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(mut detail) = self.process_detail.take() else {
            return;
        };
        let Some(group) = self
            .process_groups
            .iter()
            .find(|g| g.name == detail.group_name)
        else {
            return;
        };
        let close = widgets::process_detail::paint(ui, screen, &mut detail, group);
        if !close {
            self.process_detail = Some(detail);
        }
    }
}
