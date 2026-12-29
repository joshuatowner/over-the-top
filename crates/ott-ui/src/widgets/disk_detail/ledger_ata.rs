//! DD4/DD5 ATA attribute-table story — the UDisks `SmartGetAttributes()`
//! branch of the SMART ledger ([`super::ledger`]), split into its own
//! sibling for the house line budget (the r2's ID / ATTRIBUTE / VAL /
//! WRST / THR / RAW grid + the `DERIVATION & STATE` block + the `0xAA`
//! footnote).
//!
//! [`ata_content_height`] below mirrors the painters' fixed rhythm so the
//! DD4 sub-view's scroll extent anchors at the story's painted bottom —
//! never a stale duplicated formula (the DD6 `row_cys` fix's discipline).

use eframe::egui::{Align2, Pos2, Rect, Stroke};
use ott_core::SmartAttribute;

use crate::{format, theme};

use super::label_node;
use super::ledger::{derivation_rows, paint_kv_row, row_cys};

/// ATA table: column-header baseline, rule, row rhythm (r2's 38px).
const ATA_HEADER_CY: f32 = 50.0;
const ATA_RULE_Y: f32 = 58.0;
const ATA_ROW_LEAD: f32 = 25.0;
const ATA_PITCH: f32 = 38.0;
const ATA_RULE_DY: f32 = 15.0;
/// ATA column x offsets (r2 grid, column-relative; the right edges are
/// right-anchored so a narrower column still reads).
const ATTR_X: f32 = 52.0;
const VAL_DX: f32 = 166.0;
const WRST_DX: f32 = 106.0;
const THR_DX: f32 = 50.0;
/// Derivation block leads (r2: header 30 below the last rule, rule +8).
const DERIV_LEAD: f32 = 30.0;
const DERIV_RULE_DY: f32 = 8.0;
const DERIV_ROW_LEAD: f32 = 24.0;
const DERIV_PITCH: f32 = 30.0;
const DERIV_RULE_DY2: f32 = 11.0;
const FOOTNOTE_DY: f32 = 24.0;
/// The r2 `0xAA` footnote (available spare is NVMe-only).
const AA_FOOTNOTE: &str = "0xAA AVAILABLE_SPARE — NVMe ONLY · N/A ON ATA";

/// The ATA story's natural content height below the section's top edge:
/// table rows + derivation block + `0xAA` footnote at the r2's fixed
/// rhythm (`attrs` / `deriv` = the painters' row counts).
pub(super) fn ata_content_height(attrs: usize, deriv: usize) -> f32 {
    let last_rule =
        ATA_RULE_Y + ATA_ROW_LEAD + (attrs.saturating_sub(1) as f32) * ATA_PITCH + ATA_RULE_DY;
    let deriv_rule = last_rule + DERIV_LEAD + DERIV_RULE_DY;
    let deriv_last = deriv_rule
        + DERIV_ROW_LEAD
        + (deriv.saturating_sub(1) as f32) * DERIV_PITCH
        + DERIV_RULE_DY2;
    deriv_last + FOOTNOTE_DY
}

/// The ATA attribute table + derivation block + `0xAA` footnote.
pub(super) fn paint_ata_table(ui: &mut egui::Ui, rect: Rect, view: &super::DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    // Column header (r2 grammar: ID / ATTRIBUTE left, VAL/WRST/THR/RAW right).
    for (text, x, align) in [
        ("ID", rect.min.x, Align2::LEFT_CENTER),
        ("ATTRIBUTE", rect.min.x + ATTR_X, Align2::LEFT_CENTER),
        ("VAL", rect.max.x - VAL_DX, Align2::RIGHT_CENTER),
        ("WRST", rect.max.x - WRST_DX, Align2::RIGHT_CENTER),
        ("THR", rect.max.x - THR_DX, Align2::RIGHT_CENTER),
        ("RAW", rect.max.x, Align2::RIGHT_CENTER),
    ] {
        label_node(ctx, text);
        painter.text(
            Pos2::new(x, rect.min.y + ATA_HEADER_CY),
            align,
            text,
            theme::exo_bold(theme::TAG_SIZE),
            theme::INK_DIM,
        );
    }
    let table_top = rect.min.y + ATA_RULE_Y;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        table_top,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    // DD6: fixed-pitch baselines off `table_top` (see [`row_cys`]).
    let cys = row_cys(
        table_top,
        ATA_ROW_LEAD,
        ATA_PITCH,
        view.smart.attributes.len(),
    );
    for (attr, &cy) in view.smart.attributes.iter().zip(&cys) {
        paint_attr_row(painter, rect, cy, attr);
    }
    let last_rule = cys.last().map_or(table_top, |&cy| cy + ATA_RULE_DY);
    paint_derivation_block(painter, rect, view, last_rule);
}

