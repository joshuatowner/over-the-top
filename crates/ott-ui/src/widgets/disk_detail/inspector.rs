//! DD3 Selected Partition Inspector — the full-width `#282828` card that
//! sits directly beneath the tab-merged Space Map (Option A1 seamless tab
//! merge): the map's selected tile merges flush into this card — its fill
//! extends to the card's `#4D4D4D` top rule, masked under the tile so tile
//! + card read as one continuous surface (zero stem, zero bump).
//!
//! Grammar (rectilinear, strict monochrome):
//! - **Top row:** status square (`#c40606` ONLY at ≥ 90 % usage, else white
//!   / dim) + bold `<PART> · <MOUNT/LABEL>` + dim `<FS> · <SIZE>`, and the
//!   right-aligned clickable `FILE USAGE ↗` action chip (shown only when the
//!   partition has a mount point; its click is the File Usage shell's launch
//!   trigger, E14 T1 — [`super::render`] hands the mount back).
//! - **Left column (48 %):** `CAPACITY` label, big `%` (`#c40606` at ≥ 90 %),
//!   `<used> used of <total>`, the 9 px usage bar, `USED` / `FREE` captions
//!   and the honest warning slot — `HIGH USAGE · ABOVE 90% THRESHOLD` in
//!   `#c40606` at ≥ 90 %, dim `UNMOUNTED` / `—` when degraded.
//! - **Right column (52 %):** KV rows — DEVICE, MOUNT POINT, FILESYSTEM, SIZE, START SECTOR.
//!
//! Used/free bytes derive from the joined usage percent (never fabricated);
//! every missing field degrades per-field to a dim `—` (E09 §5 rule 1).
//! Red discipline: `theme::ERROR` only at ≥ 90 % usage.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::{PartitionUsage, PhysicalDisk};

use crate::{format, theme, widgets::processes};

use super::{
    label_node,
    ledger::{self, LedgerRow},
    partitions,
};

/// Inspector card height (top row + the taller of the two columns).
pub const INSPECTOR_H: f32 = 200.0;
/// Inner side pads of the card.
const PAD_X: f32 = 12.0;
/// Top-row baseline + status square side.
const TOP_ROW_CY: f32 = 18.0;
const SQ: f32 = 8.0;
/// Content top below the card top (top row + breathing room).
const CONTENT_TOP: f32 = 40.0;
/// Left column share of the inner width (the task's 48 % / 52 % split).
const LEFT_FRAC: f32 = 0.48;
/// Gutter each side of the column divider.
const COL_GAP: f32 = 14.0;
/// Left-column baselines from the card top.
const CAP_LABEL_CY: f32 = CONTENT_TOP + 4.0;
const USED_LINE_CY: f32 = CONTENT_TOP + 30.0;
const BAR_CY: f32 = CONTENT_TOP + 44.0;
const BAR_H: f32 = 9.0;
const CAPTION_CY: f32 = CONTENT_TOP + 62.0;
const WARN_CY: f32 = CONTENT_TOP + 80.0;
/// Right-column KV rhythm (first baseline + pitch + rule drop).
const KV_LEAD: f32 = 6.0;
const KV_PITCH: f32 = 30.0;
const KV_RULE_DY: f32 = 13.0;
/// The `FILE USAGE ↗` action chip (height + inner x pads).
const BTN_H: f32 = 22.0;
const BTN_PAD_X: f32 = 10.0;
/// The action chip + warning-slot copy (mock verbatim).
pub const FILE_USAGE: &str = "FILE USAGE ↗";
const HIGH_USAGE: &str = "HIGH USAGE · ABOVE 90% THRESHOLD";

// ── DD3: the pure inspector contract ────────────────────────────────────────

