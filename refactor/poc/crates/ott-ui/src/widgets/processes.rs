//! Processes list widget — v1 `ProcessList` (`src/ts/ui/process/list/**`,
//! styles in `scss/theme/modern/main.scss`): a bold `PROCESS / CPU / MEM`
//! legend with sort toggles over a scrollable row list; value cells carry
//! v1's faint usage tint `rgba(255,255,255, pct·12/255)` (entry.tsx).

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::{ProcessGroup, ProcessSort};

use crate::{format, theme};

/// v1 body font size for process rows (`common.scss`: 15px).
const FONT_SIZE: f32 = 15.0;
/// 15px Exo text line box (rows wrap it in 8px padding + 1px rule).
const TEXT_HEIGHT: f32 = 18.0;
/// Row pitch: text + 8+8 padding + 1px separator (the reference
/// `processes_list.png` measures 35px between row baselines).
pub const ROW_HEIGHT: f32 = TEXT_HEIGHT + 16.0 + 1.0;
/// Legend row: no top padding (`.process-legend`), 8px bottom + 1px rule.
pub const LEGEND_HEIGHT: f32 = TEXT_HEIGHT + 8.0 + 1.0;
/// Right-aligned value column width (v1 `.process-value { width: 85px }`).
const VALUE_COL_WIDTH: f32 = 85.0;
/// `.process-container` horizontal padding and 1px side borders.
const CONTAINER_PAD_X: f32 = 10.0;
const SIDE_BORDER: f32 = 1.0;
/// `.process-entry` / `.process-name` horizontal padding (5px each).
const ENTRY_PAD_X: f32 = 5.0;
/// v1 `.process-legend button { width: 95px }` sort-toggle hit area.
const LEGEND_BUTTON_WIDTH: f32 = 95.0;
/// Row separator `#444444` (v1 `.process-entry` border-bottom).
const SEPARATOR: Color32 = theme::SECONDARY;
/// Legend underline `#AAA` (v1 `.process-legend` border-bottom).
const LEGEND_RULE: Color32 = Color32::from_gray(170);
/// v1 row hover highlight `rgba(255,255,255,0.1)`.
const HOVER_ALPHA: f32 = 0.1;
/// v1 value-cell tint ceiling `rgba(255,255,255, pct·12/255)` (entry.tsx).
const TINT_CEIL: f32 = 12.0 / 255.0;

/// Pure list geometry (v1 SCSS paddings), shared by the painter, the unit
/// tests and the snapshot pixel probes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListGeometry {
    /// Widget rect this geometry was derived from.
    pub rect: Rect,
    /// Row body rect below the legend rule (widget space).
    pub list: Rect,
    /// Absolute x of the process-name text (entry + name padding).
    pub name_x: f32,
    /// Absolute right edge of the right-aligned value columns.
    pub value_right: f32,
}

/// Derive [`ListGeometry`] from a widget rect (v1 `.process-container` /
/// `.process-entry` / `.process-name` / `.process-value` paddings).
pub fn geometry(rect: Rect) -> ListGeometry {
    let entry_left = rect.min.x + SIDE_BORDER + CONTAINER_PAD_X;
    let entry_right = rect.max.x - SIDE_BORDER - CONTAINER_PAD_X;
    ListGeometry {
        rect,
        list: Rect::from_min_max(Pos2::new(rect.min.x, rect.min.y + LEGEND_HEIGHT), rect.max),
        name_x: entry_left + 2.0 * ENTRY_PAD_X,
        value_right: entry_right - ENTRY_PAD_X,
    }
}

/// Rect of a row's CPU (`is_mem == false`) / MEM value cell in widget space.
pub fn value_cell(geo: &ListGeometry, row_index: usize, is_mem: bool) -> Rect {
    let top = geo.list.min.y + row_index as f32 * ROW_HEIGHT;
    let right = geo.value_right - if is_mem { 0.0 } else { VALUE_COL_WIDTH };
    Rect::from_min_size(
        Pos2::new(right - VALUE_COL_WIDTH, top),
        Vec2::new(VALUE_COL_WIDTH, ROW_HEIGHT),
    )
}

/// Composite `white_alpha` over `base` (v1 rgba layering). Shared with the
/// process-detail modal (T35 hover/selected-row tones).
pub fn over(base: Color32, white_alpha: f32) -> Color32 {
    let f = |c: u8| (f32::from(c) * (1.0 - white_alpha) + 255.0 * white_alpha).round() as u8;
    Color32::from_rgb(f(base.r()), f(base.g()), f(base.b()))
}

