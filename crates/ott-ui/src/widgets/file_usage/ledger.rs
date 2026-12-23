//! FU4 ledger column: the sorted GB-desc folder ledger with `1 SKIPPED` /
//! `MOUNT-BOUNDARY` chips, proportional luminance bars, the hardlink +
//! sum footnotes, the pinned read-only footer and the non-destructive
//! `Reveal` / `Copy path` row actions (E14 §5).

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, ChipTone},
        processes,
    },
};

use super::{
    chrome::copy_note_line, comma, gb1, label_node, rank_color, FileUsageState, RevealOpener,
    ScanState,
};

/// Row pitch (the r2 54px ledger rhythm).
pub const ROW_PITCH: f32 = 54.0;
/// Row text inset from the panel left.
pub const ROW_PAD_X: f32 = 12.0;
/// Bar height (the r2 4px proportional bar).
pub const BAR_H: f32 = 4.0;
/// Bar zone width as a fraction of the row width.
pub const BAR_FRAC: f32 = 0.43;
/// Right gutter reserved for the hover row actions (Reveal + Copy).
pub const ACTION_GUTTER: f32 = 44.0;
/// Action icon square side.
pub const ICON: f32 = 12.0;
/// Gap between the two action icons.
pub const ICON_GAP: f32 = 6.0;
/// Footnote lead below the last row.
pub const FOOTNOTE_LEAD: f32 = 12.0;
/// Footnote line pitch.
pub const FOOTNOTE_PITCH: f32 = 16.0;
/// Footer band height (pinned to the panel bottom).
pub const FOOTER_H: f32 = 22.0;
/// The read-only footer (r2 verbatim).
pub const FOOTER: &str = "READ-ONLY · STAT-WALK · ZERO-SHELL · ZERO-PRIV · V1 NO DELETE ACTIONS";
/// The sort caption tail (r2: `CHILDREN OF ~ · SORTED GB` + the ▾ mark).
pub const SORT_CAPTION: &str = "SORTED GB";
/// Boundary-row count meta (r2: the dashed `— NOT SCANNED` stub).
pub const NOT_SCANNED: &str = "NOT SCANNED";
/// Narrow-viewport drop guard note (the house degrade grammar).
pub const ROWS_DROPPED: &str = "MORE ROWS — WIDEN VIEWPORT";

/// The whole ledger column: framed panel, caption strip, sorted rows,
/// footnotes and the pinned read-only footer.
pub fn paint_ledger(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut FileUsageState,
    opener: &dyn RevealOpener,
) {
    let now = ui.ctx().input(|i| i.time);
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    paint_caption(ui, rect, state);
    let rows_top = rect.min.y + super::chrome::CAP_H;
    let rows = paint_rows(ui, rect, rows_top, state, opener);
    paint_footnotes(ui, rect, rows, state, now);
    paint_footer(ui, rect);
}

