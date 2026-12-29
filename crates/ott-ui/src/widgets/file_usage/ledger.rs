//! FU5 ledger column: the Option A redesign's crisp children list — FUP3
//! compact 30..34 px single-line rows (`NAME | proportional bar | GiB | %`)
//! under clickable NAME/SIZE sort headers, inside a vertical scroll area,
//! a hairline separator under every row, a subtle hover lift and
//! click-to-drill. The r2 two-line row (name + coverage chips over an
//! underline bar, GB + count meta, hover Reveal/Copy icons, copy-feedback
//! footnote) is retired: coverage honesty lives in the viz (sunburst/
//! treemap chips and boundary stubs), the ledger row stays a clean aligned
//! grid (v0134 mocks requirement 7). Overflow scrolls — the old silent row
//! drop is gone.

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
/// GiB column right anchor inset (the mock's `pw - 78`).
pub const GIB_INSET: f32 = 78.0;
/// Clearance kept between the bar lane and the GiB column on narrow panes
/// (the widest `~1,024.0` bold GB string — the mock's fixed anchors assume
/// the 556px expanded pane; the clamp only bites below ~460px).
pub const GIB_GAP: f32 = 64.0;
/// Scroll-viewport bottom inset (the mock's 3px clip margin).
pub const VIEW_BOT_INSET: f32 = 3.0;
/// Boundary-row count meta (r2: the dashed `— NOT SCANNED` stub).
pub const NOT_SCANNED: &str = "NOT SCANNED";
/// The rows scroll viewport's egui id.
pub const ROWS_SCROLL_ID: &str = "fu_ledger_rows";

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
    let kids = state.sorted_children();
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
    let pitch = ledger_pitch(viewport.height(), kids.len());
    let max_gb = kids
        .iter()
        .filter_map(|&i| state.node(i))
        .map(|n| n.size_bytes)
        .max()
        .unwrap_or(0);
    let parent_gb = state
        .node(state.current())
        .map(|n| n.size_bytes)
        .unwrap_or(0);
    // PA5 FU-1: in-flight row totals are the arena snapshot — GB figures `~`.
    let scanning = matches!(state.state(), ScanState::Scanning);
    let cols = RowCols {
        gib_right: rect.max.x - GIB_INSET,
        pct_right: rect.max.x - ROW_PAD_X,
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
                    Vec2::new(viewport.width(), kids.len() as f32 * pitch),
                ),
                Sense::hover(),
            );
            for (rank, &idx) in kids.iter().enumerate() {
                // Cloned so the row painter never holds an arena borrow
                // across the mutable drill mutation below.
                let Some(node) = state.node(idx).cloned() else {
                    continue;
                };
                let row = Rect::from_min_size(
                    Pos2::new(origin.x, origin.y + rank as f32 * pitch),
                    Vec2::new(viewport.width(), pitch),
                );
                paint_row(
                    ui,
                    row,
                    idx,
                    &node,
                    &RowValues {
                        max_gb,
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
    // SIZE header: right-anchored over the GB column, arrow left of it.
    let size_w = processes::measure(ui.ctx(), font.clone(), "SIZE");
    let gib_right = rect.max.x - GIB_INSET;
    let size_hit = Rect::from_min_size(
        Pos2::new(gib_right - size_w - 20.0, rect.min.y),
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
        Pos2::new(gib_right, cy),
        Align2::RIGHT_CENTER,
        "SIZE",
        font,
        size_ink,
    );
    if col == SortCol::Size {
        paint_sort_arrow(ui.painter(), gib_right - size_w - 11.0, cy, asc);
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
    /// Largest child size — the bar lane's 100% reference.
    max_gb: u64,
    /// The current directory's size — the percent column's denominator.
    parent_gb: u64,
    /// Whether the walk is still in flight (the `~` GB prefix, E14 §3).
    scanning: bool,
    /// The right-anchored value column positions.
    cols: RowCols,
}

/// The row's right-anchored column positions (frame-derived).
#[derive(Clone, Copy)]
struct RowCols {
    /// Right anchor of the bold GiB column.
    gib_right: f32,
    /// Right anchor of the dim percent column.
    pct_right: f32,
}

/// One ledger row: the truncated name, the max-normalised proportional bar
/// on the fixed lane, the bold GiB and the dim share-of-parent percent —
/// all vertically centred on the row, over a hairline separator. The row
/// is the drill click target; hover lifts it a step (the pointing hand
/// claims the pointer).
#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut egui::Ui,
    row: Rect,
    idx: u32,
    node: &ott_core::FileNode,
    vals: &RowValues,
    state: &mut FileUsageState,
) {
    let boundary = node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY);
    let resp = ui
        .allocate_rect(row, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let ctx = ui.ctx();
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(row, theme::RADIUS_SHARP, theme::GUIDE_TERTIARY);
    }
    let cy = row.center().y;
    // Columns on the mock's anchors: name lane left, fixed bar lane, then
    // the two right-anchored value columns. A narrow pane clamps the bar
    // lane (with a GiB-string clearance) so the columns never collide.
    let bar_x = (row.min.x + NAME_LANE).min(vals.cols.gib_right - BAR_W - GIB_GAP);
    let name_font = theme::exo(theme::LABEL_SIZE);
    let name_w = (bar_x - row.min.x - ROW_PAD_X - 8.0).max(24.0);
    let name = processes::truncate(ctx, &name_font, &node.name, name_w);
    label_node(ctx, &node.name);
    painter.text(
        Pos2::new(row.min.x + ROW_PAD_X, cy),
        Align2::LEFT_CENTER,
        &name,
        name_font,
        theme::PRIMARY,
    );
    // Proportional bar: a quiet track lane with the max-normalised fill
    // (the mock's lane grammar — uniform ink, never the rank ladder).
    let bar = Rect::from_min_size(Pos2::new(bar_x, cy - BAR_H / 2.0), Vec2::new(BAR_W, BAR_H));
    painter.rect_filled(bar, theme::RADIUS_SHARP, theme::GUIDE_SECONDARY);
    let fill = if boundary || vals.max_gb == 0 {
        0.0
    } else {
        bar.width() * (node.size_bytes as f32 / vals.max_gb as f32)
    };
    if fill > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(fill, BAR_H)),
            theme::RADIUS_SHARP,
            theme::INK_SUB,
        );
    }
    paint_row_values(ui, row, node, boundary, vals);
    // The hairline separator under every row (the mock's crisp rhythm);
    // the scroll clip trims the tail row's like any other. (Re-acquired
    // here: the earlier `painter` handle must not stay live across the
    // mutable row-values call — the house painter idiom.)
    ui.painter().hline(
        (row.min.x + 1.0)..=(row.max.x - 1.0),
        row.max.y,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    if resp.clicked() {
        state.drill_into(idx);
    }
}

