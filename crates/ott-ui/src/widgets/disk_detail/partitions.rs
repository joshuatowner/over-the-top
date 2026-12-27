//! DD4 partition map — the sharp usage-bar ledger under the stat row
//! (`disk_detail_*_1120x720.png` left column).
//!
//! One row per [`ott_core::DiskPartition`] (DD1 geometry, ordered by
//! LBA start), joined by name to the [`ott_core::PartitionUsage`]
//! mount/usage story: `<short> · <mount>` over `<size> · <fs>`, a
//! 116×8px sharp track with the usage fill, and the right-aligned
//! percent. Red discipline: the fill + label fire [`theme::ERROR`] at
//! or above [`super::CRITICAL_USAGE_PCT`] (the r2 `sda2 91%` story);
//! unmounted partitions render the empty track + dim `—` (never a
//! blank hole). The filter note pins the bottom: `LOOP*/DM*/MD*` are
//! dropped per the v1 rules (E09 allow-list).
//!
//! QW3: under a tight body the section drop-guards through
//! [`section_plan`] — rows whose rule clears the rect all draw, the
//! filter note joins only when its slot clears, and a clipped stack
//! announces itself with the honest `+N MORE PARTITIONS` note. Nothing
//! ever paints past the section rect into the I/O band or footer.
//!
//! FU6 (E14 T1): the section header carries the `ANALYZE USAGE`
//! trigger — a sharp right-anchored chip scoped to the disk's primary
//! mount ([`analyze_target`]); its click hands the mount point back to
//! [`super::render`], which launches the File Usage shell.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::{DiskPartition, PartitionUsage, PhysicalDisk};

use crate::{format, theme, widgets::processes};

use super::{label_node, DiskDetailView, CRITICAL_USAGE_PCT};

/// Section-header baseline + rule inside the body rect.
const HEADER_CY: f32 = 16.0;
const HEADER_RULE_Y: f32 = 28.0;
/// First row center below the header rule, then the row pitch (the
/// r2's 44px row rhythm).
const ROWS_LEAD: f32 = 20.0;
const ROW_CY_LEAD: f32 = 18.0;
pub const ROW_PITCH: f32 = 44.0;
/// Row hairline offset below the row center.
const ROW_RULE_DY: f32 = 18.0;
/// Footnote offset below the last row hairline + the footnote text
/// half-height (the section's bottom edge, for the DD5 body split).
const FOOTNOTE_DY: f32 = 24.0;
const FOOTNOTE_HALF: f32 = 8.0;
/// Column x offsets inside the left column (the r2's 24/240/420/588
/// grid, content-relative).
const META_X: f32 = 216.0;
const BAR_X: f32 = 396.0;
pub const BAR_W: f32 = 116.0;
const PCT_X: f32 = 564.0;
/// Usage-bar track height.
const BAR_H: f32 = 8.0;
/// Left-column width at or above which the bar + percent columns
/// paint (narrower rects keep name + meta only).
const MIN_BARRED_WIDTH: f32 = BAR_X + BAR_W + 40.0;
/// The r2 filter-disclosure note (E09 allow-list, verbatim).
const FILTER_NOTE: &str = "NO OTHER PARTITIONS · LOOP*/DM*/MD* FILTERED PER V1 RULES";
/// QW3: the bottom note slot below the last drawn row rule (footnote
/// offset + text half-height) — the section's bottom chrome, shared by
/// the plan resolver and the painter.
const NOTE_SLOT: f32 = FOOTNOTE_DY + FOOTNOTE_HALF;
/// Header rule → first row rule lead (the section chrome above the row
/// stack: rule + lead + row-center inset + row rule offset).
const ROW_RULE_BASE: f32 = HEADER_RULE_Y + ROWS_LEAD + ROW_CY_LEAD + ROW_RULE_DY;
/// Degenerate rects below this draw nothing at all (QW3).
const MIN_SECTION_H: f32 = 40.0;
/// QW3: the row drop guard's honest note — the ledger `+N MORE ROWS`
/// grammar scoped to the partition map.
pub const PARTS_DROPPED: &str = "MORE PARTITIONS — TALLER VIEWPORT";
/// FU6 trigger chip height (the P0.1 annunciator grammar).
pub const ANALYZE_CHIP_H: f32 = 18.0;
/// FU6 trigger chip side padding (the P0.1 grammar).
const ANALYZE_CHIP_PAD_X: f32 = 8.0;

