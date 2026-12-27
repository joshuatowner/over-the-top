//! DD4/DD5: the Disk Deep-Dive detail surface — status-first hero,
//! honest-% stat row, sharp partition map, the 60 s dual R/W I/O band and
//! the SMART ledger column of the `04_disk_deep_dive_r2`
//! `disk_detail_*_1120x720.png` references.
//!
//! One painter-only surface rendered inside the shared
//! [`crate::widgets::detail_shell`] content rect (the DD5 trigger opens
//! it through the shell): a status-first hero band
//! ([`hero`] — disk name + identity subtitle + the `GOOD`/`CAUTION`/
//! `FAILING`/`UNAVAILABLE` chip with its right-meta line), a 5-cell
//! stat row ([`stats`] — every percentage carries its heuristic
//! provenance, every missing field degrades to `—` per-field and
//! never per-view), then the two-column body: the partition map
//! ([`partitions`] — sharp usage bars, `≥90%` in `#c40606`) over the
//! live I/O band ([`io`] — 60 s dual R/W sparklines) on the left, and the
//! SMART ledger ([`ledger`] — NVMe health log / ATA attribute table /
//! collapsed honest status row) on the right; the footer pins the bottom
//! with the per-drive source line and the standing health-% heuristic
//! warning.
//!
//! Red discipline: `#c40606` fires only on `≥90%` partition usage and
//! its `SPACE CRIT` hero hint — the SMART chip itself stays monochrome
//! except [`SmartHealth::Failing`] (E10 §2: "the drive predicts
//! failure — `#c40606` territory"). The I/O band and the ledger stay
//! strictly monochrome.
//!
//! FU6 (E14 T1): the partition-section header carries the `ANALYZE
//! USAGE` trigger chip — [`partitions::analyze_target`] scopes it to
//! the disk's primary mount, and [`render`] hands the clicked mount
//! point back to the app layer, which launches the File Usage shell.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use ott_core::{
    DiskIoSample, PartitionUsage, PhysicalDisk, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

use crate::theme;

// DD4/DD5 focused sibling painters (line-budget discipline): the hero
// band, the 5-cell stat row, the partition map, the I/O band and the
// SMART ledger live in their own modules.
pub mod hero;
pub mod io;
pub mod ledger;
// DD5: the collapsed-`SMART UNAVAILABLE` story painter (line-budget split
// of `ledger`; dispatched from `ledger::paint_ledger`).
mod ledger_collapsed;
pub mod partitions;
pub mod stats;

/// Partition usage at or above which the map bar + label + hero hint
/// fire [`theme::ERROR`] (the r2 `sda2 91%` red-usage story).
pub const CRITICAL_USAGE_PCT: f32 = 90.0;

/// Hero band height (name + subtitle + chip + right meta + rule).
pub const HERO_BAND_H: f32 = 96.0;
/// Stat-row band height (label/value/source/note + rule).
pub const STATS_BAND_H: f32 = 112.0;
/// Footer band pinned to the content-rect bottom (rule + two lines).
pub const FOOTER_BAND_H: f32 = 60.0;
/// Body column divider x offset from the content left (the r2's
/// 612.5/1120 split; the DD5 SMART ledger column starts right of it).
const COLUMN_DIVIDER_X: f32 = 588.5;
/// Ledger column inset right of the divider (the r2's 636/612.5 gap).
const LEDGER_INSET: f32 = 24.0;
/// Content width at or above which the column divider paints.
const MIN_COLUMNED_WIDTH: f32 = 700.0;

/// Standing footer warning (r2 design decision 2 — health % is a
/// vendor heuristic; lead with status, never average across disks).
const HEURISTIC_NOTE: &str =
    "HEALTH % IS A VENDOR HEURISTIC — LEAD WITH STATUS · NEVER AVERAGED ACROSS DISKS";