/// The row's right value block: bold decimal GB (a scanning walk keeps its
/// `~` prefix) + the dim share-of-parent percent, right-anchored on the
/// mock's columns. The boundary stub and a zero-total parent degrade both
/// to `—` (per-field honesty — never a fake share).
fn paint_row_values(
    ui: &mut egui::Ui,
    row: Rect,
    node: &ott_core::FileNode,
    boundary: bool,
    vals: &RowValues,
) {
    let ctx = ui.ctx();
    let cy = row.center().y;
    let gb = if boundary {
        "—".to_owned()
    } else if vals.scanning {
        format!("~{}", gb1(node.size_bytes))
    } else {
        gb1(node.size_bytes)
    };
    label_node(ctx, &gb);
    ui.painter().text(
        Pos2::new(vals.cols.gib_right, cy),
        Align2::RIGHT_CENTER,
        &gb,
        theme::exo_bold(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
    let pct = if boundary || vals.parent_gb == 0 {
        "—".to_owned()
    } else {
        format!(
            "{:.1}%",
            node.size_bytes as f32 / vals.parent_gb as f32 * 100.0
        )
    };
    label_node(ctx, &pct);
    ui.painter().text(
        Pos2::new(vals.cols.pct_right, cy),
        Align2::RIGHT_CENTER,
        &pct,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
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
