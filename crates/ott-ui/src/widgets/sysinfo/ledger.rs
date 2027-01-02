//! W3 ledger body painters: the grouped section grid (two columns on wide
//! content, one stacked column on narrow), extracted from `sysinfo.rs` to
//! keep the widget's data-model file lean (line-budget discipline).
//!
//! Alt 3 grammar: keys left in `#9A9A9A`, values **right-aligned** to the
//! column edge in `#FFFFFF` within the rhythm's [`LedgerRhythm::value_zone`],
//! white section titles over a `#4D4D4D` rule, `#333` hairlines *between*
//! rows only.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use crate::{theme, widgets::processes};

use super::{label_node, LedgerRhythm, LedgerSection, SECTION_RULE};

/// Content width at or above which the grid paints two columns; below it
/// the four sections collapse to one stacked column (the W3 responsive
/// fallback).
pub const GRID_TWO_COL_MIN_W: f32 = 760.0;

/// The grid's column count for a `width`-wide content rect: two on wide
/// content, one stacked column on narrow.
pub fn grid_columns(width: f32) -> usize {
    if width >= GRID_TWO_COL_MIN_W {
        2
    } else {
        1
    }
}

/// Minimum key column the value zone may not eat into (SI3: at the 640px
/// reference width the rhythm's 210px zone would leave ~68px for keys and
/// truncate `MAX FREQUENCY`; the reference keeps every key legible).
const KEY_RESERVE: f32 = 140.0;

/// Effective value-column floor for a [`col_w`] column: the rhythm's zone,
/// clamped so keys keep at least [`KEY_RESERVE`] px (12px gutter included).
/// On roomy columns (≥ 350px) the clamp is inert — the rhythm's zone wins.
/// SI-1: this is now the **key-zone guard**; each row's value zone widens
/// past it against the measured key width (see [`paint_column`]).
pub(super) fn value_zone_for(col_w: f32, rhythm: &super::LedgerRhythm) -> f32 {
    rhythm.value_zone.min((col_w - KEY_RESERVE).max(0.0))
}

/// Tight gap below the section-title hairline rule to the first row (W4):
/// uniform with the row rhythm, replacing the old uneven 10px hardcoded gap.
const RULE_GAP: f32 = 6.0;

/// The grouped grid body from `origin` at `width` and `columns`
/// ([`grid_columns`]): two columns pair HARDWARE + OS & KERNEL left with
/// GRAPHICS & DISPLAY + NETWORK & STORAGE right; one column stacks all
/// four sections. The pairing balances the columns' row counts (the tall
/// hardware/identity column left, the short device column right).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_grid(
    ui: &mut egui::Ui,
    origin: Pos2,
    width: f32,
    sections: &[LedgerSection],
    rhythm: &LedgerRhythm,
    columns: usize,
) {
    if columns == 2 {
        let col_w = (width - rhythm.col_gap) / 2.0;
        paint_column(ui, origin, col_w, &sections[0..2], rhythm);
        paint_column(
            ui,
            Pos2::new(origin.x + col_w + rhythm.col_gap, origin.y),
            col_w,
            &sections[2..4],
            rhythm,
        );
    } else {
        paint_column(ui, origin, width, sections, rhythm);
    }
}

/// Height of the grouped grid: the taller of the two painted columns on
/// two columns, the single stacked column on one.
pub(super) fn grid_height(
    sections: &[LedgerSection],
    rhythm: &LedgerRhythm,
    columns: usize,
) -> f32 {
    if columns == 2 {
        column_height(&sections[0..2], rhythm).max(column_height(&sections[2..4], rhythm))
    } else {
        column_height(sections, rhythm)
    }
}

/// One column's height: per section, title band + rule gap + rows, plus the
/// inter-section gap (nothing before the first section).
pub(super) fn column_height(sections: &[LedgerSection], rhythm: &LedgerRhythm) -> f32 {
    let mut h = 0.0;
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            h += rhythm.section_gap;
        }
        h += rhythm.title_band() + RULE_GAP + section.rows.len() as f32 * rhythm.row_pitch;
    }
    h
}

/// Paints one column's sections top-down from `origin`, returning the final
/// y cursor (test seam for overflow guards).
fn paint_column(
    ui: &egui::Ui,
    origin: Pos2,
    width: f32,
    sections: &[LedgerSection],
    rhythm: &LedgerRhythm,
) -> f32 {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let mut y = origin.y;
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            y += rhythm.section_gap;
        }
        label_node(ctx, section.title);
        painter.text(
            Pos2::new(origin.x, y),
            Align2::LEFT_TOP,
            section.title,
            theme::exo_bold(rhythm.title_size),
            theme::PRIMARY,
        );
        y += rhythm.title_band();
        painter.hline(
            (origin.x)..=(origin.x + width),
            y,
            Stroke::new(1.0, SECTION_RULE),
        );
        y += RULE_GAP;
        for (row_i, (key, value)) in section.rows.iter().enumerate() {
            let row =
                Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width, rhythm.row_pitch));
            let cy = row.center().y;
            // Alt 3: keys left, values right-aligned to the column edge. The
            // key zone stays clamped per column width (SI3: the 640px
            // reference keeps every key legible), but the value zone widens
            // per row against the **measured** key (SI-1): a short key like
            // `CPU MODEL` hands its slack to the value so a long brand
            // string never ellipsizes mid-token at narrow widths. The 12px
            // gutter between the two zones is preserved on every row.
            let key_font = theme::exo(rhythm.row_size);
            let key_zone = (width - value_zone_for(width, rhythm) - 12.0).max(0.0);
            let key_shown = processes::truncate(ctx, &key_font, key, key_zone);
            label_node(ctx, &key_shown);
            let key_w = processes::measure(ctx, key_font.clone(), &key_shown);
            let value_zone = (width - key_w - 12.0).max(0.0);
            painter.text(
                Pos2::new(origin.x, cy),
                Align2::LEFT_CENTER,
                &key_shown,
                key_font,
                theme::INK_SUB,
            );
            let value_font = theme::exo(rhythm.row_size);
            let value_shown = processes::truncate(ctx, &value_font, value, value_zone);
            label_node(ctx, &value_shown);
            painter.text(
                Pos2::new(origin.x + width, cy),
                Align2::RIGHT_CENTER,
                &value_shown,
                value_font,
                theme::PRIMARY,
            );
            // Row hairline `#333` *between* rows only (D2 README: never
            // above the first or below the last row of a section).
            if row_i + 1 < section.rows.len() {
                painter.hline(
                    (origin.x)..=(origin.x + width),
                    row.max.y - 0.5,
                    Stroke::new(1.0, theme::HAIRLINE),
                );
            }
            y += rhythm.row_pitch;
        }
    }
    y
}
