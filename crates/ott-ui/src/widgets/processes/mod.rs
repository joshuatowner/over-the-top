//! Processes list widget — v1 `ProcessList` (`src/ts/ui/process/list/**`,
//! styles in `scss/theme/modern/main.scss`): a `CPU / MEM` legend with sort
//! toggles over a scrollable row list under the R2 framing tag band (the
//! `PROCESS` title rides the shared tag rule); value cells carry v1's faint
//! usage tint `rgba(255,255,255, pct·12/255)` (entry.tsx).
//!
//! R4 polish: the value columns tighten (56/76px, was 85/85) and the
//! container/name paddings slim so the name band wins the freed width —
//! `chrome` / `cargo` / `ott-ui` / `node` render unclipped at 1440×900 and
//! each row carries a crisp inline CPU micro-bar (`#FFFFFF` fill on a
//! `#333333` track, C6/C10 echo) between the name and the CPU reading.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::{ProcessGroup, ProcessSort};

use crate::{format, theme};

/// v1 body font size for process rows (`common.scss`: 15px) — Q3 scale
/// value step, shared with every ledger row on the HUD.
const FONT_SIZE: f32 = theme::VALUE_SIZE;
/// 15px Exo text line box (rows wrap it in 8px padding + 1px rule).
const TEXT_HEIGHT: f32 = 18.0;
/// Row pitch: text + 8+8 padding + 1px separator (the reference
/// `processes_list.png` measures 35px between row baselines).
pub const ROW_HEIGHT: f32 = TEXT_HEIGHT + 16.0 + 1.0;
/// R2 framing tag band above the v1 legend: the section tag rule +
/// micro-caps title occupy it, so the legend carries no duplicate title.
pub const TAG_BAND: f32 = 20.0;
/// v1 legend band: 8px bottom padding + text + 1px rule.
const BUTTON_HEIGHT: f32 = TEXT_HEIGHT + 8.0 + 1.0;
/// Legend row: R2 tag band + v1 legend band (`.process-legend` + tag).
pub const LEGEND_HEIGHT: f32 = TAG_BAND + BUTTON_HEIGHT;
/// Right-aligned value column widths (R4: tightened from v1's 85px — the CPU
/// column fits the widest live reading `233.00`; the freed width goes to the
/// process-name band). The MEM column clears the widest mock reading
/// `320.0 MiB` plus an 8px air gap to the CPU text; rarer wider readings
/// overflow a few px into that air, still clear of the CPU text.
const CPU_COL_WIDTH: f32 = 56.0;
const MEM_COL_WIDTH: f32 = 78.0;
/// `.process-container` horizontal padding and 1px side borders (R4: 4px,
/// was v1's 10px — the extra width goes to the name band).
const CONTAINER_PAD_X: f32 = 4.0;
const SIDE_BORDER: f32 = 1.0;
/// `.process-entry` horizontal padding around name / value text (R4: 4px,
/// was v1's 5px).
const ENTRY_PAD_X: f32 = 4.0;
/// R4 CPU micro-bar column (C6/C10 echo): a fixed-width track slot between
/// the name band and the CPU value column, with air on both sides. 18px on
/// the 250px standard panel keeps the same share C6/C10 give their bars.
const BAR_WIDTH: f32 = 18.0;
const BAR_HEIGHT: f32 = 3.0;
const NAME_GAP: f32 = 3.0;
const BAR_GAP: f32 = 2.0;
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
    let width = if is_mem { MEM_COL_WIDTH } else { CPU_COL_WIDTH };
    let right = geo.value_right - if is_mem { 0.0 } else { MEM_COL_WIDTH };
    Rect::from_min_size(Pos2::new(right - width, top), Vec2::new(width, ROW_HEIGHT))
}

/// Rect of a row's CPU micro-bar track: a fixed slot in the gap band left of
/// the CPU value column, vertically centered in the row (C6/C10 echo).
pub fn bar_cell(cpu_cell: &Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            cpu_cell.min.x - BAR_GAP - BAR_WIDTH,
            cpu_cell.min.y + (ROW_HEIGHT - BAR_HEIGHT) / 2.0,
        ),
        Vec2::new(BAR_WIDTH, BAR_HEIGHT),
    )
}

/// Fill width of the micro-bar for a normalized 0–1 CPU fraction (clamped):
/// a 233%-of-one-core process on any host saturates the track, never overflows.
pub fn bar_fill_width(cpu_frac: f32) -> f32 {
    BAR_WIDTH * cpu_frac.clamp(0.0, 1.0)
}

/// Width of the process-name band (name text left edge → bar column), the
/// space R4 frees for unclipped names.
pub fn name_width(geo: &ListGeometry) -> f32 {
    let cpu = value_cell(geo, 0, false);
    let bar = bar_cell(&cpu);
    (bar.min.x - NAME_GAP - geo.name_x).max(0.0)
}