/// Caption strip: `CHILDREN OF <dir> · SORTED GB ▾` left, `<n> ENTRIES`
/// right, over a hairline. The ▾ is a vector triangle (Exo lacks the glyph).
fn paint_caption(ui: &mut egui::Ui, rect: Rect, state: &FileUsageState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cur = state
        .node(state.current())
        .map(|n| n.name.as_str())
        .unwrap_or(state.root_label());
    let caption = format!("CHILDREN OF {cur} · {SORT_CAPTION}");
    label_node(ctx, &caption);
    let cy = rect.min.y + super::chrome::CAP_H / 2.0;
    painter.text(
        Pos2::new(rect.min.x + ROW_PAD_X, cy),
        Align2::LEFT_CENTER,
        &caption,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    let w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &caption);
    let tx = rect.min.x + ROW_PAD_X + w + 8.0;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tx, cy - 2.0),
            Pos2::new(tx + 6.0, cy - 2.0),
            Pos2::new(tx + 3.0, cy + 3.0),
        ],
        theme::INK_SUB,
        Stroke::new(0.0, Color32::TRANSPARENT),
    ));
    let entries = format!("{} ENTRIES", state.children().len());
    label_node(ctx, &entries);
    painter.text(
        Pos2::new(rect.max.x - ROW_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &entries,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + super::chrome::CAP_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// The sorted rows: name + chips + proportional bar + GB + count meta; each
/// row is a click target that drills in and hover reveals the action icons.
/// Returns the y below the last drawn row and the dropped-row count (the
/// narrow-viewport drop guard).
fn paint_rows(
    ui: &mut egui::Ui,
    rect: Rect,
    top: f32,
    state: &mut FileUsageState,
    opener: &dyn RevealOpener,
) -> (f32, usize) {
    let kids = state.children();
    let max_gb = kids
        .iter()
        .filter_map(|&i| state.node(i))
        .map(|n| n.size_bytes)
        .max()
        .unwrap_or(0);
    let bar_zone = rect.width() * BAR_FRAC;
    let floor = rect.max.y - FOOTER_H - 2.0 * FOOTNOTE_PITCH - FOOTNOTE_LEAD;
    // PA5 FU-1: in-flight row totals are the arena snapshot — GB figures `~`.
    let scanning = matches!(state.state(), ScanState::Scanning);
    let mut y = top;
    let mut drawn = 0;
    for (rank, &idx) in kids.iter().enumerate() {
        if y + ROW_PITCH > floor {
            return (y, kids.len() - drawn);
        }
        // Cloned so the row painter never holds an arena borrow across the
        // mutable drill mutation below.
        let Some(node) = state.node(idx).cloned() else {
            continue;
        };
        let row = Rect::from_min_size(Pos2::new(rect.min.x, y), Vec2::new(rect.width(), ROW_PITCH));
        paint_row(
            ui,
            row,
            idx,
            &node,
            rank,
            kids.len(),
            max_gb,
            bar_zone,
            scanning,
            state,
            opener,
        );
        y += ROW_PITCH;
        drawn += 1;
    }
    (y, 0)
}

/// One ledger row: name + chips, proportional bar, GB + count meta, the
/// drill click target and (on hover) the Reveal/Copy action icons.
#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut egui::Ui,
    row: Rect,
    idx: u32,
    node: &ott_core::FileNode,
    rank: usize,
    n: usize,
    max_gb: u64,
    bar_zone: f32,
    scanning: bool,
    state: &mut FileUsageState,
    opener: &dyn RevealOpener,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let boundary = node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY);
    let name_cy = row.min.y + 16.0;
    label_node(ctx, &node.name);
    let name_font = theme::exo(theme::LABEL_SIZE);
    painter.text(
        Pos2::new(row.min.x + ROW_PAD_X, name_cy),
        Align2::LEFT_CENTER,
        &node.name,
        name_font.clone(),
        theme::PRIMARY,
    );
    let name_w = processes::measure(ctx, name_font, &node.name);
    // Display-only chips (E14 §5: they explain coverage, never gate actions).
    let mut chip_x = row.min.x + ROW_PAD_X + name_w + 8.0;
    if node.skipped > 0 {
        chip_x = paint_chip(ui, chip_x, name_cy, &format!("{} SKIPPED", node.skipped));
    }
    if boundary {
        paint_chip(ui, chip_x, name_cy, "MOUNT-BOUNDARY");
    }
    // Proportional bar: luminance rank ladder; the boundary stub is dashed.
    let bar_w = if max_gb > 0 {
        bar_zone * (node.size_bytes as f32 / max_gb as f32)
    } else {
        0.0
    };
    let bar_w = if boundary { bar_w.max(24.0) } else { bar_w };
    let bar = Rect::from_min_size(
        Pos2::new(row.min.x + ROW_PAD_X, name_cy + 10.0),
        Vec2::new(bar_w, BAR_H),
    );
    if boundary {
        painter.extend(egui::Shape::dashed_line(
            &[bar.min, Pos2::new(bar.max.x, bar.min.y)],
            Stroke::new(BAR_H, theme::INK_DIM),
            4.0,
            3.0,
        ));
    } else {
        painter.rect_filled(bar, theme::RADIUS_SHARP, rank_color(rank, n));
    }
    paint_row_values(ui, row, node, scanning);
    // Row click target: drill in (the r2 `CLICK ROW TO DRILL` grammar).
    let resp = ui
        .allocate_rect(row, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        state.drill_into(idx);
    }
    // Action icons: always allocated (the two-pass click harness resolves
    // hits against the previous pass's rects), painted only on row hover.
    paint_action_icons(
        ui,
        row,
        state,
        opener,
        IconTarget {
            idx,
            hovered: resp.hovered(),
        },
    );
}