/// One resolved Selected Partition Inspector model (pure data — the painter
/// stays dumb and the contract stays unit-testable).
#[derive(Debug, Clone, PartialEq)]
pub struct InspectorModel {
    /// Partition device name (`nvme0n1p5`).
    pub name: String,
    /// Short display label (`p5`, `EFI`, `MSR`, `SWAP`).
    pub label: String,
    /// Capacity in bytes (0 = unreadable, degrades to `—`).
    pub size_bytes: u64,
    /// LBA start offset in 512-B sectors.
    pub start_sector: u64,
    /// Mount point (`None` = unmounted/unreadable).
    pub mount: Option<String>,
    /// Filesystem type (`None` = unknown).
    pub fs: Option<String>,
    /// Joined used percent (clamped 0..=100); `None` = no story.
    pub usage_pct: Option<f32>,
    /// `true` paints the red story (≥ [`super::CRITICAL_USAGE_PCT`]).
    pub critical: bool,
    /// DF5: GPT partition name (sysfs `PARTNAME`); `None` when unknown.
    pub partname: Option<String>,
    /// DF5: UDisks2 volume label (`Block.IdLabel`); `None` when unknown.
    pub fs_label: Option<String>,
}

/// Trimmed non-empty field (`None` when missing/blank — E09 §5 rule 1).
fn field(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|t| !t.is_empty())
}

/// The inspector model for the resolved selection: the pinned (or default)
/// partition joined with its usage row. `dm_mount` is the dm click's
/// `(backing partition, volume mount point)` overlay (Q6) — it rides the
/// selection only while it matches. `None` only when the disk has no
/// partitions at all (the overview then skips the card honestly).
pub fn inspector_model(
    disk: &PhysicalDisk,
    usage: &[PartitionUsage],
    selected: Option<&str>,
    dm_mount: Option<(&str, &str)>,
) -> Option<InspectorModel> {
    let name = partitions::resolve_selection(disk, usage, selected)?;
    let part = disk.partitions.iter().find(|p| p.name == name)?;
    let row = usage.iter().find(|u| u.name == name);
    let usage_pct = row
        .and_then(|u| u.usage_pct)
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 100.0));
    let overlay = dm_mount.filter(|(p, _)| *p == name.as_str());
    let mount = field(row.and_then(|u| u.mount.as_deref()))
        .or_else(|| overlay.and_then(|(_, m)| field(Some(m))));
    Some(InspectorModel {
        name: name.clone(),
        label: partitions::tile_label(disk, part, row),
        size_bytes: part.size_bytes,
        start_sector: part.start_sector,
        mount: mount.map(str::to_owned),
        // DF5: the kernel's live mount fs outranks the cached UDisks2
        // `IdType` enrichment — an unmounted partition shows its real fs.
        fs: field(row.and_then(|u| u.fs_type.as_deref()))
            .or_else(|| field(part.fs_type.as_deref()))
            .map(str::to_owned),
        usage_pct,
        critical: usage_pct.is_some_and(|p| p >= super::CRITICAL_USAGE_PCT),
        partname: part.partname.clone(),
        fs_label: part.fs_label.clone(),
    })
}

/// The top row's bold title: `<PART> · <MOUNT/LABEL>` — the partition token
/// uppercased, the mount point verbatim (a path stays a path). DF5:
/// unmounted, the name slot speaks the best name the host knows — the
/// UDisks2 volume label, else the GPT `PARTNAME`, else the tile label.
pub fn inspector_title(model: &InspectorModel) -> String {
    let part = model.label.to_uppercase();
    match &model.mount {
        Some(mount) => format!("{part} · {mount}"),
        None => {
            let name = model
                .fs_label
                .as_deref()
                .or(model.partname.as_deref())
                .unwrap_or(&model.label);
            format!("{part} · {}", name.to_uppercase())
        }
    }
}

/// The top row's dim meta: `<FS> · <SIZE>` (fs uppercased, binary size;
/// per-field `—` degrade).
pub fn inspector_meta(model: &InspectorModel) -> String {
    let fs = model
        .fs
        .as_deref()
        .map(str::to_uppercase)
        .unwrap_or_else(format::em_dashes);
    let size = if model.size_bytes > 0 {
        format::format_binary_bytes(model.size_bytes)
    } else {
        format::em_dashes()
    };
    format!("{fs} · {size}")
}

/// `(used, free)` bytes derived from the joined percent (saturating — a
/// bogus geometry never underflows); `None` without a usage story.
fn used_free(model: &InspectorModel) -> Option<(u64, u64)> {
    let pct = model.usage_pct?;
    let used = (model.size_bytes as f64 * (pct / 100.0) as f64) as u64;
    let used = used.min(model.size_bytes);
    Some((used, model.size_bytes - used))
}

