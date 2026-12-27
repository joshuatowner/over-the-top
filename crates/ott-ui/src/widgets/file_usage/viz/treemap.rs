//! FU5 treemap painter: the squarified area = GB treemap (FU3 Bruls solver,
//! R05 `2 PX GAPS`) over the shared [`VizData`] cells — QW8b/M5: the
//! child-level taxonomy, the same nodes the ledger lists and the sunburst's
//! ring 0 tiles (the mode toggle never swaps taxonomies under one
//! breadcrumb); the subdivision branch stays a drill target, never a flat
//! replacement. Fills from the [`super::rank_color`] ladder with
//! contrast-safe labels, the `1 SKIPPED` chip on skipped cells and the
//! mount-boundary footnote. Hover outlines the cell + tooltip; clicks drill
//! via [`FileUsageState::drill_into_deep`]. `#c40606` never fires here.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use ott_core::squarified_treemap;

use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, paint_annunciator_chip, ChipTone},
        file_usage::{comma, gb1, label_node, rank_color, viz, FileUsageState},
        processes,
    },
};

/// Total visual gap between cells (R05 `2 PX GAPS`).
pub const GAP: f64 = 2.0;
/// Frame inset of the tiling field.
pub const INSET: f32 = 2.0;
/// Footnote band height (mount-boundary story).
pub const FOOT_H: f32 = 16.0;
/// Legend row height under the tiling field (PA5 FU-3: the cells the
/// in-block label guard drops get a swatch + name entry here instead of
/// rendering as unlabeled voids).
pub const LEG_H: f32 = 18.0;
/// Legend swatch side + gap to its label.
pub const LEG_SWATCH: f32 = 8.0;
pub const LEG_GAP: f32 = 12.0;
/// Label padding inside a cell.
pub const LABEL_PAD: f32 = 10.0;
/// Label drop guards (a cell must be at least this wide/tall).
pub const LABEL_MIN_W: f32 = 64.0;
pub const LABEL_MIN_H: f32 = 40.0;
/// The `1 SKIPPED` chip needs this much cell height.
pub const CHIP_MIN_H: f32 = 78.0;
/// Chip top offset inside a cell (QW8b/N6: clears the `N F · N D` count
/// line — the meta run centers at dy 46 and spans ~41–51, so the chip's top
/// border starts at 58 for a visible breathing gap).
pub const CHIP_TOP: f32 = 58.0;
/// Fill brightness above which labels invert to the dark ink.
pub const BRIGHT_FLOOR: u8 = 140;
/// The boundary footnote tail (r2 verbatim shape).
pub const FOOT_TAIL: &str = ": MOUNT-BOUNDARY — NOT DESCENDED · NO SIZE = NO AREA)";

/// The draw list: the child-level taxonomy (QW8b/M5) — exactly the nodes
/// the ledger lists and the sunburst's ring 0 tiles — globally re-ranked
/// size-descending (stable ties by arena index). Returns the cells and
/// their index-aligned ranks. The subdivision branch is *not* flattened in:
/// it stays a drill target (click the child to open it) so one breadcrumb
/// never shows two competing taxonomies at once.
pub fn draw_cells(data: &viz::VizData) -> (Vec<viz::Cell>, Vec<usize>) {
    let flat: Vec<viz::Cell> = data.kids.clone();
    let mut order: Vec<usize> = (0..flat.len()).collect();
    order.sort_by(|&a, &b| {
        flat[b]
            .bytes
            .cmp(&flat[a].bytes)
            .then(flat[a].idx.cmp(&flat[b].idx))
    });
    let mut ranks = vec![0usize; flat.len()];
    for (rank, &i) in order.iter().enumerate() {
        ranks[i] = rank;
    }
    (flat, ranks)
}

