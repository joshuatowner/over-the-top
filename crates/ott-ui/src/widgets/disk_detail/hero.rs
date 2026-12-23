//! DD4 hero band — the status-first lead of the Disk Deep-Dive surface
//! (`disk_detail_*_1120x720.png` r2 design decision 1: the health chip
//! leads, the percentage is always secondary).
//!
//! One rectilinear band: the disk name in bold caps over its identity
//! subtitle (model · bus · class · size with the exact byte total), the
//! sharp status chip right-anchored (`GOOD` white filled LED,
//! `UNAVAILABLE` dim hollow LED, `FAILING` `#c40606` — E10 §2), and the
//! right-meta line under the chip: the red `SPACE CRIT · <PART> <PCT>%`
//! hint when any partition crosses [`super::CRITICAL_USAGE_PCT`], else
//! the honest §3.1 status line for an unavailable snapshot (DF3), else
//! the SMART source line.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, StrokeKind};
use ott_core::{Bus, DiskClass, SmartHealth};

use crate::{format, theme, widgets::processes};

use super::{label_node, DiskDetailView, CRITICAL_USAGE_PCT};

/// Chip body height (the r2 hero chip's 34px frame).
const CHIP_H: f32 = 34.0;
/// Chip side padding.
const CHIP_PAD_X: f32 = 14.0;
/// Chip LED dot diameter (the r2 `circle r=4`).
const LED_D: f32 = 8.0;
/// Gap between the LED and the chip label.
const LED_GAP: f32 = 8.0;
/// Chip frame stroke (the r2's 1.5px status frame).
const CHIP_STROKE: f32 = 1.5;
/// Name / subtitle / chip / meta baselines on the 96px band.
const NAME_CY: f32 = 30.0;
const SUBTITLE_CY: f32 = 58.0;
const CHIP_TOP: f32 = 12.0;
const META_CY: f32 = 62.0;

/// The chip's visual treatment: frame + label ink, and the LED dot
/// color (`None` = the hollow LED the r2 reserves for
/// [`SmartHealth::Unavailable`] — no story, no filled indicator).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeroChipStyle {
    /// Chip frame stroke color.
    pub frame: Color32,
    /// Label ink color.
    pub ink: Color32,
    /// Filled LED color; `None` paints the hollow LED.
    pub led: Option<Color32>,
}

/// `Bus` → the r2 subtitle word (`NVMe` / `SATA` / …).
pub fn bus_word(bus: Bus) -> &'static str {
    match bus {
        Bus::Nvme => "NVMe",
        Bus::Sata => "SATA",
        Bus::Mmc => "MMC",
        Bus::Virtio => "VIRTIO",
        Bus::Unknown => "UNKNOWN",
    }
}

/// `DiskClass` → the r2 subtitle word (`HDD (rotational)` verbatim for
/// spinning rust — the sysfs-proven class story).
pub fn class_word(class: DiskClass) -> &'static str {
    match class {
        DiskClass::NvmeSsd => "NVMe-SSD",
        DiskClass::Ssd => "SSD",
        DiskClass::Hdd => "HDD (rotational)",
        DiskClass::Unknown => "UNKNOWN",
    }
}

/// The identity subtitle: `MODEL · BUS · CLASS · SIZE (exact bytes)`,
/// joined over the sysfs parts that exist (a missing model simply
/// drops out — per-field degrade, E09 §5 rule 1; the derived bus /
/// class / size words are always honest, even when `UNKNOWN`).
pub fn hero_subtitle(disk: &ott_core::PhysicalDisk) -> String {
    let size = format!(
        "{} ({} B)",
        format::format_binary_bytes(disk.size_bytes),
        format::format_thousands(disk.size_bytes)
    );
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if let Some(model) = disk
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        parts.push(model.to_owned());
    }
    parts.push(bus_word(disk.bus).to_owned());
    parts.push(class_word(disk.disk_class).to_owned());
    parts.push(size);
    parts.join(" · ")
}

/// The status chip: label + P0.1-aligned treatment. `GOOD` is the r2
/// white filled chip; `CAUTION` steps the whole chip down to `#9A9A9A`
/// (filled LED — a story exists, back up now); `FAILING` is
/// [`theme::ERROR`] frame + LED with white ink (ChipTone::Critical
/// grammar — the only red the chip may carry); `UNAVAILABLE` is the dim
/// hollow-LED chip (no story — never an empty hole, E10 §5 rule 1).
pub fn hero_chip(status: &SmartHealth) -> (String, HeroChipStyle) {
    match status {
        SmartHealth::Good => (
            "GOOD".to_owned(),
            HeroChipStyle {
                frame: theme::PRIMARY,
                ink: theme::PRIMARY,
                led: Some(theme::PRIMARY),
            },
        ),
        SmartHealth::Caution => (
            "CAUTION".to_owned(),
            HeroChipStyle {
                frame: theme::INK_SUB,
                ink: theme::INK_SUB,
                led: Some(theme::INK_SUB),
            },
        ),
        SmartHealth::Failing => (
            "FAILING".to_owned(),
            HeroChipStyle {
                frame: theme::ERROR,
                ink: theme::PRIMARY,
                led: Some(theme::ERROR),
            },
        ),
        SmartHealth::Unavailable(_) => (
            "UNAVAILABLE".to_owned(),
            HeroChipStyle {
                frame: theme::INK_SUB,
                ink: theme::INK_SUB,
                led: None,
            },
        ),
    }
}

