//! DD1–DD4: the Disk Deep-Dive detail surface, redesigned on the approved
//! `comp_a1_tab_merge.png` (Option A1 seamless tab merge) +
//! `opt_a1_smart_triggers.png` row `S2` (inline `SMART ↗`) mocks.
//!
//! One surface rendered inside the shared [`crate::widgets::detail_shell`]
//! content rect: a single 84 px top disk-level band ([`hero`] — three
//! health KPI cells, the HEALTH cell carrying the S2 underlined
//! `SMART ↗` micro-link, + the compact 60 s dual-trace `LIVE I/O`
//! sparkline, [`io_compact`]), then the scrollable overview body — the
//! full-width interactive Space Map ([`spacemap`] over the [`partitions`]
//! water-filling contract: clickable min-floor tiles, `≥90%` in `#c40606`,
//! the A1 seamless tab merge for the selected tile), the Selected
//! Partition Inspector ([`inspector`] — tab-merged flush under the selected
//! tile, `FILE USAGE ↗` action chip) and the `DRIVE HARDWARE` KV fold
//! ([`hardware`]) below it — then the pinned single-line provenance footer.
//! The per-frame UI state (the selected partition + the SMART sub-view flag)
//! persists in egui memory through [`DiskDetailUiState`]; while
//! [`DiskDetailUiState::smart_subview`] is set, [`smart_view`] takes the
//! content rect in place of the overview body — a 44 px `← BACK TO
//! OVERVIEW` top bar over the full-width scrollable [`ledger`]. Every
//! missing field degrades to `—` per-field, never per-view (E10 §5 rule 1).
//!
//! Red discipline: `#c40606` fires only on `≥90%` partition usage and
//! [`SmartHealth::Failing`] (E10 §2: "the drive predicts failure —
//! `#c40606` territory"). The I/O band and the ledger stay strictly
//! monochrome.
//!
//! FU6 (E14 T1): the File Usage trigger retires with the old partition
//! list and returns in DD3 as the inspector's `FILE USAGE ↗` action —
//! [`render`] still hands the clicked mount point back to the app layer,
//! which launches the File Usage shell.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::{
    DiskIoSample, PartitionUsage, PhysicalDisk, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

use crate::theme;

// DD4/DD5 focused sibling painters (line-budget discipline): the hero
// band, the 5-cell stat row, the partition map, the I/O band and the
// SMART ledger live in their own modules.
pub mod hardware;
pub mod hero;
// DD5: the status-chip grammar (line-budget split of `hero`; re-exported
// through it so `hero::hero_chip` stays the one path).
pub mod hero_chip;
pub mod inspector;
pub mod io;
// DD1: the compact 60 s dual-trace `LIVE I/O` sparkline of the top band
// (line-budget sibling of `io`, the A1 mock's `compact_io_spark`).
pub mod io_compact;
pub mod ledger;
// DD5: the collapsed-`SMART UNAVAILABLE` story painter (line-budget split
// of `ledger`; dispatched from `ledger::paint_ledger`).
mod ledger_collapsed;
// DD4: the ATA attribute-table story painter (line-budget split of
// `ledger`; dispatched from `ledger::paint_ledger`).
mod ledger_ata;
pub mod partitions;
// DD4: the dedicated `SMART ↗` sub-view (top bar + full-width scrollable
// ledger; takes the content rect while `smart_subview` is set).
mod smart_view;
pub mod spacemap;
pub mod stats;

/// Partition usage at or above which the map bar + label + hero hint
/// fire [`theme::ERROR`] (the r2 `sda2 91%` red-usage story).
pub const CRITICAL_USAGE_PCT: f32 = 90.0;

/// Top disk-level band height (the A1 mock's 84 px KPI + I/O strip).
pub const HERO_BAND_H: f32 = 84.0;
/// Footer band pinned to the content-rect bottom (rule + one quiet line).
pub const FOOTER_BAND_H: f32 = 40.0;
/// Footer chrome: the brand · close hint on the single provenance line.
const FOOTER_BRAND: &str = "OVER-THE-TOP";
const FOOTER_CLOSE: &str = "ESC CLOSE";

