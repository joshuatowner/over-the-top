//! Process detail modal — port of v1 `ProcessDetail` (`src/ts/ui/process/detail/**`,
//! `scss/process-detail.scss`): a centered overlay opened by clicking a process
//! list row, with the group header, per-PID table, PID selection, and Stop /
//! Force Stop buttons wired to safe no-op handlers (T35 POC contract: no
//! signals are ever sent — clicks only raise a feedback banner).

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::{ProcessGroup, ProcessInstance};

use crate::{format, theme};

use super::processes;

/// Feedback banner raised by the no-op kill handler (T35).
pub const KILL_DISABLED_BANNER: &str = "KILL DISABLED — NO SIGNALS ARE SENT";

/// v1 `.process-detail-container` font size — Q3 scale value step, so the
/// modal's rows match the ledger rows they detail (was a private 14px).
const FONT_SIZE: f32 = theme::VALUE_SIZE;
/// 15px Exo line box (the Q3 scale value step).
const TEXT_H: f32 = 18.0;
/// v1 row pitch (`.process-pids-table` td: 8+18+8 pad + 1px rule).
const ROW_H: f32 = processes::ROW_HEIGHT;
/// v1 container padding (`20px 20px 0`).
const PAD: f32 = 20.0;
/// v1 `.process-detail-header` extra side inset and bottom padding.
const HEADER_INSET: f32 = 10.0;
const HEADER_PAD_BOTTOM: f32 = 10.0;
/// v1 header margin-bottom before the table.
const HEADER_MARGIN: f32 = 20.0;
/// v1 button band: 10px margins, 10+18+10 padded buttons.
const BTN_H: f32 = 38.0;
/// v1 10px gap (button row and header usage divider).
const GAP: f32 = 10.0;
/// Feedback banner band height.
const BANNER_H: f32 = 24.0;
/// Close (✕) hit area side.
const CLOSE: f32 = 24.0;
/// Gap kept between the close button and the header usage run.
const CLOSE_GAP: f32 = 10.0;
/// Panel size cap and minimum screen margin around it.
const PANEL_W: f32 = 720.0;
const PANEL_H: f32 = 520.0;
const SCREEN_MARGIN: f32 = 50.0;
/// v1 `th`/`td` horizontal padding.
const CELL_PAD: f32 = 8.0;
/// Column width fractions PID/NAME/CMD/CPU/MEM (v1 splits 15/15/20/50).
const COLUMNS: [f32; 5] = [0.12, 0.14, 0.46, 0.14, 0.14];
const COLUMN_LABELS: [&str; 5] = ["PID", "NAME", "CMD", "CPU", "MEM"];
/// Table-header underline `#AAA` (v1 `th` border-bottom).
const HEAD_RULE: Color32 = Color32::from_gray(170);

/// T35: modal state — which group is open, the selected PID, kill feedback.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessDetailState {
    /// Group name shown in the modal (v1 `processName`).
    pub group_name: String,
    /// Selected PID row (v1 `selectedPid`; row clicks toggle it).
    pub selected_pid: Option<u32>,
    /// Feedback banner after a no-op Stop/Force-Stop click.
    pub banner: Option<&'static str>,
}

impl ProcessDetailState {
    /// Opens fresh state for `group_name` (no selection, no banner).
    pub fn open(group_name: &str) -> Self {
        Self {
            group_name: group_name.to_owned(),
            selected_pid: None,
            banner: None,
        }
    }

    /// v1 `handlePidSelect`: clicking the selected row again deselects it.
    pub fn toggle_selection(&mut self, pid: u32) {
        self.selected_pid = if self.selected_pid == Some(pid) {
            None
        } else {
            Some(pid)
        };
    }
}

/// The POC's only kill path: no signal, no subprocess, no OS state touched —
/// it always returns the feedback banner.
pub fn no_op_kill(_group: &str, _pid: Option<u32>, _force: bool) -> &'static str {
    KILL_DISABLED_BANNER
}

/// Pure modal layout (v1 `process-detail.scss` vertical stack), unit-testable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModalGeometry {
    /// Centered panel rect.
    pub panel: Rect,
    /// Y of the header `#444` underline.
    pub header_rule_y: f32,
    /// Bold column-header row with its `#AAA` underline.
    pub table_head: Rect,
    /// Scrollable PID-row area below the table head.
    pub table_body: Rect,
    /// Feedback banner band, directly above the buttons.
    pub banner: Rect,
    /// `[STOP, FORCE STOP]` button rects.
    pub buttons: [Rect; 2],
    /// Close (✕) hit area at the panel's top-right.
    pub close: Rect,
}