/// v1 entry.tsx value-cell background: usage tint over the row background,
/// which itself carries the hover highlight when hovered.
pub fn cell_tint(usage_pct: f32, hovered: bool) -> Color32 {
    let base = if hovered {
        over(theme::BG, HOVER_ALPHA)
    } else {
        theme::BG
    };
    over(base, usage_pct.clamp(0.0, 1.0) * TINT_CEIL)
}

/// Rows in display order for `sort` (v1 `sortEntries`: descending; the
/// stable name tie-break lives in [`ott_core::sort_groups`]).
pub fn sorted_rows(groups: &[ProcessGroup], sort: ProcessSort) -> Vec<ProcessGroup> {
    let mut rows = groups.to_vec();
    ott_core::sort_groups(&mut rows, sort);
    rows
}

/// Register a painter-only string as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (egui painter text never does on its own).
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("processes_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Measure `text` in `font` (galley width in points). Shared (T35).
pub fn measure(ctx: &egui::Context, font: FontId, text: &str) -> f32 {
    ctx.fonts_mut(|f| {
        let galley = f.layout_job(egui::text::LayoutJob::simple(
            text.to_owned(),
            font,
            theme::PRIMARY,
            f32::INFINITY,
        ));
        galley.rect.width()
    })
}

/// Ellipsize `text` to fit `max_w` (v1 `text-overflow: ellipsis`). Shared (T35).
pub fn truncate(ctx: &egui::Context, font: &FontId, text: &str, max_w: f32) -> String {
    if measure(ctx, font.clone(), text) <= max_w {
        return text.to_owned();
    }
    let mut kept = String::new();
    for ch in text.chars() {
        let next = format!("{kept}{ch}");
        if measure(ctx, font.clone(), &format!("{next}…")) > max_w {
            break;
        }
        kept = next;
    }
    format!("{kept}…")
}

/// Paint the whole processes widget into the allocated child ui. Returns the
/// name of the clicked process group (T35: opens the detail modal).
pub fn paint(
    ui: &mut egui::Ui,
    groups: &[ProcessGroup],
    max_mem_bytes: u64,
    sort: &mut ProcessSort,
) -> Option<String> {
    // `max_rect` (not `min_rect`) is the allocated widget rect on a fresh
    // top-level `Ui::new` — `min_rect` only spans the used area so far.
    let rect = ui.max_rect();
    let geo = geometry(rect);
    let rows = sorted_rows(groups, *sort);

    // v1 `.process-container` 1px #444 side borders.
    {
        let painter = ui.painter();
        let side = Stroke::new(SIDE_BORDER, SEPARATOR);
        painter.vline(rect.min.x + 0.5, rect.min.y..=rect.max.y, side);
        painter.vline(rect.max.x - 0.5, rect.min.y..=rect.max.y, side);
    }

    // Zero the layout spacing for the whole widget so the legend button's
    // cursor advance and the scroll viewport start exactly at the allocated
    // edges (v1 has no inter-item gap), then restore the style.
    let prev_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    paint_legend(ui, &geo, sort);

    // Scrollable row list (v1 OverlayScrollbars region).
    let clicked = egui::ScrollArea::vertical()
        .id_salt("processes_list")
        .content_margin(egui::Margin::ZERO)
        .show(ui, |ui| paint_rows(ui, &geo, &rows, max_mem_bytes))
        .inner;
    ui.spacing_mut().item_spacing = prev_spacing;
    clicked
}

/// The `PROCESS / CPU / MEM` legend: bold title left, two sort-toggle
/// buttons right (caret on the active column), `#AAA` underline.
fn paint_legend(ui: &mut egui::Ui, geo: &ListGeometry, sort: &mut ProcessSort) {
    let rect = geo.rect;
    let text_cy = rect.min.y + TEXT_HEIGHT / 2.0;

    let title = "PROCESS";
    label_node(ui.ctx(), title);
    {
        let painter = ui.painter();
        painter.text(
            Pos2::new(geo.name_x, text_cy),
            Align2::LEFT_CENTER,
            title,
            theme::exo_bold(FONT_SIZE),
            theme::PRIMARY,
        );
    }

    // MEM flush right, CPU left of it (v1 95px buttons, right-aligned text).
    for is_mem in [false, true] {
        let right = geo.value_right - if is_mem { 0.0 } else { LEGEND_BUTTON_WIDTH };
        let button = Rect::from_min_size(
            Pos2::new(right - LEGEND_BUTTON_WIDTH, rect.min.y),
            Vec2::new(LEGEND_BUTTON_WIDTH, LEGEND_HEIGHT),
        );
        paint_legend_button(ui, &button, is_mem, sort);
    }

    ui.painter().hline(
        (rect.min.x + SIDE_BORDER)..=(rect.max.x - SIDE_BORDER),
        rect.min.y + LEGEND_HEIGHT - 0.5,
        Stroke::new(SIDE_BORDER, LEGEND_RULE),
    );
}

/// One legend sort toggle: label, active-caret, click-to-sort.
fn paint_legend_button(ui: &mut egui::Ui, button: &Rect, is_mem: bool, sort: &mut ProcessSort) {
    let active = if is_mem {
        ProcessSort::Mem
    } else {
        ProcessSort::Cpu
    };
    let label = if is_mem { "MEM" } else { "CPU" };
    label_node(ui.ctx(), label);

    if ui.allocate_rect(*button, Sense::click()).clicked() {
        *sort = active;
    }

    let font = theme::exo_bold(FONT_SIZE);
    let text_right = button.max.x - ENTRY_PAD_X;
    let text_cy = button.min.y + TEXT_HEIGHT / 2.0;
    let painter = ui.painter();
    painter.text(
        Pos2::new(text_right, text_cy),
        Align2::RIGHT_CENTER,
        label,
        font.clone(),
        theme::PRIMARY,
    );
    if *sort == active {
        // MdArrowDropDown caret left of the active label.
        let text_left = text_right - measure(ui.ctx(), font, label);
        let x = text_left - 12.0;
        let pts = vec![
            Pos2::new(x, text_cy - 3.0),
            Pos2::new(x + 8.0, text_cy - 3.0),
            Pos2::new(x + 4.0, text_cy + 3.0),
        ];
        painter.add(egui::epaint::Shape::convex_polygon(
            pts,
            theme::PRIMARY,
            Stroke::NONE,
        ));
    }
}

/// Row list inside the scroll area: hover highlight, value tints,
/// separators, ellipsized name, right-aligned CPU / MEM values. All rects
/// are absolute screen coordinates anchored at the scroll content origin
/// (`ui.max_rect().min`, which the scroll area shifts while scrolling).
/// Returns the name of the clicked row (T35: opens the detail modal).
fn paint_rows(
    ui: &mut egui::Ui,
    geo: &ListGeometry,
    rows: &[ProcessGroup],
    max_mem_bytes: u64,
) -> Option<String> {
    let origin = ui.max_rect().min;
    // Geometry deltas of the widget rect into content space.
    let dx = origin.x - geo.list.min.x;
    let entry_left = geo.name_x - 2.0 * ENTRY_PAD_X + dx;
    let entry_right = geo.value_right + ENTRY_PAD_X + dx;
    let value_right = geo.value_right + dx;
    let mut clicked: Option<String> = None;

    for (i, group) in rows.iter().enumerate() {
        let row = Rect::from_min_size(
            origin + Vec2::new(0.0, i as f32 * ROW_HEIGHT),
            Vec2::new(geo.list.width(), ROW_HEIGHT),
        );
        let resp = ui.allocate_rect(row, Sense::click());
        let hovered = resp.hovered();
        if resp.clicked() && clicked.is_none() {
            clicked = Some(group.name.clone());
        }
        let cpu_pct = group.cpu / 100.0;
        let mem_pct = if max_mem_bytes > 0 {
            group.mem as f32 / max_mem_bytes as f32
        } else {
            0.0
        };
        let cpu_cell = Rect::from_min_size(
            Pos2::new(value_right - 2.0 * VALUE_COL_WIDTH, row.min.y),
            Vec2::new(VALUE_COL_WIDTH, ROW_HEIGHT),
        );
        let mem_cell = Rect::from_min_size(
            Pos2::new(value_right - VALUE_COL_WIDTH, row.min.y),
            Vec2::new(VALUE_COL_WIDTH, ROW_HEIGHT),
        );
        {
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(row, 0.0, over(theme::BG, HOVER_ALPHA));
            }
            painter.rect_filled(cpu_cell, 0.0, cell_tint(cpu_pct, hovered));
            painter.rect_filled(mem_cell, 0.0, cell_tint(mem_pct, hovered));
            painter.hline(
                entry_left..=entry_right,
                row.max.y - 0.5,
                Stroke::new(SIDE_BORDER, SEPARATOR),
            );
        }
        paint_row_text(ui, group, geo.name_x + dx, &cpu_cell, &mem_cell);
    }

    // Reserve the full content height so the scroll range covers every row.
    if !rows.is_empty() {
        let content_h = rows.len() as f32 * ROW_HEIGHT;
        ui.allocate_rect(
            Rect::from_min_size(origin, Vec2::new(geo.list.width(), content_h)),
            Sense::hover(),
        );
    }
    clicked
}