/// Paints the treemap body: squarified cells, labels, chips, the boundary
/// footnote + per-cell hover/click interaction.
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) {
    let data = viz::data(state);
    if data.kids.is_empty() {
        viz::paint_no_data(ui, rect);
        return;
    }
    let (flat, ranks) = draw_cells(&data);
    let n = flat.len();
    let foot = !data.boundaries.is_empty();
    let field_h = (rect.height() - 2.0 * INSET - LEG_H - if foot { FOOT_H } else { 0.0 }).max(0.0);
    let field = Rect::from_min_size(
        rect.min + Vec2::new(INSET, INSET),
        Vec2::new((rect.width() - 2.0 * INSET).max(0.0), field_h),
    );
    let vals: Vec<f64> = flat.iter().map(|c| c.bytes as f64).collect();
    let rects = squarified_treemap(
        &vals,
        ott_core::Rect {
            x: field.min.x as f64,
            y: field.min.y as f64,
            w: field.width() as f64,
            h: field.height() as f64,
        },
        GAP,
    );
    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
    let mut unlabeled: Vec<(&viz::Cell, Color32)> = Vec::new();
    for (i, cell) in flat.iter().enumerate() {
        let r = &rects[i];
        if r.w <= 0.0 || r.h <= 0.0 {
            continue;
        }
        let cell_rect = Rect::from_min_size(
            Pos2::new(r.x as f32, r.y as f32),
            Vec2::new(r.w as f32, r.h as f32),
        );
        let resp = ui
            .allocate_rect(cell_rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = rank_color(ranks[i], n);
        ui.painter()
            .rect_filled(cell_rect, theme::RADIUS_SHARP, fill);
        if resp.hovered() {
            ui.painter().rect_stroke(
                cell_rect,
                theme::RADIUS_SHARP,
                Stroke::new(1.0, theme::PRIMARY),
                StrokeKind::Middle,
            );
        }
        let readable = cell_rect.width() >= LABEL_MIN_W
            && cell_rect.height() >= LABEL_MIN_H
            && paint_labels(ui, cell_rect, cell, fill);
        if !readable {
            unlabeled.push((cell, fill));
        }
        if cell.skipped > 0 && cell_rect.height() >= CHIP_MIN_H {
            paint_skip_chip(ui, cell_rect, cell.skipped);
        }
        if resp.hovered() {
            if let Some(p) = pointer {
                super::paint_tooltip(ui, rect, p, &super::tooltip_lines(state, cell.idx));
            }
        }
        if resp.clicked() {
            state.drill_into_deep(cell.idx);
        }
    }
    if !unlabeled.is_empty() {
        paint_missing_legend(ui, rect, &unlabeled, foot);
    }
    if foot {
        paint_footnote(ui, rect, &data);
    }
}

/// PA5 FU-3 legend row: the cells whose in-block name could not render
/// whole (guard-dropped or ellipsized) listed as swatch + full `NAME GB` in
/// their own fill, so no visible cell is ever an unlabeled void or a
/// truncated lie. Overflow entries drop honestly (the ledger carries the
/// full truth); an empty set reserves the row as plain gutter above the
/// footnote band.
fn paint_missing_legend(
    ui: &mut egui::Ui,
    rect: Rect,
    cells: &[(&viz::Cell, Color32)],
    foot: bool,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.max.y - if foot { FOOT_H } else { 0.0 } - LEG_H / 2.0;
    let font = theme::exo(theme::MICRO_SIZE);
    let mut x = rect.min.x + 4.0;
    for (cell, fill) in cells {
        let text = format!("{} {}", cell.name.to_uppercase(), gb1(cell.bytes));
        let w = LEG_SWATCH + 6.0 + processes::measure(ctx, font.clone(), &text);
        if x + w > rect.max.x - 4.0 {
            break;
        }
        let sw = Rect::from_min_size(Pos2::new(x, cy - LEG_SWATCH / 2.0), Vec2::splat(LEG_SWATCH));
        painter.rect_filled(sw, theme::RADIUS_SHARP, *fill);
        label_node(ctx, &text);
        painter.text(
            Pos2::new(x + LEG_SWATCH + 6.0, cy),
            Align2::LEFT_CENTER,
            &text,
            font.clone(),
            theme::INK_SUB,
        );
        x += w + LEG_GAP;
    }
}

/// Contrast-safe in-cell labels: upper-cased name, decimal GB, count meta
/// (dark ink on bright fills, white on dark — the r2 grammar). Returns
/// `true` when the name rendered whole (PA5 FU-3: a truncated name joins
/// the legend row so the full string stays reachable).
fn paint_labels(ui: &mut egui::Ui, cell: Rect, node: &viz::Cell, fill: Color32) -> bool {
    let bright = fill.r() >= BRIGHT_FLOOR;
    let ink = if bright { theme::BG } else { theme::PRIMARY };
    let meta_ink = if bright {
        theme::INK_DIM
    } else {
        theme::INK_SUB
    };
    let font_gb = theme::exo(theme::LABEL_SIZE);
    let font_meta = theme::exo(theme::MICRO_SIZE);
    let max_w = cell.width() - 2.0 * LABEL_PAD;
    let ctx = ui.ctx();
    // PA5 FU-3 truncation policy: step the name down one size before
    // ellipsizing — a hard cut at LABEL size read `OVER-THE-TOP` as
    // `OVER-TH…`; the ellipsis is the last resort, not the first.
    let name_full = node.name.to_uppercase();
    let name_medium = theme::exo_medium(theme::LABEL_SIZE);
    let name_small = theme::exo(theme::MICRO_SIZE);
    let (name, font_name, whole) =
        if processes::measure(ctx, name_medium.clone(), &name_full) <= max_w {
            (name_full.clone(), name_medium, true)
        } else if processes::measure(ctx, name_small.clone(), &name_full) <= max_w {
            (name_full.clone(), name_small, true)
        } else {
            (
                processes::truncate(ctx, &name_small, &name_full, max_w),
                name_small,
                false,
            )
        };
    let gb = format!("{} GB", gb1(node.bytes));
    let meta = match (node.files, node.dirs) {
        (0, _) => "—".to_owned(),
        (f, d) if d > 1 => format!("{} F · {} D", comma(f), comma(d)),
        (f, _) => format!("{} F", comma(f)),
    };
    for (text, font, ink, dy) in [
        (name, font_name, ink, 16.0),
        (gb, font_gb, ink, 32.0),
        (meta, font_meta, meta_ink, 46.0),
    ] {
        label_node(ctx, &text);
        ui.painter().text(
            Pos2::new(cell.min.x + LABEL_PAD, cell.min.y + dy),
            Align2::LEFT_CENTER,
            &text,
            font,
            ink,
        );
    }
    whole
}

/// The `1 SKIPPED` annunciator chip on a skipped cell (display-only).
fn paint_skip_chip(ui: &mut egui::Ui, cell: Rect, skipped: u32) {
    let label = format!("{} SKIPPED", skipped);
    let rect = chip_rect(
        ui.ctx(),
        Pos2::new(cell.min.x + LABEL_PAD, cell.min.y + CHIP_TOP),
        &label,
        false,
    );
    paint_annunciator_chip(ui.painter(), rect, &label, ChipTone::Quiet, false);
    label_node(ui.ctx(), &label);
}

/// The bottom boundary footnote (r2 verbatim shape): why the stub has no
/// area. Truncated to the body width.
fn paint_footnote(ui: &mut egui::Ui, rect: Rect, data: &viz::VizData) {
    let line = format!("({}{}", data.boundaries.join(", "), FOOT_TAIL);
    let font = theme::exo(theme::MICRO_SIZE);
    let line = processes::truncate(ui.ctx(), &font, &line, rect.width() - 8.0);
    label_node(ui.ctx(), &line);
    ui.painter().text(
        Pos2::new(rect.min.x + 4.0, rect.max.y - FOOT_H / 2.0),
        Align2::LEFT_CENTER,
        &line,
        font,
        theme::INK_DIM,
    );
}