/// The big capacity readout + ink: `<pct>%` (`#c40606` ONLY at ≥ 90 %),
/// dim `—` without a usage story.
pub fn inspector_big(model: &InspectorModel) -> (String, Color32) {
    match model.usage_pct {
        Some(p) => (format!("{p:.0}%"), partitions::usage_ink(Some(p))),
        None => (format::em_dashes(), theme::INK_DIM),
    }
}

/// The `<used> used of <total>` line + ink (dim `—` without a story).
pub fn inspector_used_line(model: &InspectorModel) -> (String, Color32) {
    match used_free(model) {
        Some((used, free)) => (
            format!(
                "{} used of {}",
                format::format_binary_bytes(used),
                format::format_binary_bytes(used + free)
            ),
            theme::PRIMARY,
        ),
        None => (format::em_dashes(), theme::INK_DIM),
    }
}

/// The `USED` / `FREE` caption pair with ink (dim when degraded).
pub fn inspector_captions(model: &InspectorModel) -> ((String, Color32), (String, Color32)) {
    match used_free(model) {
        Some((used, free)) => (
            (
                format!("USED {}", format::format_binary_bytes(used)),
                theme::PRIMARY,
            ),
            (
                format!("FREE {}", format::format_binary_bytes(free)),
                theme::PRIMARY,
            ),
        ),
        None => (
            (format!("USED {}", format::em_dashes()), theme::INK_DIM),
            (format!("FREE {}", format::em_dashes()), theme::INK_DIM),
        ),
    }
}

/// The honest warning slot: the red `HIGH USAGE` line at ≥ 90 %, dim
/// `UNMOUNTED` when unmounted, dim `—` when mounted without a story, and
/// empty (nothing painted) for a healthy mounted partition.
pub fn inspector_warning(model: &InspectorModel) -> (String, Color32) {
    if model.critical {
        (HIGH_USAGE.to_owned(), theme::ERROR)
    } else if model.mount.is_none() {
        ("UNMOUNTED".to_owned(), theme::INK_DIM)
    } else if model.usage_pct.is_none() {
        (format::em_dashes(), theme::INK_DIM)
    } else {
        (String::new(), theme::PRIMARY)
    }
}

/// The right column's KV rows: `DEVICE`, `MOUNT POINT`, `FILESYSTEM`,
/// `SIZE`, `START SECTOR` — per-field `—` degrade, never fabricated.
pub fn inspector_kv_rows(model: &InspectorModel) -> Vec<LedgerRow> {
    vec![
        LedgerRow {
            key: "DEVICE".to_owned(),
            value: format!("/dev/{}", model.name),
            dim: false,
        },
        LedgerRow {
            key: "MOUNT POINT".to_owned(),
            value: model.mount.clone().unwrap_or_else(format::em_dashes),
            dim: model.mount.is_none(),
        },
        LedgerRow {
            key: "FILESYSTEM".to_owned(),
            value: model.fs.clone().unwrap_or_else(format::em_dashes),
            dim: model.fs.is_none(),
        },
        LedgerRow {
            key: "SIZE".to_owned(),
            value: if model.size_bytes > 0 {
                format::format_binary_bytes(model.size_bytes)
            } else {
                format::em_dashes()
            },
            dim: model.size_bytes == 0,
        },
        LedgerRow {
            key: "START SECTOR".to_owned(),
            value: format!("LBA {}", format::format_thousands(model.start_sector)),
            dim: false,
        },
    ]
}

// ── DD3: the inspector painter ──────────────────────────────────────────────