/// One resolved partition-map row (pure data — unit-testable).
#[derive(Debug, Clone, PartialEq)]
pub struct PartitionRow {
    /// Short partition label (`p1` for the NVMe `p<N>` family, the
    /// full `sda1` otherwise — the r2's name grammar).
    pub short: String,
    /// Mount point, or `—` when unmounted/unknown.
    pub mount: String,
    /// `<size> · <fs>` meta line (`—` for a missing field).
    pub meta: String,
    /// Joined usage percent (clamped 0..=100); `None` = no story.
    pub usage_pct: Option<f32>,
    /// `true` paints the fill + label [`theme::ERROR`] (≥ 90%).
    pub critical: bool,
}

/// Partition display name: the NVMe/`mmcblk` `p<N>` suffix stays
/// (`nvme0n1p1` → `p1`), every other family keeps its full name
/// (`sda1` → `sda1`) — the r2's partition-name grammar.
pub fn short_name(disk: &PhysicalDisk, part: &DiskPartition) -> String {
    match part.name.strip_prefix(disk.name.as_str()) {
        Some(rest)
            if rest.len() > 1
                && rest.starts_with('p')
                && rest[1..].chars().all(|c| c.is_ascii_digit()) =>
        {
            rest.to_owned()
        }
        _ => part.name.clone(),
    }
}

/// Joins the DD1 partition geometry to the DD4 usage rows by name;
/// every missing field degrades to `—`/empty-track (E09 §5 rule 1).
pub fn partition_rows(disk: &PhysicalDisk, usage: &[PartitionUsage]) -> Vec<PartitionRow> {
    disk.partitions
        .iter()
        .map(|part| {
            let row = usage.iter().find(|u| u.name == part.name);
            let usage_pct = row
                .and_then(|u| u.usage_pct)
                .filter(|p| p.is_finite())
                .map(|p| p.clamp(0.0, 100.0));
            PartitionRow {
                short: short_name(disk, part),
                mount: or_dash(row.and_then(|u| u.mount.as_deref())),
                meta: format!(
                    "{} · {}",
                    format::format_binary_bytes(part.size_bytes),
                    or_dash(row.and_then(|u| u.fs_type.as_deref()))
                ),
                usage_pct,
                critical: usage_pct.is_some_and(|p| p >= CRITICAL_USAGE_PCT),
            }
        })
        .collect()
}

/// `Some(text)` → owned `text`; `None`/empty → the `—` placeholder.
fn or_dash(text: Option<&str>) -> String {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_owned(),
        None => format::em_dashes(),
    }
}

/// The partition section's bottom edge below the body top: header rule +
/// rows + the filter footnote (the DD5 body split stacks the I/O band
/// right beneath it, so the split and the painter share this one math).
pub fn section_height(row_count: usize) -> f32 {
    let last_rule = match row_count {
        0 => HEADER_RULE_Y,
        n => HEADER_RULE_Y + ROWS_LEAD + ROW_CY_LEAD + (n - 1) as f32 * ROW_PITCH + ROW_RULE_DY,
    };
    last_rule + FOOTNOTE_DY + FOOTNOTE_HALF
}

/// QW3: the partition section's draw plan for one body rect — how many
/// rows draw, which bottom note draws, and the section's drawn bottom.
/// Every element the painter draws stays at or above `rect_h`, so the I/O
/// band below (and the pinned footer) can never collide with the row
/// stack or its footnotes.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionPlan {
    /// Rows drawn (drop-guarded, `0..=row_count`).
    pub rows: usize,
    /// The bottom note: the filter disclosure, the `+N MORE PARTITIONS`
    /// drop guard, or `None` when its slot does not clear the rect.
    pub note: Option<String>,
    /// The lowest painted y (last drawn row rule or note bottom),
    /// `<= rect_h` for every input the resolver accepts.
    pub drawn_bottom: f32,
}

