//! DD4 5-cell stat row — the honest-% ledger strip under the hero band
//! (`disk_detail_*_1120x720.png` r2 design decision 2: every percentage
//! carries its heuristic provenance).
//!
//! Five evenly-pitched cells, each with a dim micro-cap label, a bold
//! value, a `#9A9A9A` provenance line and a `#5C5C5C` source note,
//! split by `#333333` hairline dividers. Cell content branches on the
//! drive story: NVMe disks carry the typed SMART/Health-log cells
//! (`NVMe LIFE 97% (100 − %USED)`, `DATA WRITTEN`, `AVAILABLE SPARE`),
//! ATA SSDs the wear/bad-sector cells (`WEAR ATTR 96%
//! (VENDOR NORMALIZED)`, `BAD SECTORS`, `SMART SOURCE`), and the
//! rotational HDD the sysfs-proven `ROTATIONAL YES (SYSFS · QUEUE)` —
//! live even while the SMART snapshot is `Unavailable` (per-field
//! degrade, never per-view, E10 §5 rule 1). Every missing field renders
//! a dim `—` with its honest source, never a blank or a guess.

use eframe::egui::{Align2, Pos2, Rect, Stroke};
use ott_core::{
    Bus, DiskClass, HealthSource, PhysicalDisk, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

use crate::{format, theme};

use super::{label_node, DiskDetailView};

/// Cell baselines on the 112px stat band (label / value / source /
/// note) — the r2's four-line cell rhythm, scaled to the theme ramp.
const LABEL_CY: f32 = 26.0;
const VALUE_CY: f32 = 56.0;
const SOURCE_CY: f32 = 80.0;
const NOTE_CY: f32 = 98.0;
/// Cell divider span inside the band (the r2's `#333333` hairlines).
const DIVIDER_TOP: f32 = 10.0;
const DIVIDER_BOTTOM: f32 = 102.0;
/// NVMe SMART/Health-log data-unit size: 1000 × 512 B per the spec.
/// The r2 source line's `× 32 MiB` claim is a doc artifact (41,233,344
/// × 32 MiB ≠ its own 20.5 TiB hero) — the honest spec unit renders
/// the §6 mock as 19.2 TiB (the E06 mA×mV precedent: artifacts get
/// corrected in code, never copied). Shared with the DD5 ledger's
/// `DATA WRITTEN` row so both read the same honest unit.
pub const NVME_UNIT_BYTES: u64 = 512_000;

/// One resolved stat cell (pure data — the painter stays dumb and the
/// contract stays unit-testable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatCell {
    /// Dim micro-cap cell label (`NVMe LIFE`, `TEMPERATURE`, …).
    pub label: String,
    /// Bold value readout (`97%`, `38°C`, `—`).
    pub value: String,
    /// `true` paints the value dim (`#5C5C5C`): a degraded field.
    pub dim: bool,
    /// `#9A9A9A` provenance line (`(100 − %USED)`, `(HWMON)`, …).
    pub source: String,
    /// `#5C5C5C` source note (`SMART/HEALTH LOG · UDISKS2`, …).
    pub note: String,
}

impl StatCell {
    fn new(label: &str, value: String, dim: bool, source: &str, note: &str) -> Self {
        Self {
            label: label.to_owned(),
            value,
            dim,
            source: source.to_owned(),
            note: note.to_owned(),
        }
    }
}

/// The em-dash placeholder for a degraded field.
fn dash() -> String {
    format::em_dashes()
}

/// The honest per-reason gap phrase (DF2 §3.1): a degraded cell never
/// claims a blanket "SMART UNAVAILABLE" when the real story is this
/// build's missing client (or a stopped daemon) — the wording matches
/// what the hero meta + ledger status lines say. Shared with the DD1
/// top band's temperature-cell degrade ([`super::hero::temp_cell`]).
pub fn gap_phrase(smart: &SmartSnapshot) -> &'static str {
    match smart.status {
        SmartHealth::Unavailable(SmartUnavailableReason::NoClient) => "NO SMART CLIENT IN BUILD",
        SmartHealth::Unavailable(SmartUnavailableReason::NoUdisks) => "UDISKSD NOT RUNNING",
        _ => "SMART UNAVAILABLE",
    }
}

