//! Dashboard panel dispatch for [`OverTheTopApp`] — the section framing
//! pre-pass and the widget arms — split out of `mod.rs` to keep it under the
//! file-size gate. P0.0: the S3/S4 detail shells and the T35 process-detail
//! modal (state + dispatch) live in `overlays.rs`.

use eframe::egui;

use super::{OverTheTopApp, ProviderHandle};
use crate::{format, layout, widgets};

/// T34 boot-probe gate (v1 `gpuPresent()`): non-blocking availability —
/// a busy provider reads as unavailable, so the UI thread never waits on
/// the poller's lock (T6 never-block contract).
pub(super) fn provider_gpu_available(provider: &ProviderHandle) -> bool {
    provider
        .try_lock()
        .map(|provider| provider.gpu_available())
        .unwrap_or(false)
}

/// BA5/E06 §4 boot-probe gate: same never-block contract as the GPU probe —
/// a busy provider reads as absent and the battery band stays collapsed.
pub(super) fn provider_battery_available(provider: &ProviderHandle) -> bool {
    provider
        .try_lock()
        .map(|provider| provider.battery_available())
        .unwrap_or(false)
}

/// DD5: the parent physical disk a clicked partition label belongs to
/// (`sdb2`/`nvme0n1p2` → `sdb`/`nvme0n1`, a whole-disk row maps to
/// itself); the longest inventory name wins (`nvme0n1` over `nvme0`).
/// `None` when no inventory disk claims the label (tmpfs rows, loop
/// devices) — the deep-dive never opens for a device it cannot describe.
/// WF2: moved here from `overlays.rs` for the 500-line gate.
pub(super) fn parent_disk_for(label: &str, inventory: &[ott_core::PhysicalDisk]) -> Option<String> {
    inventory
        .iter()
        .filter(|d| claims(label, &d.name))
        .max_by_key(|d| d.name.len())
        .map(|d| d.name.clone())
}

/// `true` when `disk` claims `label`: the disk itself, an `p<N>`
/// partition (NVMe/MMC style), or a trailing-digit partition of a
/// letter-ending base (sd/vd/xvd style). The digit rule never joins
/// `nvme0n10` onto `nvme0n1` — a trailing digit on the *disk* name means
/// a different namespace, not a partition of it.
fn claims(label: &str, disk: &str) -> bool {
    if label == disk {
        return true;
    }
    if !label.starts_with(disk) || label.len() == disk.len() {
        return false;
    }
    let rest = &label[disk.len()..];
    if let Some(digits) = rest.strip_prefix('p') {
        return !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    }
    !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
        && !disk.chars().last().is_some_and(|c| c.is_ascii_digit())
}

