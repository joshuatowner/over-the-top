//! DD3 `DRIVE HARDWARE` fold — the quiet two-column KV grid that sits
//! cleanly below the Selected Partition Inspector (`comp_a1_tab_merge.png`).
//!
//! Six rows over the sysfs inventory + the SMART snapshot, degrading
//! **per-field** to a dim `—` (E09 §5 rule 1; never fabricated):
//! - left: `MODEL`, `SERIAL · FIRMWARE`, `BUS · INTERFACE`;
//! - right: `POWER-ON HOURS`, `DATA WRITTEN / READ`, `SPARE · UNSAFE
//!   SHUTDOWNS`.
//!
//! Firmware, the physical interface, the read counter and the unsafe-
//! shutdown count are not collected by the backend contract, so their halves
//! render the honest `—` next to the reported side. Strictly monochrome —
//! `#c40606` never fires here.

use eframe::egui::{Align2, Pos2, Rect, Stroke};
use ott_core::{PhysicalDisk, SmartSnapshot};

use crate::{format, theme};

use super::{hero, label_node, ledger::LedgerRow, stats, DiskDetailView};

/// Hardware fold height (header + three KV rows + pads).
pub const HARDWARE_H: f32 = 130.0;
/// Vertical gap between the inspector card and the hardware fold.
pub const GAP: f32 = 24.0;
/// Inner side pads of the fold.
const PAD_X: f32 = 12.0;
/// Header baseline from the fold top.
const HEADER_CY: f32 = 12.0;
/// KV row rhythm: first baseline + pitch + rule drop.
const ROW_LEAD: f32 = 34.0;
const ROW_PITCH: f32 = 30.0;
const RULE_DY: f32 = 13.0;
/// Gutter each side of the column split.
const COL_GAP: f32 = 16.0;
/// Fold title (mock verbatim).
const TITLE: &str = "DRIVE HARDWARE";

// ── DD3: the pure hardware contract ─────────────────────────────────────────

/// One column's KV rows: `LedgerRow { key, value, dim }` with `dim` marking
/// a degraded field (the ledger's row grammar, reused for the KV rhythm).
fn dimmed(key: &str, value: String, dim: bool) -> LedgerRow {
    LedgerRow {
        key: key.to_owned(),
        value,
        dim,
    }
}

/// The two columns of `DRIVE HARDWARE` rows (left, right): every field
/// degrades per-field to a dim `—`; the joined halves (`SERIAL · FIRMWARE`,
/// `DATA WRITTEN / READ`, `SPARE · UNSAFE SHUTDOWNS`) keep the reported
/// side and `—` the uncollected half.
pub fn hardware_rows(
    disk: &PhysicalDisk,
    smart: &SmartSnapshot,
) -> (Vec<LedgerRow>, Vec<LedgerRow>) {
    let model = disk
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty());
    let left = vec![
        dimmed("MODEL", model.unwrap_or("—").to_owned(), model.is_none()),
        dimmed(
            "SERIAL · FIRMWARE",
            format!(
                "{} · —",
                disk.serial
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("—")
            ),
            disk.serial.as_deref().is_none_or(str::is_empty),
        ),
        dimmed(
            "BUS · INTERFACE",
            format!("{} · —", hero::bus_word(disk.bus)),
            false,
        ),
    ];
    let written = smart
        .data_units_written
        .map(|u| format::format_binary_bytes(u.saturating_mul(stats::NVME_UNIT_BYTES)));
    let written_dim = written.is_none();
    let right = vec![
        dimmed(
            "POWER-ON HOURS",
            match smart.power_on_hours {
                Some(h) => format!("{} H", format::format_thousands(u64::from(h))),
                None => format::em_dashes(),
            },
            smart.power_on_hours.is_none(),
        ),
        dimmed(
            "DATA WRITTEN / READ",
            match written.as_deref() {
                Some(w) => format!("{w} / —"),
                None => format::em_dashes(),
            },
            written_dim,
        ),
        dimmed(
            "SPARE · UNSAFE SHUTDOWNS",
            match smart.available_spare {
                Some(s) => format!("{s}% · —"),
                None => format::em_dashes(),
            },
            smart.available_spare.is_none(),
        ),
    ];
    (left, right)
}

// ── DD3: the hardware painter ───────────────────────────────────────────────

/// Paints the `DRIVE HARDWARE` fold into `rect`: bold title, then the two
/// KV columns with per-row hairlines. Pure painter code.
pub fn paint_hardware(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    label_node(ctx, TITLE);
    painter.text(
        Pos2::new(rect.min.x + PAD_X, rect.min.y + HEADER_CY),
        Align2::LEFT_CENTER,
        TITLE,
        theme::exo_bold(theme::TITLE_SIZE),
        theme::PRIMARY,
    );
    let (left, right) = hardware_rows(view.disk, view.smart);
    let mid = rect.min.x + rect.width() / 2.0;
    for (x0, x1, rows) in [
        (rect.min.x + PAD_X, mid - COL_GAP, left),
        (mid + COL_GAP, rect.max.x - PAD_X, right),
    ] {
        for (i, row) in rows.iter().enumerate() {
            let cy = rect.min.y + ROW_LEAD + i as f32 * ROW_PITCH;
            // Dim key left, value right (dim when degraded), row rule below.
            label_node(ctx, &row.key);
            painter.text(
                Pos2::new(x0, cy),
                Align2::LEFT_CENTER,
                &row.key,
                theme::exo(theme::TAG_SIZE),
                theme::INK_SUB,
            );
            let ink = if row.dim {
                theme::INK_DIM
            } else {
                theme::PRIMARY
            };
            label_node(ctx, &row.value);
            painter.text(
                Pos2::new(x1, cy),
                Align2::RIGHT_CENTER,
                &row.value,
                theme::exo(theme::TAG_SIZE),
                ink,
            );
            painter.hline((x0)..=(x1), cy + RULE_DY, Stroke::new(1.0, theme::HAIRLINE));
        }
    }
}