/// Paints the Selected Partition Inspector into `rect` and returns the
/// clicked mount point when the `FILE USAGE ↗` chip fires (E14 T1 — the app
/// layer launches the File Usage shell from it). `selected_span` is the
/// selected Space Map tile's body rect: the card's top rule is masked under
/// it so the A1 tab merge reads as one continuous surface.
pub fn paint_inspector(
    ui: &mut egui::Ui,
    rect: Rect,
    model: &InspectorModel,
    selected_span: Option<Rect>,
) -> Option<String> {
    // Q5: the merged frame — fill first, then the perimeter in one 1 px
    // GUIDE_PRIMARY ink (the A1 mock's card perimeter = the tile's wall
    // color). The top rule reaches each wall column, the tile fill masking
    // it strictly between them. The right wall snaps one pixel inside the
    // rect: centered on `rect.max.x` it would fall outside the clip.
    {
        let painter = ui.painter();
        painter.rect_filled(rect, theme::RADIUS_SHARP, theme::CARD_SELECTED);
        let rule = Stroke::new(1.0, theme::GUIDE_PRIMARY);
        match selected_span {
            Some(span) => {
                painter.hline((rect.min.x)..=(span.min.x + 1.0), rect.min.y, rule);
                painter.hline((span.max.x - 1.0)..=(rect.max.x), rect.min.y, rule);
            }
            None => {
                painter.hline((rect.min.x)..=(rect.max.x), rect.min.y, rule);
            }
        }
        painter.vline(rect.min.x, rect.min.y..=rect.max.y, rule);
        painter.vline(rect.max.x - 1.0, rect.min.y..=rect.max.y, rule);
        painter.hline((rect.min.x)..=(rect.max.x), rect.max.y, rule);
    }
    let opened = opened_mount(ui, rect, model);
    let painter = ui.painter();
    paint_top_row(painter, rect, model);
    paint_capacity_column(painter, rect, model);
    // Column divider + the right KV column.
    let div_x = rect.min.x + PAD_X + (rect.width() - 2.0 * PAD_X) * LEFT_FRAC;
    painter.vline(
        div_x,
        (rect.min.y + CONTENT_TOP)..=(rect.max.y - 10.0),
        Stroke::new(1.0, theme::HAIRLINE),
    );
    let kv_rect = Rect::from_min_max(
        Pos2::new(div_x + COL_GAP, rect.min.y + CONTENT_TOP),
        Pos2::new(rect.max.x - PAD_X, rect.max.y),
    );
    for (i, row) in inspector_kv_rows(model).iter().enumerate() {
        let cy = rect.min.y + CONTENT_TOP + KV_LEAD + i as f32 * KV_PITCH;
        ledger::paint_kv_row(painter, kv_rect, cy, row, KV_RULE_DY);
    }
    opened
}

