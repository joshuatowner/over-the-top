//! DD5 SMART ledger column — the right column of the deep-dive body
//! (`disk_detail_*_1120x720.png`, right of the `#333333` divider).
//!
//! Three stories, dispatched on the DD3 snapshot (E10 §5 rule 1: the
//! ledger degrades **per-field**, never per-view):
//! - **NVMe health log** (`NVMe SMART / HEALTH LOG`): the typed SMART log
//!   as a nine-row key/value ledger — status, critical warning, percentage
//!   used, derived life, available spare, composite temp, power-on hours,
//!   power cycles, data written — every missing field a dim `—`.
//! - **ATA attribute table** (`ATA SMART ATTRIBUTE TABLE`): the UDisks
//!   `SmartGetAttributes()` rows (ID / ATTRIBUTE / VAL / WRST / THR / RAW)
//!   plus the `DERIVATION & STATE` block (failing attrs, pending +
//!   reallocated sectors) and the `0xAA` NVMe-only footnote — the painter
//!   lives in [`super::ledger_ata`] (line-budget split), dispatched from
//!   [`paint_ledger`] below.
//! - **Collapsed status row** (`Unavailable`): DF3 §3.2 — the r2's
//!   hollow-LED box + install hint is replaced by one calm honest line
//!   (`SMART UNAVAILABLE · <word> · <why>`) over the live sysfs
//!   inventory (+ the live I/O summary row when the ring carries
//!   samples). Its painter lives in [`super::ledger_collapsed`]
//!   (line-budget split), dispatched from [`paint_ledger`] below.
//!
//! Red discipline: strictly monochrome — `#c40606` never fires here (the
//! hero chip carries the only red SMART story, [`SmartHealth::Failing`]).

use eframe::egui::{Align2, Pos2, Rect, Stroke};
use ott_core::{PhysicalDisk, SmartHealth, SmartSnapshot, SmartUnavailableReason};

use crate::{format, theme};

use super::ledger_collapsed;
use super::{hero, label_node, DiskDetailView};

/// Section-header baseline + rule (aligned with the partition column).
const HEADER_CY: f32 = 16.0;
pub(super) const HEADER_RULE_Y: f32 = 28.0;
/// Key/value row rhythm: first baseline + pitch + rule drop (r2's 34px).
const KV_LEAD: f32 = 30.0;
const KV_PITCH: f32 = 34.0;
const KV_RULE_DY: f32 = 13.0;
/// Column titles (r2 verbatim).
const NVME_TITLE: &str = "NVMe SMART / HEALTH LOG";
const ATA_TITLE: &str = "ATA SMART ATTRIBUTE TABLE";
const SMART_TITLE: &str = "SMART";
const GENERIC_TITLE: &str = "SMART HEALTH LOG";

/// One resolved ledger row (pure data — unit-testable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    /// Left key / label (`SMART STATUS`, `PATH`, …).
    pub key: String,
    /// Right value (`GOOD`, `14,203 h`, `—`).
    pub value: String,
    /// `true` paints the value dim (`#5C5C5C`): a degraded field.
    pub dim: bool,
}

impl LedgerRow {
    fn new(key: &str, value: String, dim: bool) -> Self {
        Self {
            key: key.to_owned(),
            value,
            dim,
        }
    }
}

/// `SmartHealth` → the ledger word (the hero chip's label grammar).
fn status_word(status: &SmartHealth) -> String {
    hero::hero_chip(status).0
}

/// Fixed-pitch row baselines (the r2 rhythm): `anchor + lead + i * pitch`.
/// Every row hangs off the section's fixed anchor — never off the previous
/// row's rule (the DD6 fix: the old `last_rule + i * PITCH` accumulation
/// stretched the pitch quadratically and pushed the table's tail off the
/// column into the footer).
pub(super) fn row_cys(anchor: f32, lead: f32, pitch: f32, count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| anchor + lead + i as f32 * pitch)
        .collect()
}

/// Optional count → the ledger value, thousands-separated, with an
/// optional unit suffix (`3 %`, `14,203 h`); `None` degrades to a dim `—`.
fn opt_suffixed(value: Option<u64>, suffix: &str) -> (String, bool) {
    match value {
        Some(v) => {
            let n = format::format_thousands(v);
            (
                if suffix.is_empty() {
                    n
                } else {
                    format!("{n} {suffix}")
                },
                false,
            )
        }
        None => (format::em_dashes(), true),
    }
}

/// `true` = the collapsed `Unavailable` status-row story (E10 §5 rule
/// 1: per-field degrade, view stays live).
pub fn is_collapsed(view: &DiskDetailView<'_>) -> bool {
    matches!(view.smart.status, SmartHealth::Unavailable(_))
}