/// Resolves the five stat cells for one disk + SMART snapshot.
pub fn stat_cells(smart: &SmartSnapshot, disk: &PhysicalDisk) -> [StatCell; 5] {
    [
        cell_health(smart, disk),
        cell_temp(smart, disk),
        cell_power(smart),
        cell_written(smart, disk),
        cell_source(smart, disk),
    ]
}

/// Cell 1 — the health percentage with its provenance (r2 design
/// decision 2): `NVMe LIFE 97% (100 − %USED)` for the NVMe log,
/// `WEAR ATTR 96% (VENDOR NORMALIZED)` for the ATA wear attribute, and
/// the honest `— (NO % ON HDD)` / `— (NO % SOURCE)` degrade when no
/// trustworthy percentage exists.
fn cell_health(smart: &SmartSnapshot, disk: &PhysicalDisk) -> StatCell {
    match (smart.health_pct, smart.health_source) {
        (Some(pct), HealthSource::NvmePctUsed) => StatCell::new(
            "NVMe LIFE",
            format!("{pct}%"),
            false,
            "(100 − %USED)",
            "SMART/HEALTH LOG · UDISKS2",
        ),
        (Some(pct), HealthSource::AtaWearAttr) => StatCell::new(
            "WEAR ATTR",
            format!("{pct}%"),
            false,
            "(VENDOR NORMALIZED)",
            "SMART ATTR · UDISKS2",
        ),
        _ if disk.disk_class == DiskClass::Hdd => StatCell::new(
            "HEALTH",
            dash(),
            true,
            "(NO % ON HDD)",
            "ATA HDD: NO TRUSTWORTHY %",
        ),
        _ => StatCell::new("HEALTH", dash(), true, "(NO % SOURCE)", gap_phrase(smart)),
    }
}

/// Cell 2 — composite temperature: NVMe from the unprivileged hwmon
/// sysfs (filled at the provider seam, DF3), ATA from SMART attr
/// `0xC2`; a dim `—` with the honest per-reason gap note when neither
/// source reports (DF2 §3.1 — never a blanket misleading claim).
fn cell_temp(smart: &SmartSnapshot, disk: &PhysicalDisk) -> StatCell {
    match smart.temp_c {
        Some(t) if disk.bus == Bus::Nvme => StatCell::new(
            "TEMPERATURE",
            format!("{t}°C"),
            false,
            "(HWMON)",
            "NVMe COMPOSITE · TEMP1_INPUT",
        ),
        Some(t) => StatCell::new(
            "TEMPERATURE",
            format!("{t}°C"),
            false,
            "(SMART · ATA)",
            &format!("ATTR 0xC2 RAW {t}"),
        ),
        _ => StatCell::new(
            "TEMPERATURE",
            dash(),
            true,
            &format!("({})", gap_phrase(smart)),
            if disk.disk_class == DiskClass::Hdd {
                "SYSFS EXPOSES NO TEMP"
            } else {
                gap_phrase(smart)
            },
        ),
    }
}

/// Cell 3 — power-on hours + cycle count (the slow 60s-polled fields),
/// degrading per-field when either is missing.
fn cell_power(smart: &SmartSnapshot) -> StatCell {
    match (smart.power_on_hours, smart.power_cycle_count) {
        (Some(h), Some(c)) => StatCell::new(
            "POWER-ON",
            format!("{} h", format::format_thousands(u64::from(h))),
            false,
            &format!("{} CYCLES", format::format_thousands(u64::from(c))),
            "SLOW FIELD · 60 S POLL",
        ),
        _ => StatCell::new(
            "POWER-ON",
            smart
                .power_on_hours
                .map(|h| format!("{} h", format::format_thousands(u64::from(h))))
                .unwrap_or_else(dash),
            smart.power_on_hours.is_none(),
            &smart
                .power_cycle_count
                .map(|c| format!("{} CYCLES", format::format_thousands(u64::from(c))))
                .unwrap_or_else(|| format!("({})", gap_phrase(smart))),
            "POH · ATTR 0x09",
        ),
    }
}