/// The painted column rects of one row in content space: name band, CPU
/// micro-bar slot and the two value cells, so the painter and the tests share
/// one row geometry.
#[derive(Debug, Clone, Copy)]
struct RowRects {
    /// Name text left edge.
    name_x: f32,
    /// Name band right edge (bar column minus its air gap).
    name_right: f32,
    /// CPU value cell.
    cpu: Rect,
    /// CPU micro-bar track.
    bar: Rect,
    /// MEM value cell.
    mem: Rect,
}

/// Derive [`RowRects`] from the content-space name x, the value-column right
/// edge and the row top (the scroll origin shifts widget geometry while
/// scrolling).
fn row_rects(name_x: f32, value_right: f32, row_top: f32) -> RowRects {
    let mem = Rect::from_min_size(
        Pos2::new(value_right - MEM_COL_WIDTH, row_top),
        Vec2::new(MEM_COL_WIDTH, ROW_HEIGHT),
    );
    let cpu = Rect::from_min_size(
        Pos2::new(mem.min.x - CPU_COL_WIDTH, row_top),
        Vec2::new(CPU_COL_WIDTH, ROW_HEIGHT),
    );
    let bar = bar_cell(&cpu);
    RowRects {
        name_x,
        name_right: bar.min.x - NAME_GAP,
        cpu,
        bar,
        mem,
    }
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

/// V-6/V-7: y positions of the dim filler hairlines below a ledger list —
/// one per row pitch from the first hypothetical empty row down to the panel
/// bottom, empty once the real rows fill or overflow the tray. The dim
/// `HAIRLINE` tone keeps them clearly below the real `#444` separators:
/// ruled empty slots, never ghost data.
pub fn ledger_filler_rule_ys(rect: Rect, legend_height: f32, rows: usize) -> Vec<f32> {
    let mut ys = Vec::new();
    let mut row = rows as f32 + 1.0;
    loop {
        let y = rect.min.y + legend_height + row * ROW_HEIGHT - 0.5;
        if y > rect.max.y - 0.5 {
            return ys;
        }
        ys.push(y);
        row += 1.0;
    }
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
    // `max_rect` (not `min_rect`): the allocated widget rect on a fresh top-level `Ui::new`.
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

    // Zero the layout spacing so the legend button and scroll viewport start
    // exactly at the allocated edges (v1 has no inter-item gap), then restore.
    let prev_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    paint_legend(ui, &geo, sort);

    // Scrollable row list (v1 OverlayScrollbars region).
    let clicked = egui::ScrollArea::vertical()
        .id_salt("processes_list")
        .content_margin(egui::Margin::ZERO)
        .show(ui, |ui| paint_rows(ui, &geo, &rows, max_mem_bytes))
        .inner;
    // V-7: dim filler hairlines rule the empty tray below the last row.
    let filler = Stroke::new(SIDE_BORDER, theme::HAIRLINE);
    let entry = (geo.name_x - 2.0 * ENTRY_PAD_X)..=(geo.value_right + ENTRY_PAD_X);
    for y in ledger_filler_rule_ys(rect, LEGEND_HEIGHT, rows.len()) {
        ui.painter().hline(entry.clone(), y, filler);
    }
    ui.spacing_mut().item_spacing = prev_spacing;
    clicked
}

/// The v1 legend row under the R2 tag band: two sort-toggle buttons right
/// (caret on the active column), `#AAA` underline. R2: the `PROCESS` title
/// rides the shared framing tag rule above — no duplicate label here.
fn paint_legend(ui: &mut egui::Ui, geo: &ListGeometry, sort: &mut ProcessSort) {
    let rect = geo.rect;

    // MEM flush right, CPU left of it (v1 95px buttons). R4 anchors each
    // button's right edge to its value column so the headers sit straight
    // above the `CPU` / `MEM` readings they toggle.
    for is_mem in [false, true] {
        let cell = value_cell(geo, 0, is_mem);
        let button = Rect::from_min_size(
            Pos2::new(cell.max.x - LEGEND_BUTTON_WIDTH, rect.min.y + TAG_BAND),
            Vec2::new(LEGEND_BUTTON_WIDTH, BUTTON_HEIGHT),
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

    let resp = ui.allocate_rect(*button, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        *sort = active;
    }

    let font = theme::exo_bold(FONT_SIZE);
    let text_right = button.max.x - ENTRY_PAD_X;
    let text_cy = button.min.y + TEXT_HEIGHT / 2.0;
    let painter = ui.painter();
    // R1: column headers step down to INK_SUB; the active-sort caret stays
    // PRIMARY so the sorted column still reads as the live state.
    painter.text(
        Pos2::new(text_right, text_cy),
        Align2::RIGHT_CENTER,
        label,
        font.clone(),
        theme::INK_SUB,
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

/// O2 virtualization window (REDRAW_AUDIT §3.1): the row indices whose
/// [y, y + ROW_HEIGHT) band intersects the scroll viewport. The clip rect
/// is the viewport (screen space) and `origin` (the scroll content origin,
/// `ui.max_rect().min`) shifts with the scroll offset; floor/ceil include
/// partially visible edge rows. Shared by the painter and the unit tests.
fn visible_row_window(clip: Rect, origin: Pos2, row_count: usize) -> std::ops::Range<usize> {
    let first = (((clip.min.y - origin.y) / ROW_HEIGHT).floor().max(0.0)) as usize;
    let last = ((((clip.max.y - origin.y) / ROW_HEIGHT).ceil()).max(0.0)) as usize;
    let first = first.min(row_count);
    first..last.clamp(first, row_count)
}

/// Row list inside the scroll area: hover highlight, value tints,
/// separators, ellipsized name, right-aligned CPU / MEM values. All rects
/// are absolute screen coordinates anchored at the scroll content origin
/// (`ui.max_rect().min`, which the scroll area shifts while scrolling).
/// Returns the name of the clicked row (T35: opens the detail modal).
///
/// O2 virtualization: only [`visible_row_window`] rows are allocated,
/// ellipsized and painted — the viewport shows ~12–14 of the hundreds of
/// rows, and the old all-rows loop made ~94% of this widget's cost
/// off-screen work. Off-screen rows can never receive pointer input anyway
/// (egui intersects interaction rects with the clip rect), so skipping them
/// is behavior-identical.
fn paint_rows(
    ui: &mut egui::Ui,
    geo: &ListGeometry,
    rows: &[ProcessGroup],
    max_mem_bytes: u64,
) -> Option<String> {
    let origin = ui.max_rect().min;
    let window = visible_row_window(ui.clip_rect(), origin, rows.len());
    // Keep egui's auto-ids index-stable across scroll positions — the same
    // trick `ScrollArea::show_rows` uses — so a row's hover/click id matches
    // the unvirtualized layout.
    ui.skip_ahead_auto_ids(window.start);

    // Geometry deltas of the widget rect into content space.
    let dx = origin.x - geo.list.min.x;
    let entry_left = geo.name_x - 2.0 * ENTRY_PAD_X + dx;
    let entry_right = geo.value_right + ENTRY_PAD_X + dx;
    let value_right = geo.value_right + dx;
    let mut clicked: Option<String> = None;

    for i in window {
        let group = &rows[i];
        let row = Rect::from_min_size(
            origin + Vec2::new(0.0, i as f32 * ROW_HEIGHT),
            Vec2::new(geo.list.width(), ROW_HEIGHT),
        );
        let resp = ui.allocate_rect(row, Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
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
        let cells = row_rects(geo.name_x + dx, value_right, row.min.y);
        {
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(row, 0.0, over(theme::BG, HOVER_ALPHA));
            }
            painter.rect_filled(cells.cpu, 0.0, cell_tint(cpu_pct, hovered));
            painter.rect_filled(cells.mem, 0.0, cell_tint(mem_pct, hovered));
            // R4 CPU micro-bar: `#333333` track slot with a `#FFFFFF` fill
            // proportional to the normalized CPU share (C6/C10 echo).
            painter.rect_filled(cells.bar, 0.0, theme::FEATURE_BG);
            let fill_w = bar_fill_width(cpu_pct);
            if fill_w > 0.0 {
                painter.rect_filled(
                    Rect::from_min_size(cells.bar.min, Vec2::new(fill_w, cells.bar.height())),
                    0.0,
                    theme::PRIMARY,
                );
            }
            painter.hline(
                entry_left..=entry_right,
                row.max.y - 0.5,
                Stroke::new(SIDE_BORDER, SEPARATOR),
            );
        }
        paint_row_text(ui, group, &cells);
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

/// Name + two value runs of one row (absolute screen coordinates). The name
/// band ends at `cells.name_right` (the bar column minus its air gap).
fn paint_row_text(ui: &mut egui::Ui, group: &ProcessGroup, cells: &RowRects) {
    let font = theme::exo(FONT_SIZE);
    let cy = cells.cpu.min.y + ROW_HEIGHT / 2.0;
    let painter = ui.painter();

    label_node(ui.ctx(), &group.name);
    let name_w = (cells.name_right - cells.name_x).max(0.0);
    let name = truncate(ui.ctx(), &font, &group.name, name_w);
    painter.text(
        Pos2::new(cells.name_x, cy),
        Align2::LEFT_CENTER,
        &name,
        font.clone(),
        theme::PRIMARY,
    );

    let cpu = format!("{:.2}", group.cpu);
    painter.text(
        Pos2::new(cells.cpu.max.x - ENTRY_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &cpu,
        font.clone(),
        theme::PRIMARY,
    );
    let mem = format::format_binary_bytes(group.mem);
    painter.text(
        Pos2::new(cells.mem.max.x - ENTRY_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &mem,
        font,
        theme::PRIMARY,
    );
}

#[cfg(test)]
mod tests;