/// One frame's Disk Deep-Dive inputs (the DD4/DD5 join): the DD1 physical
/// disk + partition geometry, the DD3 SMART snapshot (the backend
/// contract answers every known drive — `Unavailable` included), the
/// DD4 partition mount/usage join rows keyed by partition name, and the
/// DD2 60-sample rate ring for the I/O band (empty = `NO DATA` degrade).
#[derive(Debug, Clone, Copy)]
pub struct DiskDetailView<'a> {
    /// Physical disk identity + partition geometry (DD1).
    pub disk: &'a PhysicalDisk,
    /// SMART snapshot for this disk (DD3; `Unavailable` degrades
    /// per-field, never per-view).
    pub smart: &'a SmartSnapshot,
    /// Partition mount/usage join rows (E09 §6 via DD4).
    pub usage: &'a [PartitionUsage],
    /// This disk's chronological rate samples, oldest → newest (DD2
    /// 60-sample ring; the I/O band's 60 s window).
    pub io: &'a [DiskIoSample],
}

/// The detail-shell header title for one disk (r2 title-bar grammar:
/// `STORAGE · DISK DEEP-DIVE · <DISK>`).
pub fn shell_title(disk_name: &str) -> String {
    format!("STORAGE · DISK DEEP-DIVE · {}", disk_name.to_uppercase())
}

// ── DD1: the persisted per-surface UI state ────────────────────────────────

/// DD1: the deep-dive surface's per-frame UI state, persisted across
/// frames in egui memory (the `detail_shell` expand-toggle idiom —
/// `egui::Id`-keyed temp data, so the app layer needs no state plumbing):
/// which partition the inspector pins to (DD2/DD3) and whether the S2
/// `SMART ↗` trigger opened the dedicated sub-view (DD4).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskDetailUiState {
    /// Partition name the inspector is pinned to (`None` = the painter
    /// auto-selects the highest-usage mounted partition until a click
    /// pins one).
    pub selected_partition: Option<String>,
    /// `true` while the dedicated `SMART ↗` sub-view is open (DD4).
    pub smart_subview: bool,
}

/// DD1: egui-memory key of the persisted deep-dive UI state (the
/// `detail_shell` expand-toggle idiom: `Id::unique` over a fixed salt).
fn ui_state_id() -> egui::Id {
    egui::Id::unique(("ott_disk_detail_ui_state", 0u8))
}

/// DD1: the persisted state for this frame (`Default` until first painted).
pub fn load_ui_state(ctx: &egui::Context) -> DiskDetailUiState {
    ctx.data(|d| d.get_temp::<DiskDetailUiState>(ui_state_id()))
        .unwrap_or_default()
}

/// DD1: persists the state for the next frame.
pub fn store_ui_state(ctx: &egui::Context, state: &DiskDetailUiState) {
    ctx.data_mut(|d| d.insert_temp(ui_state_id(), state.clone()));
}

/// `SmartUnavailableReason` → the display word (camelCase verbatim:
/// the collapsed status row's `· NoClient ·` segment, the footer's
/// `SMART: UNAVAILABLE (<word>)`).
pub fn reason_word(reason: SmartUnavailableReason) -> &'static str {
    match reason {
        SmartUnavailableReason::NoClient => "NoClient",
        SmartUnavailableReason::NoUdisks => "NoUdisks",
        SmartUnavailableReason::NeedRoot => "NeedRoot",
        SmartUnavailableReason::NoSmartSupport => "NoSmartSupport",
        SmartUnavailableReason::BusUnsupported => "BusUnsupported",
        SmartUnavailableReason::DriveAsleep => "DriveAsleep",
        SmartUnavailableReason::Timeout => "Timeout",
    }
}