/// The row's right-value block: bold decimal-GB GB + the dim count meta,
/// right-aligned inside the action gutter (the boundary stub degrades GB to
/// `—`; [`row_meta`] carries `NOT SCANNED`).
fn paint_row_values(ui: &mut egui::Ui, row: Rect, node: &ott_core::FileNode, scanning: bool) {
    let boundary = node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY);
    let meta_cy = row.min.y + 18.0;
    let meta_right = row.max.x - ACTION_GUTTER;
    let gb = if boundary {
        "—".to_owned()
    } else if scanning {
        format!("~{}", gb1(node.size_bytes))
    } else {
        gb1(node.size_bytes)
    };
    // r2 order: bold GB left of the dim count meta, meta rightmost.
    let meta = row_meta(node);
    let meta_font = theme::exo(theme::MICRO_SIZE);
    let meta_w = processes::measure(ui.ctx(), meta_font.clone(), &meta);
    label_node(ui.ctx(), &meta);
    ui.painter().text(
        Pos2::new(meta_right, meta_cy),
        Align2::RIGHT_CENTER,
        &meta,
        meta_font,
        theme::INK_DIM,
    );
    let gb_font = theme::exo_bold(theme::LABEL_SIZE);
    label_node(ui.ctx(), &gb);
    ui.painter().text(
        Pos2::new(meta_right - meta_w - 8.0, meta_cy),
        Align2::RIGHT_CENTER,
        &gb,
        gb_font,
        theme::PRIMARY,
    );
}

/// What the hover action icons need: the row's arena index + hover state
/// (bundled to keep the painter under the workspace `too_many_arguments`).
struct IconTarget {
    /// The row's arena index.
    idx: u32,
    /// Whether the row is hovered this frame.
    hovered: bool,
}

/// A quiet annunciator chip anchored at `x` on the name centerline; returns
/// the x after it (the next chip chains off it). Read-only: the chips are
/// display-only (E14 §5).
fn paint_chip(ui: &egui::Ui, x: f32, cy: f32, label: &str) -> f32 {
    let rect = chip_rect(ui.ctx(), Pos2::new(x, cy - 8.0), label, false);
    crate::widgets::detail_shell::paint_annunciator_chip(
        ui.painter(),
        rect,
        label,
        ChipTone::Quiet,
        false,
    );
    label_node(ui.ctx(), label);
    rect.max.x + 8.0
}

/// Row count meta: `<files> F · <dirs> D`, `—` for file-less dirs, the
/// boundary story for the mount stub (r2 grammar).
pub fn row_meta(node: &ott_core::FileNode) -> String {
    if node.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY) {
        return NOT_SCANNED.to_owned();
    }
    match (node.file_count, node.dir_count) {
        (0, _) => "—".to_owned(),
        (f, d) if d > 1 => format!("{} F · {} D", comma(f), comma(d)),
        (f, _) => format!("{} F", comma(f)),
    }
}