/// The hero right-meta line + ink (priority, r2 grammar): the red
/// `SPACE CRIT · <PART> <PCT>% (≥90%)` hint when any joined partition
/// usage crosses [`CRITICAL_USAGE_PCT`] (worst wins), else the dim
/// honest §3.1 status line for an unavailable snapshot (DF3: never
/// `REASON: … — SEE SMART PANEL` pointing at an empty panel, never
/// blaming a daemon that may well be running), else the dim SMART
/// source line.
pub fn hero_meta(view: &DiskDetailView<'_>) -> (String, Color32) {
    if let Some((name, pct)) = worst_critical_usage(view) {
        return (
            format!(
                "SPACE CRIT · {} {}% (≥90%)",
                name.to_uppercase(),
                pct.round() as u32
            ),
            theme::ERROR,
        );
    }
    if let SmartHealth::Unavailable(reason) = view.smart.status {
        return (
            format!("SMART: {}", super::unavailable_status(reason)),
            theme::INK_DIM,
        );
    }
    (
        "SMART VIA UDISKS2 · CACHED ≥60 S".to_owned(),
        theme::INK_DIM,
    )
}

/// The worst joined partition at or above [`CRITICAL_USAGE_PCT`]
/// (name, pct); `None` when no partition crosses the red threshold.
/// Only rows the disk's own partition geometry claims can fire — the
/// usage join is host-global, so another disk's partition (or a stale
/// name) must never tell this sheet's story.
pub fn worst_critical_usage<'a>(view: &DiskDetailView<'a>) -> Option<(&'a str, f32)> {
    view.usage
        .iter()
        .filter_map(|row| {
            let pct = row.usage_pct?;
            let joined = view
                .disk
                .partitions
                .iter()
                .any(|part| part.name == row.name);
            (joined && pct >= CRITICAL_USAGE_PCT).then_some((row.name.as_str(), pct))
        })
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

/// The chip rect for `label` right-anchored at the top of `rect`
/// (measure-then-paint; shared by the painter and the tests).
pub fn chip_rect(ctx: &egui::Context, rect: Rect, label: &str) -> Rect {
    let text_w = processes::measure(ctx, theme::exo_bold(theme::VALUE_SIZE), label);
    let w = CHIP_PAD_X * 2.0 + LED_D + LED_GAP + text_w;
    Rect::from_min_max(
        Pos2::new(rect.max.x - w, rect.min.y + CHIP_TOP),
        Pos2::new(rect.max.x, rect.min.y + CHIP_TOP + CHIP_H),
    )
}

/// Paints the hero band into the top [`super::HERO_BAND_H`] of `rect`.
/// Pure painter code — no interactivity.
pub fn paint_hero(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let left = rect.min.x;

    // Disk name + identity subtitle (left).
    let name = view.disk.name.clone();
    label_node(ctx, &name);
    painter.text(
        Pos2::new(left, rect.min.y + NAME_CY),
        Align2::LEFT_CENTER,
        &name,
        theme::exo_bold(theme::HERO_SIZE),
        theme::PRIMARY,
    );
    let subtitle = hero_subtitle(view.disk);
    label_node(ctx, &subtitle);
    painter.text(
        Pos2::new(left, rect.min.y + SUBTITLE_CY),
        Align2::LEFT_CENTER,
        &subtitle,
        theme::exo(theme::VALUE_SIZE),
        theme::INK_SUB,
    );

    // Status chip (right): sharp 1.5px frame, LED dot, bold label.
    let (chip_label, style) = hero_chip(&view.smart.status);
    let chip = chip_rect(ctx, rect, &chip_label);
    painter.rect_stroke(
        chip,
        theme::RADIUS_SHARP,
        Stroke::new(CHIP_STROKE, style.frame),
        StrokeKind::Middle,
    );
    let led_c = Pos2::new(chip.min.x + CHIP_PAD_X + LED_D / 2.0, chip.center().y);
    if let Some(color) = style.led {
        painter.circle_filled(led_c, LED_D / 2.0, color);
    } else {
        painter.circle_stroke(led_c, LED_D / 2.0, Stroke::new(CHIP_STROKE, style.frame));
    }
    label_node(ctx, &chip_label);
    painter.text(
        Pos2::new(chip.min.x + CHIP_PAD_X + LED_D + LED_GAP, chip.center().y),
        Align2::LEFT_CENTER,
        &chip_label,
        theme::exo_bold(theme::VALUE_SIZE),
        style.ink,
    );

    // Right-meta line under the chip.
    let (meta, ink) = hero_meta(view);
    label_node(ctx, &meta);
    painter.text(
        Pos2::new(rect.max.x, rect.min.y + META_CY),
        Align2::RIGHT_CENTER,
        &meta,
        theme::exo(theme::TAG_SIZE),
        ink,
    );
}