/// `SmartUnavailableReason` → the honest §3.1 status line (DF2/DF3):
/// never blames the user for our own build — the default build says
/// *its* client is missing (true even where `udisksd` runs), a built
/// client with a stopped daemon says so, and per-drive answers stay
/// per-drive. One dim line under the hero chip; red discipline holds.
pub fn unavailable_status(reason: SmartUnavailableReason) -> &'static str {
    match reason {
        SmartUnavailableReason::NoClient => "BUILD WITHOUT UDISKS CLIENT — OPTIONAL FEATURE",
        SmartUnavailableReason::NoUdisks => "UDISKSD NOT RUNNING — START UDISKS2",
        SmartUnavailableReason::NeedRoot => "NEEDS PRIVILEGED PASS-THROUGH — OTT NEVER ESCALATES",
        SmartUnavailableReason::NoSmartSupport => "DRIVE REPORTS NO SMART SUPPORT",
        SmartUnavailableReason::BusUnsupported => "DRIVE/BUS REPORTS NO SUPPORT",
        SmartUnavailableReason::DriveAsleep => "DRIVE ASLEEP — CACHED VALUES SHOWN",
        SmartUnavailableReason::Timeout => "BACKEND TIMEOUT — WILL RETRY",
    }
}

/// Footer source line (per-drive provenance, r2 grammar): the live
/// sysfs/diskstats sources always; the SMART source when the snapshot
/// carries a story, or the honest per-field-degrade note when it does
/// not (E10 §5 rule 1).
pub fn source_line(view: &DiskDetailView<'_>) -> String {
    if let SmartHealth::Unavailable(reason) = view.smart.status {
        return format!(
            "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS — LIVE. SMART: UNAVAILABLE ({}) — OTHER FIELDS STILL LIVE",
            reason_word(reason)
        );
    }
    if view.disk.bus == ott_core::Bus::Nvme {
        "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS · NVMe HWMON (TEMP1_INPUT) · UDISKS2 SMART/HEALTH LOG · CACHED ≥60 S".to_owned()
    } else {
        "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS · UDISKS2 DRIVE.ATA · SMART CACHED ≥60 S · TEMP VIA ATTR 0xC2".to_owned()
    }
}

/// Renders the whole deep-dive surface into the shell content `rect`:
/// 84 px top band (health KPI cells + compact `LIVE I/O`) → scrollable
/// overview body (DD3: Space Map → tab-merged Selected Partition Inspector
/// → `DRIVE HARDWARE` fold) → pinned single-line provenance footer. While
/// [`DiskDetailUiState::smart_subview`] is set, DD4's [`smart_view`]
/// takes the content rect instead (44 px `← BACK TO OVERVIEW` top bar +
/// full-width scrollable SMART ledger). Returns the inspector's
/// `FILE USAGE ↗` clicked mount point (E14 T1 — the app layer launches the
/// File Usage shell from it; `None` in the sub-view). The per-frame UI
/// state (selected partition, SMART sub-view flag) round-trips through
/// egui memory ([`load_ui_state`] / [`store_ui_state`]); the S2 `SMART ↗`
/// click sets [`DiskDetailUiState::smart_subview`].
///
/// Q6: `dm_mount` is the dm click's `(backing partition, volume mount
/// point)` overlay — the inspector rides it onto the selected partition,
/// keeping `FILE USAGE ↗` live for a mounted encrypted/virtual drive.
pub fn render(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
    dm_mount: Option<(&str, &str)>,
) -> Option<String> {
    // The state borrows are statement-scoped (`ui.ctx()` borrows the ui):
    // load → paint → store, never held across a mutable paint call.
    let mut state = load_ui_state(ui.ctx());
    let mut opened_mount: Option<String> = None;
    if state.smart_subview {
        // DD4: the dedicated `SMART ↗` sub-view takes the content rect in
        // place of the overview body (the hero band yields; its KPI story
        // restates once in the sub-view's top-bar summary).
        smart_view::paint_smart_subview(ui, rect, view, &mut state);
    } else {
        hero::paint_hero(ui, rect, view, &mut state);
        let body_top = rect.min.y + HERO_BAND_H;
        hline(ui, rect, body_top, theme::GUIDE_PRIMARY);
        // DD3: the overview body scrolls cleanly on narrow/short viewports
        // (the sysinfo scroll idiom): map → inspector → hardware in one
        // content column, the selected tile tab-merged into the inspector.
        let viewport = Rect::from_min_max(
            Pos2::new(rect.min.x, body_top),
            Pos2::new(rect.max.x, (rect.max.y - FOOTER_BAND_H).max(body_top)),
        );
        let mut scroll_ui = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("disk_detail_scroll"),
            egui::UiBuilder::new().max_rect(viewport),
        );
        scroll_ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt("disk_detail_scroll")
            .content_margin(egui::Margin::ZERO)
            .show(&mut scroll_ui, |ui| {
                let width = viewport.width();
                let total = partitions::MAP_BAND_H
                    + inspector::INSPECTOR_H
                    + hardware::GAP
                    + hardware::HARDWARE_H;
                // One allocation reserves the full scroll extent — painter-only
                // text never advances the cursor (the T25 anchor contract: the
                // rects anchor at the scroll content origin).
                ui.allocate_rect(
                    Rect::from_min_size(ui.max_rect().min, Vec2::new(width, total)),
                    Sense::hover(),
                );
                let left = ui.max_rect().min.x;
                let top = ui.max_rect().min.y;
                let map_rect = Rect::from_min_size(
                    Pos2::new(left, top),
                    Vec2::new(width, partitions::MAP_BAND_H),
                );
                let selected_span = spacemap::paint_space_map(ui, map_rect, view, &mut state);
                let insp_rect = Rect::from_min_size(
                    Pos2::new(left, top + partitions::MAP_BAND_H),
                    Vec2::new(width, inspector::INSPECTOR_H),
                );
                if let Some(model) = inspector::inspector_model(
                    view.disk,
                    view.usage,
                    state.selected_partition.as_deref(),
                    dm_mount,
                ) {
                    if let Some(mount) =
                        inspector::paint_inspector(ui, insp_rect, &model, selected_span)
                    {
                        opened_mount = Some(mount);
                    }
                }
                let hw_rect = Rect::from_min_size(
                    Pos2::new(left, insp_rect.max.y + hardware::GAP),
                    Vec2::new(width, hardware::HARDWARE_H),
                );
                hardware::paint_hardware(ui, hw_rect, view);
            });
    }
    paint_footer(ui, rect, view);
    store_ui_state(ui.ctx(), &state);
    opened_mount
}