/// The two hover action icons in the row's right gutter: `Reveal` (platform
/// opener via the injected [`RevealOpener`]) and `Copy path` (clipboard +
/// fresh footer note). Both are vector frames — Exo lacks glyph icons.
fn paint_action_icons(
    ui: &mut egui::Ui,
    row: Rect,
    state: &mut FileUsageState,
    opener: &dyn RevealOpener,
    target: IconTarget,
) {
    let IconTarget {
        idx,
        hovered: row_hovered,
    } = target;
    let cy = row.min.y + 18.0;
    let copy = Rect::from_min_size(
        Pos2::new(row.max.x - ROW_PAD_X - ICON, cy - ICON / 2.0),
        Vec2::splat(ICON),
    );
    let reveal = Rect::from_min_size(
        Pos2::new(copy.min.x - ICON_GAP - ICON, cy - ICON / 2.0),
        Vec2::splat(ICON),
    );
    for (rect, kind) in [(reveal, "REVEAL"), (copy, "COPY")] {
        // Allocate first, borrow the painter after: the click widgets and
        // the paint stay borrow-clean (the house painter idiom).
        let resp = ui
            .allocate_rect(rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if row_hovered {
            let ctx = ui.ctx();
            let painter = ui.painter();
            let ink = if resp.hovered() {
                theme::PRIMARY
            } else {
                theme::INK_SUB
            };
            painter.rect_stroke(
                rect,
                theme::RADIUS_SHARP,
                Stroke::new(1.0, ink),
                StrokeKind::Middle,
            );
            label_node(ctx, kind);
        }
        if resp.clicked() {
            let ctx = ui.ctx();
            let path = state.path(idx);
            if kind == "COPY" {
                ctx.copy_text(path.clone());
                state.note_copy(&path, ctx.input(|i| i.time));
            } else {
                opener.reveal(&path);
            }
        }
    }
}

/// Footnotes: the copy feedback (while fresh) or the hardlink story, then
/// the sum-check line (r2 grammar), plus the drop-guard note.
fn paint_footnotes(
    ui: &mut egui::Ui,
    rect: Rect,
    rows: (f32, usize),
    state: &FileUsageState,
    now: f64,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let (rows_bottom, dropped) = rows;
    let mut y = rows_bottom + FOOTNOTE_LEAD;
    let first = match copy_note_line(state, now) {
        Some(fresh) => Some(fresh),
        None => linked_note(state),
    };
    let lines: Vec<String> = first
        .into_iter()
        .chain((dropped > 0).then(|| format!("+{dropped} {ROWS_DROPPED}")))
        .chain(std::iter::once(sum_line(state)))
        .collect();
    let font = theme::exo(theme::MICRO_SIZE);
    let max_w = rect.width() - 2.0 * ROW_PAD_X;
    for line in lines {
        let line = processes::truncate(ctx, &font, &line, max_w);
        label_node(ctx, &line);
        painter.text(
            Pos2::new(rect.min.x + ROW_PAD_X, y),
            Align2::LEFT_CENTER,
            &line,
            font.clone(),
            theme::INK_DIM,
        );
        y += FOOTNOTE_PITCH;
    }
}

/// The hardlink footnote (PA5 FU-4: tightened off the r2 copy, which
/// ellipsized mid-token — the per-path story stands in the stats-band note);
/// `None` when the ledger holds no twin pair.
pub fn linked_note(state: &FileUsageState) -> Option<String> {
    let files = state.top_files();
    for (i, f) in files.iter().enumerate() {
        let stem = file_stem(&f.path);
        let twins: Vec<&ott_core::TopFile> = files[i + 1..]
            .iter()
            .filter(|o| file_stem(&o.path) == stem)
            .collect();
        if twins.is_empty() {
            continue;
        }
        let dirs: Vec<String> = std::iter::once(parent_dir(&f.path))
            .chain(twins.iter().map(|o| parent_dir(&o.path)))
            .collect();
        return Some(format!(
            "LINKED · {} {} GB IN {} · DEDUP OFF",
            stem,
            gb1(f.size_bytes),
            dirs.join(" + ")
        ));
    }
    None
}

/// The path's final component, upper-cased (the r2 `UBUNTU.ISO` grammar).
fn file_stem(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_uppercase()
}

/// The path's parent component, upper-cased (`ROOT` at the top level).
fn parent_dir(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(parent, _)| parent.rsplit('/').next().unwrap_or(parent).to_uppercase())
        .unwrap_or_else(|| "ROOT".to_owned())
}

/// The sum-check footnote: `SUM · 52.3+31.0+… = 128.0 GB` over the current
/// directory's non-boundary children (r2 grammar).
pub fn sum_line(state: &FileUsageState) -> String {
    let scanning = matches!(state.state(), ScanState::Scanning);
    let tilde = if scanning { "~" } else { "" };
    let terms: Vec<String> = state
        .children()
        .iter()
        .filter_map(|&i| state.node(i))
        .filter(|n| !n.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY))
        .map(|n| format!("{tilde}{}", gb1(n.size_bytes)))
        .collect();
    let total = state
        .node(state.current())
        .map(|n| n.size_bytes)
        .unwrap_or(0);
    // PA5 FU-1: the running total carries `~` while the walk is in flight.
    format!("SUM · {} = {tilde}{} GB", terms.join("+"), gb1(total))
}

/// The pinned read-only footer band (rule + dim micro line).
fn paint_footer(ui: &mut egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let top = rect.max.y - FOOTER_H;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        top,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    label_node(ctx, FOOTER);
    painter.text(
        Pos2::new(rect.min.x + ROW_PAD_X, top + FOOTER_H / 2.0),
        Align2::LEFT_CENTER,
        FOOTER,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}