impl OverTheTopApp {
    /// R2: section framing grammar pre-pass — paints the crisp chrome layer
    /// under every widget: drafting corner brackets on the hero instruments
    /// (`CPU`, `PING/WEB`) and the top hairline tag rule on the grid/ledger
    /// panels (`MEMORY`, `NETWORK`, `PROCESS`, `DISK`, and — B4 — the
    /// optional `GPU` strip). The tag carries each section title + one live
    /// stat exactly once, so the widgets below suppress their own duplicate
    /// titles.
    pub(super) fn paint_panel_framing(
        &self,
        ui: &mut egui::Ui,
        rects: &[(layout::Panel, egui::Rect)],
    ) {
        let zeroed = ott_core::SystemSnapshot::zeroed();
        let memory = self.memory_snapshot.as_ref().unwrap_or(&zeroed.memory);
        // QW8a-H1: with the bar OFF the lattice reflows to y=0 (the
        // zero-gap identity keeps the reservation at 0), so the OFF-state
        // reopen chip floats over the top-right corner — the tag rules
        // dodge it with the corner keep-out (the stat clamps left of the
        // chip instead of printing under it). Bar ON: the band is reserved
        // and the chip is absent, so the keep-out is `None`.
        let chip_keepout = if self.config.alerts_bar_enabled {
            None
        } else {
            Some(widgets::header::reopen_chip_rect(
                ui.ctx(),
                ui.max_rect(),
                self.alert_engine.active_alerts().len(),
            ))
        };
        // The tag-rule arms share one shorthand: the section title + live
        // stat on the shared top tag rule, dodging the corner keep-out.
        let tag =
            |ui: &egui::Ui, painter: &egui::Painter, rect: egui::Rect, title: &str, stat: &str| {
                widgets::framing::paint_top_tag_rule_with_keepout(
                    ui.ctx(),
                    painter,
                    rect,
                    title,
                    stat,
                    chip_keepout,
                );
            };
        for (panel, rect) in rects {
            // Unclipped painter: the bracket strokes straddle the section
            // border and the tag glyphs ride half above the rect top (C2
            // grammar), so the framing must not clip to the panel rect.
            let painter = ui.painter();
            match panel {
                layout::Panel::Cpu | layout::Panel::PingWeb => {
                    // V-8: suppress the corner brackets facing a
                    // horizontally-adjacent framed sibling (portrait /
                    // ultra-wide top band), so the two zones read as one
                    // framed band instead of colliding double ticks.
                    let siblings: Vec<egui::Rect> = rects
                        .iter()
                        .filter(|(p, _)| matches!(p, layout::Panel::Cpu | layout::Panel::PingWeb))
                        .map(|(_, r)| *r)
                        .filter(|r| r != rect)
                        .collect();
                    let mask = widgets::framing::framed_corner_mask(*rect, &siblings);
                    widgets::framing::paint_corner_brackets_masked(painter, *rect, mask);
                }
                layout::Panel::Memory => {
                    let stat = format::format_binary_bytes(memory.active)
                        + " / "
                        + &format::format_binary_bytes(memory.total);
                    // Q2/V-3: the tag rule anchors at the lattice rect top so
                    // every tag-rule column (MEMORY / NETWORK / PROCESS / DISK)
                    // shares one header baseline in the single-row regime. The
                    // glyphs ride the gutter ring above the content box; the
                    // snapshot suite excludes that chrome-only band from the
                    // cell-bleed gate (the grid body can never draw there).
                    tag(ui, painter, *rect, "MEMORY", &stat);
                }
                layout::Panel::Processes => {
                    let stat = format!("{} PROCESSES", self.process_groups.len());
                    tag(ui, painter, *rect, "PROCESS", &stat);
                }
                layout::Panel::Network => {
                    // T2: the interface moved into the bar's left group
                    // (DATA_SPEC §4), so the tag rule keeps the title alone.
                    tag(ui, painter, *rect, "NETWORK", "");
                }
                layout::Panel::Disk => {
                    // The tag rule is the SOLE `DISK` title carrier for the
                    // restored T33 list/blob composite: `disk::paint_legend`
                    // suppresses its own title (R2 grammar), so the section
                    // title never duplicates.
                    let (used, capacity) = self
                        .disk_partitions
                        .iter()
                        .fold((0u64, 0u64), |(u, c), p| (u + p.usage, c + p.capacity));
                    let stat = format::format_disk_bytes(used)
                        + " / "
                        + &format::format_disk_bytes(capacity);
                    tag(ui, painter, *rect, "DISK", &stat);
                }
                layout::Panel::Battery => {
                    // BA5/U6: the battery card carries its own shared
                    // tag-rule identity band (`BATTERY` + the live status
                    // stat), so the shared tag-rule chrome stays off — no
                    // duplicate title.
                }
                layout::Panel::GlobalNet => {
                    // GN6: the embedded lens carries its own `GLOBAL NET`
                    // identity band (tag + live counts + pop-out trigger), so
                    // the shared tag-rule chrome stays off — no duplicate title.
                }
                layout::Panel::Gpu => {
                    // B4: the GPU strip now speaks the MEMORY grammar — its
                    // `GPU` title + binary `used / total` readout ride the
                    // shared top tag rule (the widget reserves the header
                    // band below and paints no text of its own). Suppressed
                    // until the first VRAM sample arrives, matching v1's
                    // pre-first-update no-header state.
                    if let Some(gpu) = self.gpu_snapshot.as_ref() {
                        let stat = format::format_binary_bytes(gpu.vram_used_bytes)
                            + " / "
                            + &format::format_binary_bytes(gpu.vram_total_bytes);
                        tag(ui, painter, *rect, "GPU", &stat);
                    }
                }
            }
        }
    }