/// Derives [`ModalGeometry`] from the screen rect: a centered, size-capped
/// panel with the v1 header/table/banner/button stack inside.
pub fn modal_geometry(screen: Rect, banner_shown: bool) -> ModalGeometry {
    let w = (screen.width() - 2.0 * SCREEN_MARGIN).min(PANEL_W);
    let h = (screen.height() - 2.0 * SCREEN_MARGIN).min(PANEL_H);
    let panel = Rect::from_min_size(
        screen.center() - Vec2::new(w / 2.0, h / 2.0),
        Vec2::new(w, h),
    );
    let left = panel.min.x + PAD;
    let right = panel.max.x - PAD;
    let content_w = right - left;

    let header_rule_y = panel.min.y + PAD + TEXT_H + HEADER_PAD_BOTTOM;
    let head_top = header_rule_y + 1.0 + HEADER_MARGIN;
    let table_head = Rect::from_min_size(Pos2::new(left, head_top), Vec2::new(content_w, ROW_H));

    let buttons_top = panel.max.y - 10.0 - BTN_H;
    let banner = Rect::from_min_size(
        Pos2::new(left, buttons_top - GAP - BANNER_H),
        Vec2::new(content_w, BANNER_H),
    );
    let body_bottom = if banner_shown {
        banner.min.y
    } else {
        buttons_top - GAP
    };
    let table_body = Rect::from_min_max(
        Pos2::new(left, table_head.max.y),
        Pos2::new(right, body_bottom.max(table_head.max.y)),
    );

    let btn_w = (content_w - GAP) / 2.0;
    let buttons = [
        Rect::from_min_size(Pos2::new(left, buttons_top), Vec2::new(btn_w, BTN_H)),
        Rect::from_min_size(
            Pos2::new(left + btn_w + GAP, buttons_top),
            Vec2::new(btn_w, BTN_H),
        ),
    ];
    let close = Rect::from_min_size(
        Pos2::new(panel.max.x - PAD - CLOSE, panel.min.y + PAD - 3.0),
        Vec2::new(CLOSE, CLOSE),
    );

    ModalGeometry {
        panel,
        header_rule_y,
        table_head,
        table_body,
        banner,
        buttons,
        close,
    }
}

/// PID row `index` inside the table body (scroll offset 0 — test seam).
pub fn pid_row_rect(geo: &ModalGeometry, index: usize) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            geo.table_body.min.x,
            geo.table_body.min.y + index as f32 * ROW_H,
        ),
        Vec2::new(geo.table_body.width(), ROW_H),
    )
}

/// Left edge of table column `i` (shared by the header and the rows).
pub fn column_left(geo: &ModalGeometry, i: usize) -> f32 {
    geo.table_body.min.x + COLUMNS[..i].iter().sum::<f32>() * geo.table_body.width()
}

/// v1 `processActionButtons` label: `STOP/FORCE STOP PID <pid>`, else `... ALL`.
fn stop_label(force: bool, selected: Option<u32>) -> String {
    let target = match selected {
        Some(pid) => format!("PID {pid}"),
        None => "ALL".to_owned(),
    };
    if force {
        format!("FORCE STOP {target}")
    } else {
        format!("STOP {target}")
    }
}

/// Registers painter-only text as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (egui painter text never does on its own — T4).
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("process_detail_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Paints the modal overlay on top of everything; returns `true` when the
/// user asked to close it (✕ button or Escape).
pub fn paint(
    ui: &mut egui::Ui,
    screen: Rect,
    state: &mut ProcessDetailState,
    group: &ProcessGroup,
) -> bool {
    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        return true;
    }
    let geo = modal_geometry(screen, state.banner.is_some());

    // Backdrop: dims the dashboard and absorbs clicks meant for widgets
    // behind the modal (created after them, so hit-tests resolve to it).
    ui.allocate_rect(screen, Sense::click());
    {
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(140));
        painter.rect_filled(geo.panel, 0.0, theme::BG);
        painter.rect_stroke(
            geo.panel,
            0.0,
            Stroke::new(1.0, theme::SECONDARY),
            StrokeKind::Middle,
        );
        paint_header(painter, ui.ctx(), &geo, group);
        paint_table_head(painter, ui.ctx(), &geo);
        if let Some(text) = state.banner {
            paint_banner(painter, ui.ctx(), &geo, text);
        }
    }
    if paint_close(ui, &geo) {
        return true;
    }
    paint_buttons(ui, &geo, state, group);
    paint_table_body(ui, &geo, state, group);
    false
}

/// v1 `.process-detail-header`: bold title left, `CPU x% | MEM x` usage run
/// (bold labels) right, `#444` underline.
fn paint_header(
    painter: &egui::Painter,
    ctx: &egui::Context,
    geo: &ModalGeometry,
    group: &ProcessGroup,
) {
    let cy = geo.panel.min.y + PAD + TEXT_H / 2.0;
    label_node(ctx, &group.name);
    painter.text(
        Pos2::new(geo.panel.min.x + PAD + HEADER_INSET, cy),
        Align2::LEFT_CENTER,
        &group.name,
        theme::exo_bold(FONT_SIZE),
        theme::PRIMARY,
    );

    let right = geo.close.min.x - CLOSE_GAP;
    let mem = format::format_binary_bytes(group.mem);
    let mem_w = paint_usage_item(painter, ctx, Pos2::new(right, cy), "MEM", &mem);
    let div_x = right - mem_w - GAP;
    painter.vline(
        div_x,
        (cy - 10.0)..=(cy + 10.0),
        Stroke::new(1.0, theme::SECONDARY),
    );
    paint_usage_item(
        painter,
        ctx,
        Pos2::new(div_x - GAP, cy),
        "CPU",
        &format!("{:.2}%", group.cpu),
    );
}

