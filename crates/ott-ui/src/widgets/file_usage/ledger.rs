//! FU5 ledger column: the Option A redesign's crisp children list — FUP3
//! compact 30..34 px single-line rows (`NAME | share bar | SIZE %` — DF8:
//! the bar reads the row's share of the current directory and Size + %
//! share ONE unified right-hand run: bold white `52.3 GB` + quiet dim
//! `40.9%`) under clickable NAME/SIZE sort headers, inside a vertical
//! scroll area, a hairline separator under every row, a subtle hover lift
//! and click-to-drill. The r2 two-line row (name + coverage chips over an
//! underline bar, GB + count meta, hover Reveal/Copy icons, copy-feedback
//! footnote) is retired: coverage honesty lives in the viz (sunburst/
//! treemap chips and boundary stubs), the ledger row stays a clean aligned
//! grid (v0134 mocks requirement 7). Overflow scrolls — the old silent row
//! drop is gone.
//!
//! FI3a: the current directory's bounded loose-file ledger
//! (`FileNode::direct_files`) sorts into the same list as the child dirs
//! (the active Name/Size column), each cleanly marked non-drillable — dim
//! dot marker, default cursor, click no-op — and the single
//! `<N> other files` tail appends last. An empty-ledger folder renders
//! exactly the old children list.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{theme, widgets::processes};

use super::{comma, gb1, label_node, FileUsageState, ScanState, SortCol};
// QW8b/N7 line-budget split: the even-pitch grammar lives in `pitch`
// (re-exported here so the widget's public surface stays put).
pub use super::pitch::{ledger_pitch, ROW_PITCH_MAX, ROW_PITCH_MIN};

/// Row text inset from the panel left.
pub const ROW_PAD_X: f32 = 12.0;
/// Name-lane width (px): the mock's fixed lane before the bar (`px + 190`).
pub const NAME_LANE: f32 = 190.0;
/// Proportional bar lane width (px — the mock's fixed 120px lane).
pub const BAR_W: f32 = 120.0;
/// Bar height (px).
pub const BAR_H: f32 = 4.0;
/// Gap between the bold size string and the dim percent inside the unified
/// value run (DF8: one right-hand column, two ink weights).
pub const RUN_GAP: f32 = 10.0;
/// Clearance kept between the bar lane and this frame's widest size string
/// on narrow panes (the mock's fixed anchors assume the 556px expanded
/// pane; the clamp only bites on narrow panes).
pub const RUN_CLEAR: f32 = 8.0;
/// Scroll-viewport bottom inset (the mock's 3px clip margin).
pub const VIEW_BOT_INSET: f32 = 3.0;
/// Boundary-row count meta (r2: the dashed `— NOT SCANNED` stub).
pub const NOT_SCANNED: &str = "NOT SCANNED";
/// The rows scroll viewport's egui id.
pub const ROWS_SCROLL_ID: &str = "fu_ledger_rows";
/// FI3a: the loose-file dot marker's radius (px) — the dim `circle_filled`
/// dot marking a non-drillable row (a direct file or the tail).
pub const FILE_DOT_R: f32 = 2.0;
/// FI3a: the file-row name indent (px) past the dot marker — the name
/// lane shifts right so the marker never collides with the text.
pub const FILE_NAME_SHIFT: f32 = 12.0;

/// FI3a line-budget split: the merged row list (the row record + builder —
/// child dirs + the current directory's loose-file ledger + the
/// other-files tail), re-exported so the widget's surface stays put.
mod rows;
pub(super) use rows::{ledger_rows, LedgerRow};

