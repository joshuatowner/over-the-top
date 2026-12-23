//! SI2 Alt 3 ledger body painters: the two-column section ledger and its
//! starved-rect scroll viewport, extracted from `sysinfo.rs` to keep the
//! widget's data-model file lean (line-budget discipline).
//!
//! Alt 3 grammar: keys left in `#9A9A9A`, values **right-aligned** to the
//! column edge in `#FFFFFF` within the rhythm's [`LedgerRhythm::value_zone`],
//! white section titles over a `#4D4D4D` rule, `#333` hairlines *between*
//! rows only.

use eframe::egui::{self, Align2, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use crate::{theme, widgets::processes};

use super::{label_node, LedgerRhythm, LedgerSection, SECTION_RULE};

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

/// The two-column ledger body from `origin`: the first two sections (SYSTEM,
/// MEMORY & SWAP) left, the last two (CPU, STORAGE & GPU) right — the Alt 3
/// two-column split [`super::render_sysinfo`] paints. The pairing balances
/// the columns' row counts (SI-2: SYSTEM carries the eight Tier B identity
/// rows while the device sections are short, so the identity rows pair with
/// the two-row memory section and the processor rows with the storage one).
pub(super) fn paint_ledger(
    ui: &mut egui::Ui,
    origin: Pos2,
    width: f32,
    sections: &[LedgerSection],
    rhythm: &LedgerRhythm,
) {
    let col_w = (width - rhythm.col_gap) / 2.0;
    paint_column(ui, origin, col_w, &sections[0..2], rhythm);
    paint_column(
        ui,
        Pos2::new(origin.x + col_w + rhythm.col_gap, origin.y),
        col_w,
        &sections[2..4],
        rhythm,
    );
}

/// The ledger body inside a vertical scroll viewport (`body`): the content
/// rect minus the identity band and the pinned footer/note bands. One
/// allocation reserves the full column extent — painter-only text never
/// advances the cursor, so without it the viewport would size to zero and
/// never scroll (T25 anchor contract: the rects anchor at the scroll content
/// origin).
pub(super) fn paint_ledger_scrolled(
    ui: &mut egui::Ui,
    body: Rect,
    columns_h: f32,
    sections: &[LedgerSection],
    rhythm: &LedgerRhythm,
) {
    let mut body_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("sysinfo_ledger"),
        egui::UiBuilder::new().max_rect(body),
    );
    // Zero the layout spacing so the scroll viewport starts exactly at the
    // body edges (the disk-list / process-detail-table pattern).
    let prev_spacing = body_ui.spacing().item_spacing;
    body_ui.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("sysinfo_ledger")
        .content_margin(Margin::ZERO)
        .show(&mut body_ui, |ui| {
            ui.allocate_rect(
                Rect::from_min_size(ui.max_rect().min, Vec2::new(body.width(), columns_h)),
                Sense::hover(),
            );
            paint_ledger(ui, ui.max_rect().min, body.width(), sections, rhythm);
        });
    body_ui.spacing_mut().item_spacing = prev_spacing;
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
        y += 10.0;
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