/// Footer band pinned to the content bottom: one quiet per-drive
/// provenance line left (stated once — zero repeated heuristic/AI cruft,
/// DD3), brand · close hint right.
fn paint_footer(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    hline(ui, rect, rect.max.y - FOOTER_BAND_H, theme::GUIDE_PRIMARY);
    let cy = rect.max.y - 20.0;
    let font = theme::exo(theme::TAG_SIZE);
    let brand = format!("{FOOTER_BRAND} · {FOOTER_CLOSE}");
    for (text, x, align) in [
        (source_line(view), rect.min.x, Align2::LEFT_CENTER),
        (brand, rect.max.x, Align2::RIGHT_CENTER),
    ] {
        label_node(ctx, &text);
        // PA5 DD-5: the footer provenance line sat at the contrast floor —
        // one ink tier up (`#9A9A9A`) keeps it legible.
        painter.text(Pos2::new(x, cy), align, &text, font.clone(), theme::INK_SUB);
    }
}

/// Full-width 1px hairline at `y` across `rect` (the r2 band rules).
fn hline(ui: &egui::Ui, rect: Rect, y: f32, color: Color32) {
    ui.painter()
        .hline((rect.min.x)..=(rect.max.x), y, Stroke::new(1.0, color));
}

/// Register a painter-only string as an `accesskit::Role::Label` node
/// (the shared widget grammar — painter text never reaches the widget
/// tree on its own).
pub(crate) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("disk_detail_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

// DF6: the compact band's spelled-out `READ <n> MiB/s · WRITE <n> MiB/s`
// legend grammar (the explicit unit rides both directions).
#[cfg(test)]
mod io_compact_tests;
#[cfg(test)]
mod io_tests;
// DD5: the painted click-chain pins (small tile → inspector → FILE
// USAGE target; S2 `SMART ↗` → sub-view → `← BACK TO OVERVIEW`).
#[cfg(test)]
mod interact_tests;
#[cfg(test)]
mod ledger_tests;
// DD2: the Space Map contract tests (water-filling allocator, tile model,
// selection + click pinning).
#[cfg(test)]
mod map_tests;
// Q5: the merged tab + box frame pins (one GUIDE_PRIMARY ink for the
// selected tile's walls + the inspector perimeter; the box's right wall
// snaps inside the scroll clip).
#[cfg(test)]
mod seam_tests;
#[cfg(test)]
mod tests;