/// QW3: resolves the section's draw plan for a `rect_h`-tall rect holding
/// `row_count` rows (pure — the painter and the tests share this one math).
/// Rows whose rule clears the rect all draw; the filter note joins only
/// when its slot clears too; otherwise the row stack drop-guards with the
/// honest `+N MORE PARTITIONS` note (the ledger grammar).
pub fn section_plan(rect_h: f32, row_count: usize) -> SectionPlan {
    // Degenerate rects draw nothing at all (never spill into the band below).
    if rect_h < MIN_SECTION_H {
        return SectionPlan {
            rows: 0,
            note: None,
            drawn_bottom: 0.0,
        };
    }
    if row_count == 0 {
        let note = (HEADER_RULE_Y + NOTE_SLOT <= rect_h).then(|| FILTER_NOTE.to_owned());
        return SectionPlan {
            rows: 0,
            drawn_bottom: HEADER_RULE_Y + usize::from(note.is_some()) as f32 * NOTE_SLOT,
            note,
        };
    }
    let last_rule = ROW_RULE_BASE + (row_count as f32 - 1.0) * ROW_PITCH;
    // Every row's rule clears the rect: draw them all; the filter note
    // joins iff its slot clears too (space degrades per-field, never
    // silently clips a row that fits — QW3).
    if last_rule <= rect_h {
        let note = (last_rule + NOTE_SLOT <= rect_h).then(|| FILTER_NOTE.to_owned());
        return SectionPlan {
            rows: row_count,
            drawn_bottom: last_rule + usize::from(note.is_some()) as f32 * NOTE_SLOT,
            note,
        };
    }
    // Drop guard: rows whose rule + note slot clear the rect, then the
    // honest `+N MORE PARTITIONS` note (the ledger `+N MORE ROWS` grammar).
    let avail = rect_h - NOTE_SLOT - ROW_RULE_BASE;
    let vis = if avail < 0.0 {
        0
    } else {
        (avail / ROW_PITCH).floor() as usize + 1
    };
    let dropped = row_count - vis;
    let note = (vis > 0 || rect_h >= HEADER_RULE_Y + NOTE_SLOT)
        .then(|| format!("+{dropped} {PARTS_DROPPED}"));
    let rule = if vis > 0 {
        ROW_RULE_BASE + (vis as f32 - 1.0) * ROW_PITCH
    } else {
        HEADER_RULE_Y
    };
    SectionPlan {
        rows: vis,
        drawn_bottom: rule + usize::from(note.is_some()) as f32 * NOTE_SLOT,
        note,
    }
}

/// Usage-fill width in px for `pct` on a `track_w` track (clamped).
pub fn bar_fill_width(pct: f32, track_w: f32) -> f32 {
    track_w * (pct.clamp(0.0, 100.0) / 100.0)
}

/// The row's fill + label ink: [`theme::ERROR`] at or above
/// [`CRITICAL_USAGE_PCT`], white otherwise (the r2 red discipline).
pub fn row_ink(row: &PartitionRow) -> Color32 {
    if row.critical {
        theme::ERROR
    } else {
        theme::PRIMARY
    }
}

// ── FU6: the `ANALYZE USAGE` trigger (E14 T1) ─────────────────────────────