/// Name + two value runs of one row (absolute screen coordinates).
fn paint_row_text(
    ui: &mut egui::Ui,
    group: &ProcessGroup,
    name_x: f32,
    cpu_cell: &Rect,
    mem_cell: &Rect,
) {
    let font = theme::exo(FONT_SIZE);
    let cy = cpu_cell.min.y + ROW_HEIGHT / 2.0;
    let painter = ui.painter();

    label_node(ui.ctx(), &group.name);
    let name_w = (cpu_cell.min.x - 4.0 - name_x).max(0.0);
    let name = truncate(ui.ctx(), &font, &group.name, name_w);
    painter.text(
        Pos2::new(name_x, cy),
        Align2::LEFT_CENTER,
        &name,
        font.clone(),
        theme::PRIMARY,
    );

    let cpu = format!("{:.2}", group.cpu);
    painter.text(
        Pos2::new(cpu_cell.max.x - ENTRY_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &cpu,
        font.clone(),
        theme::PRIMARY,
    );
    let mem = format::format_binary_bytes(group.mem);
    painter.text(
        Pos2::new(mem_cell.max.x - ENTRY_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &mem,
        font,
        theme::PRIMARY,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    fn group(name: &str, cpu: f32, mem_mib: u64) -> ProcessGroup {
        ProcessGroup {
            name: name.to_owned(),
            cpu,
            mem: mem_mib * MIB,
            processes: Vec::new(),
        }
    }

    fn names(rows: &[ProcessGroup]) -> Vec<&str> {
        rows.iter().map(|g| g.name.as_str()).collect()
    }

    /// v1 `sortEntries`: CPU desc by default, MEM desc on toggle.
    #[test]
    fn sorted_rows_cpu_desc_default_and_mem_desc_on_toggle() {
        let groups = vec![
            group("chrome", 28.5, 1031),
            group("cargo", 88.0, 320),
            group("node", 15.5, 275),
        ];
        assert_eq!(ProcessSort::default(), ProcessSort::Cpu);
        assert_eq!(
            names(&sorted_rows(&groups, ProcessSort::Cpu)),
            ["cargo", "chrome", "node"]
        );
        assert_eq!(
            names(&sorted_rows(&groups, ProcessSort::Mem)),
            ["chrome", "cargo", "node"]
        );
    }

    /// v1 SCSS paddings: 85px right-aligned columns, 35px row pitch below the
    /// legend rule, name left of the CPU column.
    #[test]
    fn geometry_columns_right_aligned_at_35px_pitch() {
        let rect = Rect::from_min_size(Pos2::new(1145.0, 375.0), Vec2::new(250.0, 150.0));
        let geo = geometry(rect);
        assert_eq!(geo.list.min.y, rect.min.y + LEGEND_HEIGHT);
        assert_eq!(
            geo.value_right,
            rect.max.x - SIDE_BORDER - CONTAINER_PAD_X - ENTRY_PAD_X
        );

        let mem = value_cell(&geo, 0, true);
        assert_eq!(mem.width(), VALUE_COL_WIDTH);
        assert_eq!(mem.max.x, geo.value_right);
        let cpu = value_cell(&geo, 0, false);
        assert_eq!(cpu.max.x, mem.min.x);
        assert!(geo.name_x < cpu.min.x);

        assert_eq!(
            value_cell(&geo, 1, false).min.y - value_cell(&geo, 0, false).min.y,
            ROW_HEIGHT
        );
        assert_eq!(ROW_HEIGHT, 35.0);
    }

    /// v1 entry.tsx tint: white alpha `pct·12/255` over BG (hover first).
    #[test]
    fn tint_layers_hover_then_usage_and_clamps() {
        assert_eq!(cell_tint(0.0, false), theme::BG);
        assert_eq!(cell_tint(1.0, false), over(theme::BG, TINT_CEIL));
        assert_eq!(cell_tint(5.0, false), cell_tint(1.0, false));
        assert_eq!(
            cell_tint(1.0, true),
            over(over(theme::BG, HOVER_ALPHA), TINT_CEIL)
        );
        // cargo's 88%: a few grey steps above the `#242424` background.
        let cargo = cell_tint(0.88, false);
        assert!((40..=50).contains(&cargo.r()), "cargo tint got {cargo:?}");
        // The tint ceiling stays far below the `#444444` separators.
        assert!(cargo.r() < SEPARATOR.r());
    }
}