/// `true` = the ATA attribute-table story (available + non-NVMe + rows).
pub fn is_ata_table(view: &DiskDetailView<'_>) -> bool {
    view.smart.status.is_available()
        && view.disk.bus != ott_core::Bus::Nvme
        && !view.smart.attributes.is_empty()
}

/// The section title for the story (r2 verbatim; an available non-NVMe
/// snapshot without attributes keeps the generic log, never a blank).
pub fn ledger_title(view: &DiskDetailView<'_>) -> &'static str {
    if is_collapsed(view) {
        SMART_TITLE
    } else if is_ata_table(view) {
        ATA_TITLE
    } else if view.disk.bus == ott_core::Bus::Nvme {
        NVME_TITLE
    } else {
        GENERIC_TITLE
    }
}

/// The NVMe/generic health-log rows: the typed SMART log, degrading
/// per-field (every `None` a dim `—`, E10 §5 rule 1).
pub fn health_log_rows(smart: &SmartSnapshot) -> Vec<LedgerRow> {
    let (crit, crit_dim) = opt_suffixed(smart.critical_warning.map(u64::from), "");
    let (used, used_dim) = opt_suffixed(smart.percentage_used.map(u64::from), "%");
    let (spare, spare_dim) = opt_suffixed(smart.available_spare.map(u64::from), "%");
    let (temp, temp_dim) = opt_suffixed(smart.temp_c.map(u64::from), "°C");
    let (poh, poh_dim) = opt_suffixed(smart.power_on_hours.map(u64::from), "h");
    let (cycles, cycles_dim) = opt_suffixed(smart.power_cycle_count.map(u64::from), "");
    let written = smart
        .data_units_written
        .map(|u| format::format_binary_bytes(u.saturating_mul(super::stats::NVME_UNIT_BYTES)));
    let (written, written_dim) = match written {
        Some(v) => (v, false),
        None => (format::em_dashes(), true),
    };
    let units_key = match smart.data_units_written {
        Some(u) => format!("DATA WRITTEN · {} UNITS", format::format_thousands(u)),
        None => "DATA WRITTEN".to_owned(),
    };
    let derived = match smart.percentage_used {
        Some(u) => format!("{} %", 100u8.saturating_sub(u)),
        None => format::em_dashes(),
    };
    vec![
        LedgerRow::new("SMART STATUS", status_word(&smart.status), false),
        LedgerRow::new("CRITICAL WARNING", crit, crit_dim),
        LedgerRow::new("PERCENTAGE USED", used, used_dim),
        LedgerRow::new("DERIVED LIFE (100 − %USED)", derived, used_dim),
        LedgerRow::new("AVAILABLE SPARE", spare, spare_dim),
        LedgerRow::new("COMPOSITE TEMP (HWMON)", temp, temp_dim),
        LedgerRow::new("POWER-ON HOURS", poh, poh_dim),
        LedgerRow::new("POWER CYCLES", cycles, cycles_dim),
        LedgerRow::new(&units_key, written, written_dim),
    ]
}

/// Pre-fail attrs (value below a reported threshold) — the r2
/// `FAILING ATTRS (UDISKS)` derivation.
pub fn failing_attr_count(smart: &SmartSnapshot) -> usize {
    smart
        .attributes
        .iter()
        .filter(|a| a.threshold > 0 && a.value < a.threshold)
        .count()
}

/// The `DERIVATION & STATE` rows: failing attrs + the pending/reallocated
/// sector sum (dim `—` when the backend reports neither).
pub fn derivation_rows(smart: &SmartSnapshot) -> Vec<LedgerRow> {
    let bad = match (smart.reallocated_sectors, smart.pending_sectors) {
        (Some(r), Some(p)) => (format::format_thousands(r.saturating_add(p)), false),
        _ => (format::em_dashes(), true),
    };
    vec![
        LedgerRow::new(
            "FAILING ATTRS (UDISKS)",
            failing_attr_count(smart).to_string(),
            false,
        ),
        LedgerRow::new("PENDING + REALLOCATED SECTORS", bad.0, bad.1),
    ]
}

/// The `LIVE SYSFS INVENTORY` rows (the r2 sdb story: sysfs stays
/// live while SMART is down).
pub fn sysfs_inventory_rows(disk: &PhysicalDisk) -> Vec<LedgerRow> {
    let rotational = match disk.rotational {
        Some(true) => ("1".to_owned(), false),
        Some(false) => ("0".to_owned(), false),
        None => (format::em_dashes(), true),
    };
    let model = disk
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty());
    vec![
        LedgerRow::new("PATH", format!("/sys/block/{}", disk.name), false),
        LedgerRow::new(
            "SIZE",
            format!("{} B", format::format_thousands(disk.size_bytes)),
            false,
        ),
        LedgerRow::new("ROTATIONAL", rotational.0, rotational.1),
        // DD6: sysfs numeric grammar (the r2 `REMOVABLE 0` row) — the
        // Rust `false`/`true` word broke the ledger's 1/0 rhythm.
        LedgerRow::new(
            "REMOVABLE",
            if disk.removable {
                "1".to_owned()
            } else {
                "0".to_owned()
            },
            false,
        ),
        LedgerRow::new(
            "MODEL (SYSFS)",
            model.unwrap_or("—").to_owned(),
            model.is_none(),
        ),
    ]
}