/// The disk's primary mount: the **largest** mounted partition (ties →
/// the first in LBA order), the "where did the space go" target of the
/// `ANALYZE USAGE` trigger — scan root = that mount point (E14 §2 T1).
/// `None` when no partition is mounted: the chip hides and the disk
/// degrades per-field, never blocks (E14 §2).
pub fn analyze_target<'a>(
    disk: &'a PhysicalDisk,
    usage: &'a [PartitionUsage],
) -> Option<(&'a str, &'a str)> {
    let mut best: Option<(&DiskPartition, &str)> = None;
    for part in &disk.partitions {
        let Some(mount) = usage
            .iter()
            .find(|u| u.name == part.name)
            .and_then(|u| u.mount.as_deref())
            .map(str::trim)
            .filter(|m| !m.is_empty())
        else {
            continue;
        };
        if best.is_none_or(|(b, _)| part.size_bytes > b.size_bytes) {
            best = Some((part, mount));
        }
    }
    best.map(|(part, mount)| (part.name.as_str(), mount))
}

/// The chip label: `ANALYZE USAGE · <MOUNT>` in upper-case micro-caps
/// (the r2 chrome grammar). PA5 DD-2: the root mount renders as the word
/// `ROOT` — a trailing `· /` read as a truncated key hint at 1:1.
pub fn analyze_chip_label(mount: &str) -> String {
    if mount == "/" {
        return "ANALYZE USAGE · ROOT".to_owned();
    }
    format!("ANALYZE USAGE · {}", mount.to_uppercase())
}

/// The chip rect: right-anchored at `right_x`, centered on `cy`
/// (measure-then-paint; shared by the painter and the tests).
pub fn analyze_chip_rect(ctx: &egui::Context, right_x: f32, cy: f32, label: &str) -> Rect {
    let text_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), label);
    let w = ANALYZE_CHIP_PAD_X * 2.0 + text_w;
    Rect::from_min_max(
        Pos2::new(right_x - w, cy - ANALYZE_CHIP_H / 2.0),
        Pos2::new(right_x, cy + ANALYZE_CHIP_H / 2.0),
    )
}

/// FU6: the trigger chip's resolved rect + the mount point it scans, for
/// a section `rect` — right-anchored in the header band on the percent
/// column grid (the painter and the interaction tests share this one
/// math). `None` when nothing is mounted or the chip does not fit the
/// header (narrow viewports degrade, never block — E14 §2).
pub fn analyze_chip_for(
    ctx: &egui::Context,
    rect: Rect,
    disk: &PhysicalDisk,
    usage: &[PartitionUsage],
) -> Option<(Rect, String)> {
    let (_, mount) = analyze_target(disk, usage)?;
    let label = analyze_chip_label(mount);
    let anchor = (rect.min.x + PCT_X).min(rect.max.x);
    let chip = analyze_chip_rect(ctx, anchor, rect.min.y + HEADER_CY, &label);
    (chip.min.x >= rect.min.x).then_some((chip, mount.to_owned()))
}