/// The whole ledger column: framed panel, caption strip and the scrolling
/// children list.
pub fn paint_ledger(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) {
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    paint_sort_headers(ui, rect, state);
    // FI3a: the merged rows — child dirs + the current directory's
    // loose-file ledger (sorted together), the other-files tail last.
    let rows: Vec<LedgerRow> = ledger_rows(state);
    let rows_top = rect.min.y + super::chrome::CAP_H + 1.0;
    let viewport = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rows_top),
        Pos2::new(
            rect.max.x - 1.0,
            (rect.max.y - VIEW_BOT_INSET).max(rows_top),
        ),
    );
    // QW8b/N7: the pitch absorbs the column's slack (capped) so a short
    // list fills the pane; an overflowing list scrolls at the floor pitch.
    let pitch = ledger_pitch(viewport.height(), rows.len());
    let parent_gb = state
        .node(state.current())
        .map(|n| n.size_bytes)
        .unwrap_or(0);
    // PA5 FU-1: in-flight row totals are the arena snapshot — GB figures `∼`.
    let scanning = matches!(state.state(), ScanState::Scanning);
    // DF8: the unified value run — the dim percent right-anchored at the
    // panel edge, the bold size on a frame-stable slot left of it (the
    // widest possible `100.0%` keeps every row's size right edge aligned),
    // and the bar lane clamped clear of this frame's widest size string.
    let run_right = rect.max.x - ROW_PAD_X;
    let pct_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), "100.0%");
    let size_font = theme::exo_bold(theme::LABEL_SIZE);
    let size_w = rows
        .iter()
        .map(|r| {
            processes::measure(
                ui.ctx(),
                size_font.clone(),
                &row_size_text(&r.node, scanning),
            )
        })
        .fold(0.0, f32::max);
    let cols = RowCols {
        run_right,
        size_right: run_right - pct_w - RUN_GAP,
        size_w,
    };
    let mut body = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique(ROWS_SCROLL_ID),
        egui::UiBuilder::new().max_rect(viewport),
    );
    // Zero the layout spacing so the scroll viewport starts exactly at the
    // body edges (the GN-ledger / sysinfo-list pattern).
    let prev_spacing = body.spacing().item_spacing;
    body.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt(ROWS_SCROLL_ID)
        .content_margin(egui::Margin::ZERO)
        .show(&mut body, |ui| {
            let origin = ui.max_rect().min;
            // One allocation reserves the full row extent — painter-only
            // text never advances the cursor, so without it the viewport
            // would size to zero and never scroll (the GN T25 anchor
            // contract: the rects anchor at the scroll content origin).
            ui.allocate_rect(
                Rect::from_min_size(
                    origin,
                    Vec2::new(viewport.width(), rows.len() as f32 * pitch),
                ),
                Sense::hover(),
            );
            for (rank, row_kind) in rows.iter().enumerate() {
                let row = Rect::from_min_size(
                    Pos2::new(origin.x, origin.y + rank as f32 * pitch),
                    Vec2::new(viewport.width(), pitch),
                );
                paint_row(
                    ui,
                    row,
                    row_kind.idx,
                    &row_kind.node,
                    &RowValues {
                        parent_gb,
                        scanning,
                        cols,
                    },
                    state,
                );
            }
        });
    body.spacing_mut().item_spacing = prev_spacing;
}

/// The FUP3 sort header strip: clickable `NAME` (left lane) and `SIZE`
/// (right-anchored over the GB column), replacing the old `CHILDREN OF
/// <dir> · SORTED GB ▾` caption. The active column's ink lifts to PRIMARY
/// and carries a crisp ▼/▲ vector triangle; a click toggles asc/desc
/// ([`FileUsageState::toggle_sort`]). The hairline closes the strip.
fn paint_sort_headers(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) {
    let cy = rect.min.y + super::chrome::CAP_H / 2.0;
    let font = theme::exo(theme::MICRO_SIZE);
    let (col, asc) = (state.sort_col, state.sort_asc);
    // NAME header: left lane, the arrow riding right of the label. (Every
    // `ui.ctx()` is an inline temporary — the house idiom: the borrow must
    // not stay live across the mutable `allocate_rect` widgets below.)
    let name_w = processes::measure(ui.ctx(), font.clone(), "NAME");
    let name_hit = Rect::from_min_size(
        Pos2::new(rect.min.x + ROW_PAD_X - 4.0, rect.min.y),
        Vec2::new(name_w + 20.0, super::chrome::CAP_H),
    );
    let name_resp = ui
        .allocate_rect(name_hit, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let name_ink = if col == SortCol::Name {
        theme::PRIMARY
    } else {
        theme::INK_SUB
    };
    label_node(ui.ctx(), "NAME");
    ui.painter().text(
        Pos2::new(rect.min.x + ROW_PAD_X, cy),
        Align2::LEFT_CENTER,
        "NAME",
        font.clone(),
        name_ink,
    );
    if col == SortCol::Name {
        paint_sort_arrow(ui.painter(), rect.min.x + ROW_PAD_X + name_w + 5.0, cy, asc);
    }
    if name_resp.clicked() {
        state.toggle_sort(SortCol::Name);
    }
    // SIZE header: right-anchored over the unified value run (DF8: size +
    // percent share one right-hand column), arrow left of it.
    let size_w = processes::measure(ui.ctx(), font.clone(), "SIZE");
    let run_right = rect.max.x - ROW_PAD_X;
    let size_hit = Rect::from_min_size(
        Pos2::new(run_right - size_w - 20.0, rect.min.y),
        Vec2::new(size_w + 24.0, super::chrome::CAP_H),
    );
    let size_resp = ui
        .allocate_rect(size_hit, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let size_ink = if col == SortCol::Size {
        theme::PRIMARY
    } else {
        theme::INK_SUB
    };
    label_node(ui.ctx(), "SIZE");
    ui.painter().text(
        Pos2::new(run_right, cy),
        Align2::RIGHT_CENTER,
        "SIZE",
        font,
        size_ink,
    );
    if col == SortCol::Size {
        paint_sort_arrow(ui.painter(), run_right - size_w - 11.0, cy, asc);
    }
    if size_resp.clicked() {
        state.toggle_sort(SortCol::Size);
    }
    ui.painter().hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + super::chrome::CAP_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// A crisp sort triangle (`▼` descending / `▲` ascending — Exo lacks the
/// glyphs): the old caption's ▾ grammar as a 6×5 px vector fill.
fn paint_sort_arrow(painter: &egui::Painter, x: f32, cy: f32, asc: bool) {
    let base = if asc { cy + 2.5 } else { cy - 2.5 };
    let tip = if asc { cy - 2.5 } else { cy + 2.5 };
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(x, base),
            Pos2::new(x + 6.0, base),
            Pos2::new(x + 3.0, tip),
        ],
        theme::PRIMARY,
        Stroke::new(0.0, Color32::TRANSPARENT),
    ));
}