/// The top row: status square + bold title + dim meta (the `FILE USAGE ↗`
/// chip is allocated/painted by [`opened_mount`]).
fn paint_top_row(painter: &egui::Painter, rect: Rect, model: &InspectorModel) {
    let ctx = painter.ctx();
    let status_ink = if model.critical {
        theme::ERROR
    } else if model.mount.is_some() {
        theme::PRIMARY
    } else {
        theme::INK_DIM
    };
    let sq = Rect::from_min_size(
        Pos2::new(rect.min.x + PAD_X, rect.min.y + TOP_ROW_CY - SQ / 2.0),
        Vec2::splat(SQ),
    );
    painter.rect_filled(sq, theme::RADIUS_SHARP, status_ink);
    let title = inspector_title(model);
    let title_font = theme::exo_bold(theme::LABEL_SIZE);
    label_node(ctx, &title);
    painter.text(
        Pos2::new(rect.min.x + PAD_X + SQ + 8.0, rect.min.y + TOP_ROW_CY),
        Align2::LEFT_CENTER,
        &title,
        title_font.clone(),
        theme::PRIMARY,
    );
    let meta = inspector_meta(model);
    label_node(ctx, &meta);
    painter.text(
        Pos2::new(
            rect.min.x + PAD_X + SQ + 8.0 + processes::measure(ctx, title_font, &title) + 12.0,
            rect.min.y + TOP_ROW_CY,
        ),
        Align2::LEFT_CENTER,
        &meta,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}

/// The left column: CAPACITY label + big %, used-of-total line, 9 px usage
/// bar, USED/FREE captions and the honest warning slot.
fn paint_capacity_column(painter: &egui::Painter, rect: Rect, model: &InspectorModel) {
    let ctx = painter.ctx();
    let div_x = rect.min.x + PAD_X + (rect.width() - 2.0 * PAD_X) * LEFT_FRAC;
    let lx0 = rect.min.x + PAD_X;
    let lx1 = div_x - COL_GAP;
    label_node(ctx, "CAPACITY");
    painter.text(
        Pos2::new(lx0, rect.min.y + CAP_LABEL_CY),
        Align2::LEFT_CENTER,
        "CAPACITY",
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    let (big, big_ink) = inspector_big(model);
    label_node(ctx, &big);
    painter.text(
        Pos2::new(lx1, rect.min.y + CAP_LABEL_CY),
        Align2::RIGHT_CENTER,
        &big,
        theme::exo_bold(theme::HERO_SIZE),
        big_ink,
    );
    let (line, line_ink) = inspector_used_line(model);
    label_node(ctx, &line);
    painter.text(
        Pos2::new(lx0, rect.min.y + USED_LINE_CY),
        Align2::LEFT_CENTER,
        &line,
        theme::exo(theme::LABEL_SIZE),
        line_ink,
    );
    // The 9 px usage track: hairline body, white/red fill, honest empty
    // track without a story.
    let track = Rect::from_min_size(
        Pos2::new(lx0, rect.min.y + BAR_CY),
        Vec2::new(lx1 - lx0, BAR_H),
    );
    painter.rect_filled(track, theme::RADIUS_SHARP, theme::HAIRLINE);
    if let Some(p) = model.usage_pct {
        let fill = Rect::from_min_size(
            track.min,
            Vec2::new(partitions::bar_fill_width(p, track.width()), BAR_H),
        );
        painter.rect_filled(fill, theme::RADIUS_SHARP, partitions::usage_ink(Some(p)));
    }
    let ((used_cap, used_ink), (free_cap, free_ink)) = inspector_captions(model);
    label_node(ctx, &used_cap);
    painter.text(
        Pos2::new(lx0, rect.min.y + CAPTION_CY),
        Align2::LEFT_CENTER,
        &used_cap,
        theme::exo(theme::MICRO_SIZE),
        used_ink,
    );
    label_node(ctx, &free_cap);
    painter.text(
        Pos2::new(lx1, rect.min.y + CAPTION_CY),
        Align2::RIGHT_CENTER,
        &free_cap,
        theme::exo(theme::MICRO_SIZE),
        free_ink,
    );
    let (warn, warn_ink) = inspector_warning(model);
    if !warn.is_empty() {
        label_node(ctx, &warn);
        painter.text(
            Pos2::new(lx0, rect.min.y + WARN_CY),
            Align2::LEFT_CENTER,
            &warn,
            theme::exo(theme::MICRO_SIZE),
            warn_ink,
        );
    }
}

/// The `FILE USAGE ↗` chip's rect (pure geometry — the painter and the
/// DD5 click-pin interaction test share this one math so the click
/// target can never drift from the painted chip).
pub fn file_usage_chip(ctx: &egui::Context, rect: Rect) -> Rect {
    let font = theme::exo(theme::MICRO_SIZE);
    let w = processes::measure(ctx, font, FILE_USAGE) + 2.0 * BTN_PAD_X;
    Rect::from_min_size(
        Pos2::new(
            rect.max.x - PAD_X - w,
            rect.min.y + TOP_ROW_CY - BTN_H / 2.0,
        ),
        Vec2::new(w, BTN_H),
    )
}

/// The `FILE USAGE ↗` chip (mounted partitions only): framed chip, border
/// brightens on hover, click hands the mount point back to the app layer.
fn opened_mount(ui: &mut egui::Ui, rect: Rect, model: &InspectorModel) -> Option<String> {
    let mount = model.mount.clone()?;
    let chip = file_usage_chip(ui.ctx(), rect);
    let font = theme::exo(theme::MICRO_SIZE);
    // Click sense first (house borrow-clean idiom: allocate, then paint).
    let resp = ui
        .allocate_rect(chip, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let ctx = ui.ctx();
    let painter = ui.painter();
    let border = if resp.hovered() {
        theme::PRIMARY
    } else {
        theme::GUIDE_PRIMARY
    };
    painter.rect_stroke(
        chip,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, border),
        StrokeKind::Middle,
    );
    label_node(ctx, FILE_USAGE);
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        FILE_USAGE,
        font,
        theme::PRIMARY,
    );
    if resp.clicked() {
        return Some(mount);
    }
    None
}