/// Paints the partition-map section into the body `rect` and returns the
/// `ANALYZE USAGE` trigger's clicked mount point (FU6 / E14 T1 — the only
/// interactive element of the section; the rows stay pure painter code).
pub fn paint_partitions(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
) -> Option<String> {
    let left = rect.min.x;

    // Section header + rule.
    {
        let ctx = ui.ctx();
        let painter = ui.painter();
        label_node(ctx, "PARTITIONS");
        painter.text(
            Pos2::new(left, rect.min.y + HEADER_CY),
            Align2::LEFT_CENTER,
            "PARTITIONS",
            theme::exo_bold(theme::TAG_SIZE),
            theme::INK_DIM,
        );
        painter.hline(
            (left)..=(rect.max.x),
            rect.min.y + HEADER_RULE_Y,
            Stroke::new(1.0, theme::HAIRLINE),
        );
    }
    // FU6: the `ANALYZE USAGE` trigger — right-anchored in the header,
    // scoped to the disk's primary mount; hidden when nothing is mounted
    // or the header is too narrow to fit the chip (degrade, never block).
    // The click sense is allocated before the ctx/painter re-acquire (the
    // house borrow-clean idiom: allocate first, paint after).
    let mut analyzed = None;
    if let Some((chip, mount)) = analyze_chip_for(ui.ctx(), rect, view.disk, view.usage) {
        let label = analyze_chip_label(&mount);
        let resp = ui
            .allocate_rect(chip, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let ink = if resp.hovered() {
            theme::PRIMARY
        } else {
            theme::INK_SUB
        };
        let ctx = ui.ctx();
        let painter = ui.painter();
        painter.rect_stroke(
            chip,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, ink),
            StrokeKind::Middle,
        );
        label_node(ctx, &label);
        painter.text(
            chip.center(),
            Align2::CENTER_CENTER,
            &label,
            theme::exo(theme::MICRO_SIZE),
            ink,
        );
        if resp.clicked() {
            analyzed = Some(mount);
        }
    }

    let painter = ui.painter();
    // Rows: name · mount, size · fs, usage track + percent — drop-guarded
    // by the section plan (QW3: nothing paints past the section rect).
    let rows = partition_rows(view.disk, view.usage);
    let plan = section_plan(rect.height(), rows.len());
    let rows_top = rect.min.y + HEADER_RULE_Y + ROWS_LEAD;
    let barred = rect.width() >= MIN_BARRED_WIDTH;
    let mut last_rule_y = rect.min.y + HEADER_RULE_Y;
    for (i, row) in rows.iter().take(plan.rows).enumerate() {
        let cy = rows_top + ROW_CY_LEAD + i as f32 * ROW_PITCH;
        paint_row(ui, rect, row, cy, barred);
        last_rule_y = cy + ROW_RULE_DY;
        painter.hline(
            (left)..=(left + PCT_X),
            last_rule_y,
            Stroke::new(1.0, theme::HAIRLINE),
        );
    }

    // Bottom note slot: the filter disclosure or the `+N MORE PARTITIONS`
    // drop guard (the plan picks one; `None` = its slot does not clear).
    if let Some(note) = &plan.note {
        label_node(ui.ctx(), note);
        painter.text(
            Pos2::new(left, last_rule_y + FOOTNOTE_DY),
            Align2::LEFT_CENTER,
            note,
            theme::exo(theme::TAG_SIZE),
            theme::INK_DIM,
        );
    }
    analyzed
}

/// One partition row: the two text columns, the sharp usage track and
/// the right-aligned percent label.
fn paint_row(ui: &egui::Ui, rect: Rect, row: &PartitionRow, cy: f32, barred: bool) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let left = rect.min.x;
    // `<short> · <mount>` — the r2 row-name grammar.
    let name = format!("{} · {}", row.short, row.mount);
    label_node(ctx, &name);
    painter.text(
        Pos2::new(left, cy),
        Align2::LEFT_CENTER,
        &name,
        theme::exo_medium(theme::VALUE_SIZE),
        theme::PRIMARY,
    );
    // `<size> · <fs>` meta column.
    label_node(ctx, &row.meta);
    painter.text(
        Pos2::new(left + META_X, cy),
        Align2::LEFT_CENTER,
        &row.meta,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    if !barred {
        return;
    }
    // Sharp usage track: `#333333` body, white (or `#c40606`) fill.
    let track = Rect::from_min_size(
        Pos2::new(left + BAR_X, cy - BAR_H / 2.0),
        Vec2::new(BAR_W, BAR_H),
    );
    painter.rect_filled(track, theme::RADIUS_SHARP, theme::HAIRLINE);
    let ink = row_ink(row);
    if let Some(pct) = row.usage_pct {
        let fill = Rect::from_min_size(track.min, Vec2::new(bar_fill_width(pct, BAR_W), BAR_H));
        painter.rect_filled(fill, theme::RADIUS_SHARP, ink);
    }
    // Right-aligned percent label (dim `—` without a usage story).
    let label = row
        .usage_pct
        .map(|p| format!("{:.0}%", p))
        .unwrap_or_else(format::em_dashes);
    let label_ink = if row.usage_pct.is_some() {
        ink
    } else {
        theme::INK_DIM
    };
    label_node(ctx, &label);
    painter.text(
        Pos2::new(left + PCT_X, cy),
        Align2::RIGHT_CENTER,
        &label,
        theme::exo(theme::LABEL_SIZE),
        label_ink,
    );
}