    /// Dispatches every layout panel to its widget (T21+ arms).
    pub(super) fn paint_panels(
        &mut self,
        ui: &mut egui::Ui,
        rects: &[(layout::Panel, egui::Rect)],
        snapshot: &ott_core::SystemSnapshot,
        now_ms: u64,
    ) {
        // R2: the framing grammar layer paints first, widgets on top.
        self.paint_panel_framing(ui, rects);
        for (panel, rect) in rects {
            // Borderless floating widgets (§3.3): paint directly onto the
            // charcoal canvas within the exact lattice rect.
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
                        &mut self.memory_cell_meshes,
                    );
                }
                layout::Panel::Processes => {
                    let max_mem = self
                        .memory_snapshot
                        .as_ref()
                        .map_or(snapshot.memory.total, |m| m.total);
                    self.paint_processes_panel(ui, *rect, max_mem);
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
                layout::Panel::Disk => self.paint_disk_panel(ui, *rect),
                layout::Panel::Gpu => {
                    // GS2 strip v1: the split telemetry rail over the v1
                    // 2px VRAM bar strip (`None` renders v1's pre-first-
                    // update full free-gray strip with no rail).
                    widgets::gpu::paint(ui.ctx(), &painter, *rect, self.gpu_snapshot.as_ref());
                }
                layout::Panel::Battery => {
                    // BA5/U6: the compact horizon card — its shared tag-rule
                    // identity band rides the rect top (the glyphs straddle
                    // the panel edge, C2 grammar), so the card paints on the
                    // UNCLIPPED painter; a `None` snapshot is the hard
                    // zero-gap collapse (E06 §4).
                    let input = self.battery_snapshot.as_ref().map(|snap| {
                        widgets::battery::BatteryHeader {
                            snapshot: snap,
                            history: Some(&self.battery_history),
                        }
                    });
                    if let Some(input) = input {
                        widgets::battery::paint_card(ui.ctx(), ui.painter(), *rect, Some(input));
                    }
                }
                layout::Panel::GlobalNet => {
                    // GN6: the compact embedded lens — the `GLOBAL NET`
                    // identity band + the GN4 dot-matrix preview + the sharp
                    // pop-out trigger over the **shared** surface state (the
                    // pop-out shell renders the very same rows/filters/lens).
                    // The trigger click opens the full 1280×760 shell.
                    if widgets::global_network::embedded::paint_embedded(
                        ui,
                        *rect,
                        &self.global_net,
                    ) {
                        self.open_global_net();
                    }
                }
            }
        }
    }

    /// T25: the interactive process list — a real child ui (scroll area,
    /// hover, sort buttons), not a painter-at.
    ///
    /// NM1: while any modal overlay owns the screen the child ui is
    /// disabled — the `ScrollArea` denies its wheel consumption (the
    /// `ui.is_enabled()` gate in its wheel branch) and the hit-test
    /// strips every row/button `CLICK`/`DRAG` — so a wheel over the
    /// modal only ever scrolls the modal, never the base viewer
    /// underneath. The list still paints under the dimmed backdrop.
    fn paint_processes_panel(&mut self, ui: &mut egui::Ui, rect: egui::Rect, max_mem: u64) {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("processes_panel"),
            egui::UiBuilder::new().max_rect(rect),
        );
        if self.any_shell_open() {
            child.disable();
        }
        // T35: a row click opens the process-detail modal.
        let opened = widgets::processes::paint(
            &mut child,
            &self.process_groups,
            max_mem,
            &mut self.process_sort,
        );
        if let Some(name) = opened {
            self.overlays.process_detail =
                Some(widgets::process_detail::ProcessDetailState::open(&name));
        }
    }

    /// T33/DD5: v1 `DiskDisplay` — blob chart + divider + list. A blob
    /// or row click opens the Disk Deep-Dive for the row's parent
    /// physical disk — never for a device the inventory cannot describe
    /// (tmpfs rows, loop devices open nothing).
    fn paint_disk_panel(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        self.disk_hovered = None;
        // NM1: the partition list's scroll area is the base dashboard's
        // second wheel consumer — inert while any modal overlay owns the
        // screen (the blob chart's clicks are already absorbed by the
        // modal backdrops' hit-test, but wheel bypasses occlusion).
        let interactive = !self.any_shell_open();
        let clicked = widgets::disk_blobs::paint_display(
            ui,
            rect,
            &mut self.disk_blobs,
            &self.disk_partitions,
            &mut self.disk_hovered,
            interactive,
        );
        if let Some(label) = clicked {
            self.open_disk_detail(&label);
        }
    }

    /// T1: restore the boot-probed GPU/battery availability flags after
    /// [`OverTheTopApp::assemble`] in the live constructor. `assemble`
    /// re-probes through `try_lock`, which reads `false` while the
    /// just-spawned poller thread holds the provider mutex — the pre-spawn
    /// probe results are authoritative (v1 `gpuPresent()`/battery semantics).
    pub(super) fn restore_boot_probes(&mut self, gpu_enabled: bool, battery_enabled: bool) {
        self.gpu_enabled = gpu_enabled;
        self.battery_enabled = battery_enabled;
    }
}