/// The column scalars the row values need (bundled to keep the painter
/// under the workspace `too_many_arguments` lint).
struct RowValues {
    /// The current directory's size — the bar's 100% reference and the
    /// percent's denominator (DF8: both read share-of-parent).
    parent_gb: u64,
    /// Whether the walk is still in flight (the `∼` GB prefix, E14 §3).
    scanning: bool,
    /// The right-anchored value column positions.
    cols: RowCols,
}

/// The row's right-anchored column positions (frame-derived).
#[derive(Clone, Copy)]
struct RowCols {
    /// Right anchor of the unified value run (the dim percent's right edge).
    run_right: f32,
    /// Right anchor of the bold size string — `run_right` minus the
    /// reserved percent slot and [`RUN_GAP`].
    size_right: f32,
    /// This frame's widest size string — the bar lane's right clearance.
    size_w: f32,
}

/// One ledger row: the truncated name, the share-of-parent proportional
/// bar on the fixed lane and DF8's unified right-hand run (bold GB size +
/// dim percent) — all vertically centred on the row, over a hairline
/// separator. A dir row (`Some(idx)`) is the drill click target: hover
/// lifts it a step and the pointing hand claims the pointer. A FI3a
/// loose-file row (`None`) stays quiet — dim dot marker, indented name,
/// default cursor, no lift, click no-op.
#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut egui::Ui,
    row: Rect,
    idx: Option<u32>,
    node: &ott_core::FileNode,
    vals: &RowValues,
    state: &mut FileUsageState,
) {
    let drillable = idx.is_some();
    let mut resp = ui.allocate_rect(
        row,
        if drillable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let ctx = ui.ctx();
    let painter = ui.painter();
    if drillable {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            painter.rect_filled(row, theme::RADIUS_SHARP, theme::GUIDE_TERTIARY);
        }
    }
    let cy = row.center().y;
    // Columns on the mock's anchors: name lane left, fixed bar lane, then
    // DF8's unified right-hand run. A narrow pane clamps the bar lane
    // (clear of this frame's widest size string) so the columns never
    // collide.
    let bar_x =
        (row.min.x + NAME_LANE).min(vals.cols.size_right - vals.cols.size_w - BAR_W - RUN_CLEAR);
    // FI3a: a loose-file row carries the dim dot marker and indents its
    // name past it — the non-drillable grammar (a dir row paints no dot).
    let name_x = if drillable {
        row.min.x + ROW_PAD_X
    } else {
        painter.circle_filled(
            Pos2::new(row.min.x + ROW_PAD_X + FILE_DOT_R, cy),
            FILE_DOT_R,
            theme::INK_DIM,
        );
        row.min.x + ROW_PAD_X + FILE_NAME_SHIFT
    };
    let name_font = theme::exo(theme::LABEL_SIZE);
    let name_w = (bar_x - name_x - 8.0).max(24.0);
    let name = processes::truncate(ctx, &name_font, &node.name, name_w);
    label_node(ctx, &node.name);
    painter.text(
        Pos2::new(name_x, cy),
        Align2::LEFT_CENTER,
        &name,
        name_font,
        theme::PRIMARY,
    );
    // Proportional bar: a quiet track lane with the share-of-parent fill
    // (DF8: the bar and the percent column read the same denominator —
    // the mock's lane grammar, uniform ink, never the rank ladder).
    let bar = Rect::from_min_size(Pos2::new(bar_x, cy - BAR_H / 2.0), Vec2::new(BAR_W, BAR_H));
    painter.rect_filled(bar, theme::RADIUS_SHARP, theme::GUIDE_SECONDARY);
    let fill = bar.width() * bar_fill_frac(node, vals.parent_gb);
    if fill > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(fill, BAR_H)),
            theme::RADIUS_SHARP,
            theme::INK_SUB,
        );
    }
    paint_row_values(ui, row, node, vals);
    // The hairline separator under every row (the mock's crisp rhythm);
    // the scroll clip trims the tail row's like any other. (Re-acquired
    // here: the earlier `painter` handle must not stay live across the
    // mutable row-values call — the house painter idiom.)
    ui.painter().hline(
        (row.min.x + 1.0)..=(row.max.x - 1.0),
        row.max.y,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    // FI3a: only dir rows drill — a file row's click is a no-op.
    if let Some(idx) = idx {
        if resp.clicked() {
            state.drill_into(idx);
        }
    }
}