/// `SmartUnavailableReason` → the one-line why for the collapsed
/// status row (honest per-reason story; DF3: the default build's
/// `NoClient` answer names the build, never a running daemon).
pub fn reason_hint(reason: SmartUnavailableReason) -> &'static str {
    match reason {
        SmartUnavailableReason::NoClient => "optional UDisks client not compiled in",
        SmartUnavailableReason::NoUdisks => "UDisks2 D-Bus not present",
        SmartUnavailableReason::NeedRoot => "requires privileged pass-through",
        SmartUnavailableReason::NoSmartSupport => "drive reports no SMART support",
        SmartUnavailableReason::BusUnsupported => "bus cannot carry SMART reads",
        SmartUnavailableReason::DriveAsleep => "drive asleep — polling would wake it",
        SmartUnavailableReason::Timeout => "backend call timed out",
    }
}

/// Paints the ledger column into `rect` (the right column right of the
/// divider). Pure painter code — the DD5 trigger owns interactivity.
pub fn paint_ledger(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    // Section header + rule (column-aligned with the partition column).
    let title = ledger_title(view);
    label_node(ctx, title);
    painter.text(
        Pos2::new(rect.min.x, rect.min.y + HEADER_CY),
        Align2::LEFT_CENTER,
        title,
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + HEADER_RULE_Y,
        Stroke::new(1.0, theme::HAIRLINE),
    );

    if is_collapsed(view) {
        ledger_collapsed::paint_collapsed(ui, rect, view);
    } else if is_ata_table(view) {
        super::ledger_ata::paint_ata_table(ui, rect, view);
    } else {
        paint_kv_rows(ui, rect, &health_log_rows(view.smart));
    }
}

/// One key/value row: dim key left, value right (dim when degraded), with
/// the row rule `rule_dy` below the baseline. Takes the painter (not the
/// `Ui`) so callers keep their painter binding alive across rows; the
/// accesskit ctx rides the painter. Shared with [`super::ledger_collapsed`]
/// (the collapsed-box story).
pub(super) fn paint_kv_row(
    painter: &egui::Painter,
    rect: Rect,
    cy: f32,
    row: &LedgerRow,
    rule_dy: f32,
) {
    let ctx = painter.ctx();
    label_node(ctx, &row.key);
    painter.text(
        Pos2::new(rect.min.x, cy),
        Align2::LEFT_CENTER,
        &row.key,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    let ink = if row.dim {
        theme::INK_DIM
    } else {
        theme::PRIMARY
    };
    label_node(ctx, &row.value);
    painter.text(
        Pos2::new(rect.max.x, cy),
        Align2::RIGHT_CENTER,
        &row.value,
        theme::exo(theme::LABEL_SIZE),
        ink,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        cy + rule_dy,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// The key/value ledger rows (NVMe health log / generic log).
fn paint_kv_rows(ui: &mut egui::Ui, rect: Rect, rows: &[LedgerRow]) {
    let painter = ui.painter();
    for (i, row) in rows.iter().enumerate() {
        let cy = rect.min.y + HEADER_RULE_Y + KV_LEAD + i as f32 * KV_PITCH;
        paint_kv_row(painter, rect, cy, row, KV_RULE_DY);
    }
}

/// The natural content height of the ledger for the scrollable DD4
/// sub-view: each story's fixed-pitch painted bottom (the same rhythm the
/// painters use — [`super::ledger_ata::ata_content_height`] and
/// [`super::ledger_collapsed::inventory_natural`]) plus a quiet tail pad.
/// Pure — the sub-view's single scroll extent anchors here, so the
/// ledger never clips in a cramped narrow column.
pub fn content_height(view: &DiskDetailView<'_>) -> f32 {
    const PAD: f32 = 24.0;
    if is_collapsed(view) {
        let rows = sysfs_inventory_rows(view.disk).len();
        let has_io = ledger_collapsed::io_summary_line(view.io).is_some();
        HEADER_RULE_Y + ledger_collapsed::inventory_natural(rows, has_io) + PAD
    } else if is_ata_table(view) {
        super::ledger_ata::ata_content_height(
            view.smart.attributes.len(),
            derivation_rows(view.smart).len(),
        ) + PAD
    } else {
        let rows = health_log_rows(view.smart).len();
        HEADER_RULE_Y + KV_LEAD + (rows.saturating_sub(1) as f32) * KV_PITCH + KV_RULE_DY + PAD
    }
}