/// One attribute row: ID / ATTRIBUTE / VAL / WRST / THR / RAW cells +
/// the row rule (baselines come from [`row_cys`], the DD6 fix).
fn paint_attr_row(painter: &egui::Painter, rect: Rect, cy: f32, attr: &SmartAttribute) {
    let ctx = painter.ctx();
    for (text, x, align, ink) in [
        (
            format!("0x{:02X}", attr.id),
            rect.min.x,
            Align2::LEFT_CENTER,
            theme::INK_SUB,
        ),
        (
            attr.name.clone(),
            rect.min.x + ATTR_X,
            Align2::LEFT_CENTER,
            theme::PRIMARY,
        ),
        (
            attr.value.to_string(),
            rect.max.x - VAL_DX,
            Align2::RIGHT_CENTER,
            theme::PRIMARY,
        ),
        (
            attr.worst.to_string(),
            rect.max.x - WRST_DX,
            Align2::RIGHT_CENTER,
            theme::PRIMARY,
        ),
        (
            attr.threshold.to_string(),
            rect.max.x - THR_DX,
            Align2::RIGHT_CENTER,
            theme::INK_SUB,
        ),
        (
            format::format_thousands(attr.raw),
            rect.max.x,
            Align2::RIGHT_CENTER,
            theme::PRIMARY,
        ),
    ] {
        label_node(ctx, &text);
        painter.text(
            Pos2::new(x, cy),
            align,
            &text,
            theme::exo(theme::LABEL_SIZE),
            ink,
        );
    }
    let rule = cy + ATA_RULE_DY;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rule,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// The `DERIVATION & STATE` block + the r2 `0xAA` footnote below the
/// attribute table (`last_rule` = the table's final hairline y).
fn paint_derivation_block(
    painter: &egui::Painter,
    rect: Rect,
    view: &super::DiskDetailView<'_>,
    last_rule: f32,
) {
    let ctx = painter.ctx();
    let deriv_cy = last_rule + DERIV_LEAD;
    label_node(ctx, "DERIVATION & STATE");
    painter.text(
        Pos2::new(rect.min.x, deriv_cy),
        Align2::LEFT_CENTER,
        "DERIVATION & STATE",
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    let rule = deriv_cy + DERIV_RULE_DY;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rule,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    // DD6: fixed-pitch baselines off the block rule (see [`row_cys`]).
    let rows = derivation_rows(view.smart);
    let cys = row_cys(rule, DERIV_ROW_LEAD, DERIV_PITCH, rows.len());
    for (row, &cy) in rows.iter().zip(&cys) {
        paint_kv_row(painter, rect, cy, row, DERIV_RULE_DY2);
    }
    let rule = cys.last().map_or(rule, |&cy| cy + DERIV_RULE_DY2);
    // The r2 `0xAA` footnote.
    label_node(ctx, AA_FOOTNOTE);
    painter.text(
        Pos2::new(rect.min.x, rule + FOOTNOTE_DY),
        Align2::LEFT_CENTER,
        AA_FOOTNOTE,
        theme::exo(theme::TAG_SIZE),
        theme::INK_DIM,
    );
}