/// One right-aligned usage item (bold label + regular value, v1
/// `.process-usage-label`) with its right edge at `anchor`; returns width.
fn paint_usage_item(
    painter: &egui::Painter,
    ctx: &egui::Context,
    anchor: Pos2,
    label: &str,
    value: &str,
) -> f32 {
    let (right, cy) = (anchor.x, anchor.y);
    let font = theme::exo(FONT_SIZE);
    let wv = processes::measure(ctx, font.clone(), value);
    painter.text(
        Pos2::new(right, cy),
        Align2::RIGHT_CENTER,
        value,
        font,
        theme::PRIMARY,
    );
    let bold = theme::exo_bold(FONT_SIZE);
    let wl = processes::measure(ctx, bold.clone(), label);
    painter.text(
        Pos2::new(right - wv - 4.0, cy),
        Align2::RIGHT_CENTER,
        label,
        bold,
        theme::PRIMARY,
    );
    wl + 4.0 + wv
}

/// v1 table header: bold column labels over a `#AAA` rule.
fn paint_table_head(painter: &egui::Painter, ctx: &egui::Context, geo: &ModalGeometry) {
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

/// Feedback banner (v1 has none — the POC no-op kill needs visible proof).
fn paint_banner(painter: &egui::Painter, ctx: &egui::Context, geo: &ModalGeometry, text: &str) {
    label_node(ctx, text);
    painter.text(
        geo.banner.center(),
        Align2::CENTER_CENTER,
        text,
        theme::exo(FONT_SIZE),
        theme::ERROR,
    );
}

/// v1 `.process-action-buttons`: centered buttons (v1's `#ff5e5e` hover maps
/// to the HUD white-alpha tone); a click raises the no-op kill banner.
fn paint_buttons(
    ui: &mut egui::Ui,
    geo: &ModalGeometry,
    state: &mut ProcessDetailState,
    group: &ProcessGroup,
) {
    for (i, rect) in geo.buttons.iter().enumerate() {
        let force = i == 1;
        let label = stop_label(force, state.selected_pid);
        // Q5: action buttons are clickable — pointing-hand cursor on hover.
        let resp = ui
            .allocate_rect(*rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            state.banner = Some(no_op_kill(&group.name, state.selected_pid, force));
        }
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(*rect, 0.0, processes::over(theme::BG, 0.1));
        }
        painter.rect_stroke(
            *rect,
            0.0,
            Stroke::new(1.0, theme::SECONDARY),
            StrokeKind::Middle,
        );
        label_node(ui.ctx(), &label);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            &label,
            theme::exo(FONT_SIZE),
            theme::PRIMARY,
        );
    }
}

/// Top-right close (✕) drawn as two strokes (font-glyph independent).
fn paint_close(ui: &mut egui::Ui, geo: &ModalGeometry) -> bool {
    // Q5: the ✕ is clickable — pointing-hand cursor on hover.
    let resp = ui
        .allocate_rect(geo.close, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(geo.close, 0.0, processes::over(theme::BG, 0.1));
    }
    let c = geo.close.center();
    let d = 7.0;
    let stroke = Stroke::new(1.5, theme::PRIMARY);
    painter.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    painter.line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
    label_node(ui.ctx(), "Close");
    resp.clicked()
}

/// Scrollable PID table (v1 OverlayScrollbars body): row clicks toggle the
/// selection; the selected row gets v1 `.selected-row` white-alpha fill.
fn paint_table_body(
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

/// The five value cells of one PID row (v1 td: 8px pad, left-aligned,
/// ellipsized command).
fn paint_pid_row_cells(
    painter: &egui::Painter,
    ctx: &egui::Context,
    geo: &ModalGeometry,
    row: &Rect,
    inst: &ProcessInstance,
) {
    let font = theme::exo(FONT_SIZE);
    let cy = row.min.y + CELL_PAD + TEXT_H / 2.0;
    let cmd_w = COLUMNS[2] * geo.table_body.width() - 2.0 * CELL_PAD;
    let values = [
        inst.pid.to_string(),
        inst.name.clone(),
        processes::truncate(ctx, &font, &inst.command, cmd_w),
        format!("{:.2}%", inst.cpu),
        format::format_binary_bytes(inst.mem),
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

#[cfg(test)]
mod tests;
