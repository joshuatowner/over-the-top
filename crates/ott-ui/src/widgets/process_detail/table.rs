//! Process-detail PID table painters (T35): the bold column head, the
//! scrollable row body and the per-row value cells. Split out of `mod.rs`
//! for the workspace line budget (P0.0 pattern) — the modal chrome, geometry
//! and selection state stay in [`super`].

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::{ProcessGroup, ProcessInstance};

use crate::{format, theme, widgets::processes};

use super::{
    column_left, label_node, ModalGeometry, ProcessDetailState, CELL_PAD, COLUMNS, COLUMN_LABELS,
    FONT_SIZE, HEAD_RULE, ROW_H, TEXT_H,
};

/// v1 table header: bold column labels over a `#AAA` rule.
pub(super) fn paint_table_head(painter: &egui::Painter, ctx: &egui::Context, geo: &ModalGeometry) {
    let cy = geo.table_head.min.y + ROW_H / 2.0 - 0.5;
    for (i, label) in COLUMN_LABELS.iter().enumerate() {
        label_node(ctx, label);
        painter.text(
            Pos2::new(column_left(geo, i) + CELL_PAD, cy),
            Align2::LEFT_CENTER,
            label,
            theme::exo_bold(FONT_SIZE),
            theme::PRIMARY,
        );
    }
    painter.hline(
        (geo.table_head.min.x)..=(geo.table_head.max.x),
        geo.table_head.max.y - 0.5,
        Stroke::new(1.0, HEAD_RULE),
    );
}

/// Scrollable PID table (v1 OverlayScrollbars body): row clicks toggle the
/// selection; the selected row gets v1 `.selected-row` white-alpha fill.
pub(super) fn paint_table_body(
    ui: &mut egui::Ui,
    geo: &ModalGeometry,
    state: &mut ProcessDetailState,
    group: &ProcessGroup,
) {
    let mut body = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("process_detail_table"),
        egui::UiBuilder::new().max_rect(geo.table_body),
    );
    let prev_spacing = body.spacing().item_spacing;
    body.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("process_detail_pids")
        .content_margin(egui::Margin::ZERO)
        .show(&mut body, |ui| paint_pid_rows(ui, geo, state, group));
    body.spacing_mut().item_spacing = prev_spacing;
}

/// One row per PID instance, in absolute screen coordinates anchored at the
/// scroll content origin (same contract as the process list, T25).
fn paint_pid_rows(
    ui: &mut egui::Ui,
    geo: &ModalGeometry,
    state: &mut ProcessDetailState,
    group: &ProcessGroup,
) {
    let origin = ui.max_rect().min;
    let width = geo.table_body.width();
    for (i, inst) in group.processes.iter().enumerate() {
        let row = Rect::from_min_size(
            origin + Vec2::new(0.0, i as f32 * ROW_H),
            Vec2::new(width, ROW_H),
        );
        // The row click mutates `state` after the header/buttons already
        // painted this frame — selection and banner take effect next frame.
        // Q5: PID rows are clickable — pointing-hand cursor on hover.
        let resp = ui
            .allocate_rect(row, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            state.toggle_selection(inst.pid);
        }
        let painter = ui.painter();
        if state.selected_pid == Some(inst.pid) {
            painter.rect_filled(row, 0.0, processes::over(theme::BG, 0.1));
        }
        painter.hline(
            (origin.x)..=(origin.x + width),
            row.max.y - 0.5,
            Stroke::new(1.0, theme::GUIDE_SECONDARY),
        );
        paint_pid_row_cells(painter, ui.ctx(), geo, &row, inst);
    }
    if !group.processes.is_empty() {
        // Reserve the full content height so the scroll range covers all rows.
        let h = group.processes.len() as f32 * ROW_H;
        ui.allocate_rect(
            Rect::from_min_size(origin, Vec2::new(width, h)),
            Sense::hover(),
        );
    }
}

/// The five value cells of one PID row (v1 td: 8px pad, left-aligned).
/// NC8: every cell strict-fits its column span via
/// [`processes::truncate`] — the v1 `text-overflow: ellipsis` grammar the
/// CMD cell already rode now covers the pid / name / cpu / mem cells too,
/// so a long name or wide readout never bleeds into the neighbouring
/// column at any panel width.
fn paint_pid_row_cells(
    painter: &egui::Painter,
    ctx: &egui::Context,
    geo: &ModalGeometry,
    row: &Rect,
    inst: &ProcessInstance,
) {
    let font = theme::exo(FONT_SIZE);
    let cy = row.min.y + CELL_PAD + TEXT_H / 2.0;
    // The column's text budget: its fraction of the body width minus the
    // symmetric 8px cell pads (the CMD cell's v1 grammar, every column).
    let cell_w = |i: usize| COLUMNS[i] * geo.table_body.width() - 2.0 * CELL_PAD;
    let values = [
        processes::truncate(ctx, &font, &inst.pid.to_string(), cell_w(0)),
        processes::truncate(ctx, &font, &inst.name, cell_w(1)),
        processes::truncate(ctx, &font, &inst.command, cell_w(2)),
        processes::truncate(ctx, &font, &format!("{:.2}%", inst.cpu), cell_w(3)),
        processes::truncate(
            ctx,
            &font,
            &format::format_binary_bytes(inst.mem),
            cell_w(4),
        ),
    ];
    label_node(ctx, &values[2]);
    for (i, value) in values.iter().enumerate() {
        painter.text(
            Pos2::new(column_left(geo, i) + CELL_PAD, cy),
            Align2::LEFT_CENTER,
            value,
            font.clone(),
            theme::PRIMARY,
        );
    }
}