/// Cell 4 — NVMe lifetime data written vs the ATA bad-sector sum
/// (UDisks `NumBadSectors` = pending + reallocated).
fn cell_written(smart: &SmartSnapshot, disk: &PhysicalDisk) -> StatCell {
    if disk.bus == Bus::Nvme {
        match smart.data_units_written {
            Some(units) => StatCell::new(
                "DATA WRITTEN",
                format::format_binary_bytes(units.saturating_mul(NVME_UNIT_BYTES)),
                false,
                &format!("{} × 512 kB", format::format_thousands(units)),
                "LIFETIME UNITS WRITTEN",
            ),
            _ => StatCell::new(
                "DATA WRITTEN",
                dash(),
                true,
                &format!("({})", gap_phrase(smart)),
                "NVMe SMART LOG",
            ),
        }
    } else {
        match (smart.reallocated_sectors, smart.pending_sectors) {
            (Some(r), Some(p)) => StatCell::new(
                "BAD SECTORS",
                format::format_thousands(r.saturating_add(p)),
                false,
                &format!(
                    "REALLOC {} · PENDING {}",
                    format::format_thousands(r),
                    format::format_thousands(p)
                ),
                "UDISKS NUMBADSECTORS",
            ),
            _ => StatCell::new(
                "BAD SECTORS",
                dash(),
                true,
                &format!("({})", gap_phrase(smart)),
                "NUMBADSECTORS (UDISKS)",
            ),
        }
    }
}

/// Cell 5 — the class-confirming cell: NVMe available spare, the
/// sysfs-proven `ROTATIONAL YES/NO` for spinning rust (live even while
/// SMART is down — the r2's honest-sources story), else the ATA SMART
/// source.
fn cell_source(smart: &SmartSnapshot, disk: &PhysicalDisk) -> StatCell {
    if disk.bus == Bus::Nvme {
        match smart.available_spare {
            Some(spare) => StatCell::new(
                "AVAILABLE SPARE",
                format!("{spare}%"),
                false,
                &smart
                    .media_errors
                    .map(|m| format!("MEDIA ERRORS {m}"))
                    .unwrap_or_else(dash),
                if smart.status == ott_core::SmartHealth::Good {
                    "≥ THRESHOLD · NO CAUTION"
                } else {
                    "CHECK SPARE THRESHOLD"
                },
            ),
            _ => StatCell::new(
                "AVAILABLE SPARE",
                dash(),
                true,
                &format!("({})", gap_phrase(smart)),
                "NVMe SMART LOG",
            ),
        }
    } else if disk.rotational == Some(true) {
        StatCell::new(
            "ROTATIONAL",
            "YES".to_owned(),
            false,
            "(SYSFS · QUEUE)",
            "HDD CLASS CONFIRMED",
        )
    } else {
        match smart.status.is_available() {
            true => StatCell::new(
                "SMART SOURCE",
                "UDisks2".to_owned(),
                false,
                "CACHED ≥ 60 S",
                "DRIVE.ATA INTERFACE",
            ),
            false => StatCell::new(
                "SMART SOURCE",
                dash(),
                true,
                &format!("({})", gap_phrase(smart)),
                "UDISKS2 DRIVE.ATA",
            ),
        }
    }
}

/// Paints the 5-cell stat row into `rect` (the [`super::STATS_BAND_H`]
/// band below the hero rule). Pure painter code.
pub fn paint_stats(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let cells = stat_cells(view.smart, view.disk);
    let cell_w = rect.width() / cells.len() as f32;
    for (i, cell) in cells.iter().enumerate() {
        let x = rect.min.x + i as f32 * cell_w;
        if i > 0 {
            painter.vline(
                x,
                (rect.min.y + DIVIDER_TOP)..=(rect.min.y + DIVIDER_BOTTOM),
                Stroke::new(1.0, theme::HAIRLINE),
            );
        }
        // Dim micro-cap label / bold value / provenance / note.
        let value_ink = if cell.dim {
            theme::INK_DIM
        } else {
            theme::PRIMARY
        };
        for (text, cy, font, ink) in [
            (
                cell.label.clone(),
                LABEL_CY,
                theme::exo_bold(theme::TAG_SIZE),
                theme::INK_DIM,
            ),
            (
                cell.value.clone(),
                VALUE_CY,
                theme::exo_bold(theme::HERO_SIZE),
                value_ink,
            ),
            (
                cell.source.clone(),
                SOURCE_CY,
                theme::exo(theme::LABEL_SIZE),
                theme::INK_SUB,
            ),
            (
                cell.note.clone(),
                NOTE_CY,
                theme::exo(theme::TAG_SIZE),
                theme::INK_DIM,
            ),
        ] {
            label_node(ctx, &text);
            painter.text(
                Pos2::new(x + 2.0, rect.min.y + cy),
                Align2::LEFT_CENTER,
                &text,
                font,
                ink,
            );
        }
    }
}