/// Footer right-column chrome lines.
const FOOTER_BRAND: &str = "OVER-THE-TOP V3";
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
            "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS — LIVE. SMART: UNAVAILABLE ({}) · DEGRADES PER-FIELD, NEVER PER-VIEW",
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
/// hero band → stat row → body (partition map left, DD5 ledger column
/// reserved right) → pinned footer. Returns the FU6 `ANALYZE USAGE`
/// trigger's clicked mount point (E14 T1 — the app layer launches the
/// File Usage shell from it); `None` when nothing was clicked.
pub fn render(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) -> Option<String> {
    hero::paint_hero(ui, rect, view);
    let stats_top = rect.min.y + HERO_BAND_H;
    hline(ui, rect, stats_top, theme::GUIDE_PRIMARY);
    stats::paint_stats(
        ui,
        Rect::from_min_size(
            Pos2::new(rect.min.x, stats_top),
            Vec2::new(rect.width(), STATS_BAND_H),
        ),
        view,
    );
    let body_top = stats_top + STATS_BAND_H;
    hline(ui, rect, body_top, theme::GUIDE_PRIMARY);
    // Body: the two-column split — the partition map over the live I/O
    // band owns the left column, the SMART ledger the right column
    // (narrow rects drop the ledger + divider and keep the left column).
    let body = Rect::from_min_size(
        Pos2::new(rect.min.x, body_top),
        Vec2::new(
            rect.width(),
            (rect.max.y - FOOTER_BAND_H - body_top).max(0.0),
        ),
    );
    let columned = rect.width() >= MIN_COLUMNED_WIDTH;
    let left_w = if columned {
        COLUMN_DIVIDER_X
    } else {
        rect.width()
    };
    let rows = partitions::partition_rows(view.disk, view.usage);
    // QW3: the body split reserves the I/O band's minimum legible height
    // (the partition section drop-guards inside the remainder), so neither
    // column's chrome ever spills into the pinned footer below.
    let (part_h, io_h) = body_split(body.height(), rows.len());
    let analyzed = partitions::paint_partitions(
        ui,
        Rect::from_min_size(body.min, Vec2::new(left_w, part_h)),
        view,
    );
    io::paint_io(
        ui,
        Rect::from_min_size(
            Pos2::new(body.min.x, body.min.y + part_h),
            Vec2::new(left_w, io_h),
        ),
        view.io,
    );
    if columned {
        let ledger_x = rect.min.x + COLUMN_DIVIDER_X + LEDGER_INSET;
        ledger::paint_ledger(
            ui,
            Rect::from_min_size(
                Pos2::new(ledger_x, body.min.y),
                Vec2::new((rect.max.x - ledger_x).max(0.0), body.height()),
            ),
            view,
        );
        ui.painter().vline(
            rect.min.x + COLUMN_DIVIDER_X,
            body.min.y..=body.max.y,
            Stroke::new(1.0, theme::HAIRLINE),
        );
    }
    paint_footer(ui, rect, view);
    analyzed
}

/// QW3: the pure body split — the partition-section height and the I/O
/// band height for a `body_h`-tall body holding `row_count` partition
/// rows. The I/O band keeps [`io::MIN_BAND_H`] whenever the body can
/// afford it (the partition section drop-guards inside the remainder via
/// [`partitions::section_plan`]), and the two never sum past `body_h`, so
/// the pinned footer below the body stays clear of both.
pub fn body_split(body_h: f32, row_count: usize) -> (f32, f32) {
    let part_full = partitions::section_height(row_count);
    if part_full + io::MIN_BAND_H <= body_h {
        (part_full, body_h - part_full)
    } else {
        let io_h = body_h.min(io::MIN_BAND_H);
        (body_h - io_h, io_h)
    }
}

/// Footer band pinned to the content bottom: per-drive source line +
/// the standing heuristic warning left, brand + close hint right.
fn paint_footer(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    hline(ui, rect, rect.max.y - FOOTER_BAND_H, theme::GUIDE_PRIMARY);
    let line1_cy = rect.max.y - 42.0;
    let line2_cy = rect.max.y - 22.0;
    let font = theme::exo(theme::TAG_SIZE);
    for (text, x, align, cy) in [
        (source_line(view), rect.min.x, Align2::LEFT_CENTER, line1_cy),
        (
            HEURISTIC_NOTE.to_owned(),
            rect.min.x,
            Align2::LEFT_CENTER,
            line2_cy,
        ),
        (
            FOOTER_BRAND.to_owned(),
            rect.max.x,
            Align2::RIGHT_CENTER,
            line1_cy,
        ),
        (
            FOOTER_CLOSE.to_owned(),
            rect.max.x,
            Align2::RIGHT_CENTER,
            line2_cy,
        ),
    ] {
        label_node(ctx, &text);
        // PA5 DD-5: the footer source/heuristic lines sat at the contrast
        // floor — one ink tier up (`#9A9A9A`) keeps them legible.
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

#[cfg(test)]
mod analyze_tests;
#[cfg(test)]
mod io_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod ledger_tests;
#[cfg(test)]
mod tests;