/// The row's right value block: DF8's unified run — the bold decimal-GB +
/// `GB` size (a scanning walk keeps its `∼` prefix) flush against the dim
/// share-of-parent percent, ONE right-anchored column. The boundary stub
/// carries a single honest `—` (no size, no share); a zero-total parent
/// degrades the percent to `—` (never a fake share).
fn paint_row_values(ui: &mut egui::Ui, row: Rect, node: &ott_core::FileNode, vals: &RowValues) {
    let ctx = ui.ctx();
    let cy = row.center().y;
    let size = row_size_text(node, vals.scanning);
    label_node(ctx, &size);
    ui.painter().text(
        Pos2::new(vals.cols.size_right, cy),
        Align2::RIGHT_CENTER,
        &size,
        theme::exo_bold(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
    // The unscanned stub carries no share — one honest dash, never two.
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) {
        return;
    }
    let pct = row_pct_text(node, vals.parent_gb);
    label_node(ctx, &pct);
    ui.painter().text(
        Pos2::new(vals.cols.run_right, cy),
        Align2::RIGHT_CENTER,
        &pct,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// DF8: the row's bar fill fraction — the row's share of the current
/// directory (the percent's own denominator), clamped to the lane: a child
/// can never outgrow its parent by construction, so the clamp is free
/// honesty. Boundary stubs and a zero-total parent fill nothing (no fake
/// share — the old max-child normalisation is gone).
pub(super) fn bar_fill_frac(node: &ott_core::FileNode, parent_bytes: u64) -> f32 {
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) || parent_bytes == 0 {
        0.0
    } else {
        (node.size_bytes as f32 / parent_bytes as f32).min(1.0)
    }
}

/// DF8: the row's bold size string — the decimal GB + `GB` unit (the
/// feature-wide unit grammar), the scanning walk's `∼` prefix (E14 §3),
/// and the boundary stub's bare `—` (no size was ever read).
pub(super) fn row_size_text(node: &ott_core::FileNode, scanning: bool) -> String {
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) {
        return "—".to_owned();
    }
    let gb = gb1(node.size_bytes);
    if scanning {
        format!("∼{} GB", gb)
    } else {
        format!("{} GB", gb)
    }
}

/// DF8: the row's dim percent string — the share of the current directory
/// at one decimal; a boundary stub or a zero-total parent degrades to `—`
/// (never a fake share).
pub(super) fn row_pct_text(node: &ott_core::FileNode, parent_bytes: u64) -> String {
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) || parent_bytes == 0 {
        return "—".to_owned();
    }
    format!(
        "{:.1}%",
        node.size_bytes as f32 / parent_bytes as f32 * 100.0
    )
}

/// Row count meta: `<files> files · <dirs> dirs`, `—` for file-less dirs,
/// the boundary story for the mount stub (FUP3: spelled out — the r2 `F`/`D`
/// abbreviations read as cryptic). Still the viz tooltip's coverage line
/// (the ledger row itself no longer paints it).
pub fn row_meta(node: &ott_core::FileNode) -> String {
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) {
        return NOT_SCANNED.to_owned();
    }
    match (node.file_count, node.dir_count) {
        (0, _) => "—".to_owned(),
        (f, d) if d > 1 => format!("{} files · {} dirs", comma(f), comma(d)),
        (f, _) => format!("{} files", comma(f)),
    }
}
