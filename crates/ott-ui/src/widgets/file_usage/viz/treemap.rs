//! FU4/FU5 treemap painter: the squarified area = GB treemap (FU3 Bruls
//! solver, R05 `2 PX GAPS`) over the shared [`VizData`] cells — QW8b/M5:
//! the child-level taxonomy, the same nodes the ledger lists and the
//! sunburst's ring 0 tiles (the mode toggle never swaps taxonomies under
//! one breadcrumb); the subdivision branch stays a drill target, never a
//! flat replacement. FU4: at `treemap_depth >= 2` every container that
//! clears the micro-sliver guard reserves a title strip (name left, GB
//! right, closed by a 1px rule) and squarifies its own sized children
//! into the body below on the shared luminance ladder, recursively to the
//! configured depth (strictly monochrome — the FU3 hue exception stays
//! sunburst-only). Fills otherwise come from the
//! [`super::rank_color`] ladder with contrast-safe labels, the `1 SKIPPED`
//! chip on skipped cells and the PA5 FU-3 legend for dropped names. FI3c:
//! every tile list also tiles the owner's loose-file ledger + `<N> other
//! files` tail as non-drillable leaf tiles (the tail rides
//! [`palette::OTHER_FILL`]). Hover outlines + tooltip; dir clicks drill
//! via [`FileUsageState::drill_into_deep`]. `#c40606` never fires here.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use ott_core::{nested_treemap, NestedTile, MAX_TREEMAP_DEPTH, MIN_TREEMAP_DEPTH};

use super::palette;
use super::treemap_tree::{build_tree, nested_opts, to_groups, Loose, TreeNode};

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
/// Chip top offset inside a cell (QW8b/N6: clears the `N files · N dirs`
/// count line — the meta run centers at dy 46 and spans ~41–51, so the
/// chip's top border starts at 58 for a visible breathing gap).
pub const CHIP_TOP: f32 = 58.0;
/// Fill brightness above which labels invert to the dark ink.
pub const BRIGHT_FLOOR: u8 = 140;
/// FU4: the container title-strip height (the mock's header band).
pub const HEADER_H: f32 = 16.0;
/// FU4 nesting guard: a container narrower than this stays flat.
pub const NEST_MIN_W: f32 = 72.0;
/// FU4 nesting guard: a container with less body below the header strip
/// stays flat (together with [`NEST_MIN_W`] this is the micro-sliver
/// defence — small containers never subdivide into slivers).
pub const NEST_MIN_BODY_H: f32 = 34.0;
/// Child label padding inside a nested cell.
pub const CHILD_PAD: f32 = 6.0;
/// Child label drop guards (the `name` + `GB` micro pair).
pub const CHILD_LABEL_MIN_W: f32 = 40.0;
pub const CHILD_LABEL_MIN_H: f32 = 28.0;

/// One legend entry: a cell whose in-block name could not render whole.
struct Unlabeled {
    name: String,
    bytes: u64,
    fill: Color32,
}

/// One laid tile paired with its arena metadata — the painter's recursion
/// unit (keeps every paint fn inside the workspace argument lint).
struct TileNode<'a> {
    tile: &'a NestedTile,
    node: &'a TreeNode,
}

/// Paint-time shared context: pointer, tooltip bounds, drill state and
/// the legend collector.
struct Ctx<'a> {
    pointer: Option<Pos2>,
    bounds: Rect,
    state: &'a mut FileUsageState,
    unlabeled: &'a mut Vec<Unlabeled>,
}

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

/// The tiling field: the body minus the inset and the legend row.
fn field_rect(rect: Rect) -> Rect {
    let field_h = (rect.height() - 2.0 * INSET - LEG_H).max(0.0);
    Rect::from_min_size(
        rect.min + Vec2::new(INSET, INSET),
        Vec2::new((rect.width() - 2.0 * INSET).max(0.0), field_h),
    )
}

fn to_core(r: Rect) -> ott_core::Rect {
    ott_core::Rect {
        x: r.min.x as f64,
        y: r.min.y as f64,
        w: r.width() as f64,
        h: r.height() as f64,
    }
}

fn to_egui(r: ott_core::Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(r.x as f32, r.y as f32),
        Vec2::new(r.w as f32, r.h as f32),
    )
}

/// Paints the treemap body: squarified cells (nested containers at
/// `depth >= 2`), labels, chips + per-cell hover/click interaction.
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState, depth: usize) {
    let data = viz::data(state);
    let depth = depth.clamp(MIN_TREEMAP_DEPTH, MAX_TREEMAP_DEPTH);
    let (flat, _) = draw_cells(&data);
    let tree = build_tree(state, &flat, depth);
    // FI3c: a dir with no sized kids but loose files tiles, never NO DATA.
    if tree.is_empty() {
        viz::paint_no_data(ui, rect);
        return;
    }
    let n = tree.len();
    let field = field_rect(rect);
    let tiles = nested_treemap(&to_groups(&tree), to_core(field), nested_opts(), GAP, depth);
    let mut unlabeled: Vec<Unlabeled> = Vec::new();
    {
        let mut ctx = Ctx {
            pointer: ui.ctx().input(|i| i.pointer.interact_pos()),
            bounds: rect,
            state,
            unlabeled: &mut unlabeled,
        };
        for (i, (tile, node)) in tiles.iter().zip(&tree).enumerate() {
            // FI3c: the tail rides the rollup gray; everything else rides
            // the ladder (no loose tiles = the old cell order exactly).
            let fill = match node.loose {
                Some(Loose::Tail) => palette::OTHER_FILL,
                _ => rank_color(i, n),
            };
            paint_tile(
                ui,
                TileNode { tile, node },
                to_egui(tile.rect),
                fill,
                &mut ctx,
            );
        }
    }
    if !unlabeled.is_empty() {
        paint_missing_legend(ui, rect, &unlabeled);
    }
}

/// One tile: flat cell when it has no kids, nested container otherwise.
fn paint_tile(ui: &mut egui::Ui, tn: TileNode, r: Rect, fill: Color32, ctx: &mut Ctx) {
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return;
    }
    if tn.tile.kids.is_empty() {
        paint_flat_cell(ui, tn, r, fill, ctx);
    } else {
        paint_container(ui, tn, r, ctx);
    }
}

/// The flat cell: fill, contrast-safe labels, the `1 SKIPPED` chip and the
/// hover/click interaction (the FU5 body).
fn paint_flat_cell(ui: &mut egui::Ui, tn: TileNode, r: Rect, fill: Color32, ctx: &mut Ctx) {
    // FI3c: a loose tile is non-drillable — hover sense, no pointing hand.
    let sense = if tn.node.loose.is_some() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let mut resp = ui.allocate_rect(r, sense);
    if tn.node.loose.is_none() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(r, theme::RADIUS_SHARP, fill);
    if resp.hovered() {
        ui.painter().rect_stroke(
            r,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::PRIMARY),
            StrokeKind::Middle,
        );
    }
    let readable =
        r.width() >= LABEL_MIN_W && r.height() >= LABEL_MIN_H && paint_labels(ui, r, tn.node, fill);
    if !readable {
        ctx.unlabeled.push(Unlabeled {
            name: tn.node.name.clone(),
            bytes: tn.node.bytes,
            fill,
        });
    }
    if tn.node.skipped > 0 && r.height() >= CHIP_MIN_H {
        paint_skip_chip(ui, r, tn.node.skipped);
    }
    hover_drill(ui, tn.node, resp, ctx);
}

/// The FU4 nested container: the raised card body (distinct from the BG
/// field, so neighbouring containers never merge), the title strip as the
/// container's drill target, and the squarified kids below on the shared
/// luminance ladder (nested containers recurse, leaves get the child
/// label grammar).
fn paint_container(ui: &mut egui::Ui, tn: TileNode, r: Rect, ctx: &mut Ctx) {
    ui.painter()
        .rect_filled(r, theme::RADIUS_SHARP, theme::CARD_RAISED);
    let resp = paint_container_header(ui, r, tn.node);
    if resp.clicked() {
        ctx.state.drill_into_deep(tn.node.idx);
    }
    let n_kids = tn.tile.kids.len();
    for (j, (ktile, knode)) in tn.tile.kids.iter().zip(&tn.node.kids).enumerate() {
        let kr = to_egui(ktile.rect);
        if kr.width() <= 0.0 || kr.height() <= 0.0 {
            continue;
        }
        let ktn = TileNode {
            tile: ktile,
            node: knode,
        };
        let kfill = rank_color(j, n_kids);
        if ktile.kids.is_empty() {
            paint_leaf_child(ui, ktn, kr, kfill, ctx);
        } else {
            paint_container(ui, ktn, kr, ctx);
        }
    }
    hover_drill(ui, tn.node, resp, ctx);
}

/// A nested leaf: dimmed family fill, the micro `name` + `GB` pair where
/// they fit, and the hover/click interaction.
fn paint_leaf_child(ui: &mut egui::Ui, tn: TileNode, r: Rect, fill: Color32, ctx: &mut Ctx) {
    // FI3c: the nested loose tile — the flat cell's quiet grammar.
    let sense = if tn.node.loose.is_some() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let mut resp = ui.allocate_rect(r, sense);
    if tn.node.loose.is_none() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(r, theme::RADIUS_SHARP, fill);
    if resp.hovered() {
        ui.painter().rect_stroke(
            r,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::PRIMARY),
            StrokeKind::Middle,
        );
    }
    if !paint_child_label(ui, r, tn.node, fill) {
        ctx.unlabeled.push(Unlabeled {
            name: tn.node.name.clone(),
            bytes: tn.node.bytes,
            fill,
        });
    }
    hover_drill(ui, tn.node, resp, ctx);
}

/// The shared hover outline + tooltip and the click drill for one cell.
/// FI3c: a loose tile takes the same tooltip path with the sunburst's
/// shared file/tail readout, but its click is a structural no-op.
fn hover_drill(ui: &mut egui::Ui, node: &TreeNode, resp: egui::Response, ctx: &mut Ctx) {
    if resp.hovered() {
        if let Some(p) = ctx.pointer {
            let lines = match node.loose {
                Some(Loose::File(slot)) => {
                    viz::sunburst::file_tooltip_lines(ctx.state, node.idx, slot)
                }
                Some(Loose::Tail) => viz::sunburst::tail_tooltip_lines(ctx.state, node.idx),
                None => viz::tooltip_lines(ctx.state, node.idx),
            };
            viz::paint_tooltip(ui, ctx.bounds, p, &lines);
        }
    }
    if resp.clicked() && node.loose.is_none() {
        ctx.state.drill_into_deep(node.idx);
    }
}

/// The container title strip: a BG band with the upper-cased name left and
/// the decimal GB right (the mock's header band); the returned response is
/// the container's drill target.
fn paint_container_header(ui: &mut egui::Ui, r: Rect, node: &TreeNode) -> egui::Response {
    let head = Rect::from_min_size(r.min, Vec2::new(r.width(), HEADER_H.min(r.height())));
    ui.painter()
        .rect_filled(head, theme::RADIUS_SHARP, theme::BG);
    let ctx = ui.ctx();
    let font = theme::exo(theme::MICRO_SIZE);
    let gb = gb1(node.bytes);
    let gb_w = processes::measure(ctx, font.clone(), &gb);
    let max_name = (head.width() - 2.0 * CHILD_PAD - gb_w - 8.0).max(0.0);
    let name = node.name.to_uppercase();
    let name = if processes::measure(ctx, font.clone(), &name) <= max_name {
        name
    } else {
        processes::truncate(ctx, &font, &name, max_name)
    };
    for (text, align, x) in [
        (name.as_str(), Align2::LEFT_CENTER, head.min.x + CHILD_PAD),
        (gb.as_str(), Align2::RIGHT_CENTER, head.max.x - CHILD_PAD),
    ] {
        label_node(ctx, text);
        ui.painter().text(
            Pos2::new(x, head.center().y),
            align,
            text,
            font.clone(),
            theme::PRIMARY,
        );
    }
    // The 1px rule closing the title strip off the body (the mock's band
    // edge — the strip and the body share the card tone).
    let rule = Rect::from_min_size(
        Pos2::new(r.min.x, r.min.y + HEADER_H - 1.0),
        Vec2::new(r.width(), 1.0),
    );
    ui.painter()
        .rect_filled(rule, theme::RADIUS_SHARP, theme::GUIDE_PRIMARY);
    ui.allocate_rect(head, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Contrast-safe child labels: the micro `name` over `GB` (the mock's
/// child grammar). Returns `true` when the name rendered whole (else the
/// legend row carries the full string).
fn paint_child_label(ui: &mut egui::Ui, cell: Rect, node: &TreeNode, fill: Color32) -> bool {
    if cell.width() < CHILD_LABEL_MIN_W || cell.height() < CHILD_LABEL_MIN_H {
        return false;
    }
    let ink = if fill.r() >= BRIGHT_FLOOR {
        theme::BG
    } else {
        theme::PRIMARY
    };
    let ctx = ui.ctx();
    let font = theme::exo(theme::MICRO_SIZE);
    let name_full = node.name.to_uppercase();
    let max_w = cell.width() - 2.0 * CHILD_PAD;
    let (name, whole) = if processes::measure(ctx, font.clone(), &name_full) <= max_w {
        (name_full, true)
    } else {
        (processes::truncate(ctx, &font, &name_full, max_w), false)
    };
    let gb = gb1(node.bytes);
    for (text, dy) in [(name.as_str(), 11.0), (gb.as_str(), 23.0)] {
        label_node(ctx, text);
        ui.painter().text(
            Pos2::new(cell.min.x + CHILD_PAD, cell.min.y + dy),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            ink,
        );
    }
    whole
}

/// PA5 FU-3 legend row: the cells whose in-block name could not render
/// whole (guard-dropped or ellipsized) listed as swatch + full `NAME GB` in
/// their own fill, so no visible cell is ever an unlabeled void or a
/// truncated lie. Overflow entries drop honestly (the ledger carries the
/// full truth); an empty set reserves the row as plain gutter.
fn paint_missing_legend(ui: &mut egui::Ui, rect: Rect, entries: &[Unlabeled]) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.max.y - LEG_H / 2.0;
    let font = theme::exo(theme::MICRO_SIZE);
    let mut x = rect.min.x + 4.0;
    for entry in entries {
        let text = format!("{} {}", entry.name.to_uppercase(), gb1(entry.bytes));
        let w = LEG_SWATCH + 6.0 + processes::measure(ctx, font.clone(), &text);
        if x + w > rect.max.x - 4.0 {
            break;
        }
        let sw = Rect::from_min_size(Pos2::new(x, cy - LEG_SWATCH / 2.0), Vec2::splat(LEG_SWATCH));
        painter.rect_filled(sw, theme::RADIUS_SHARP, entry.fill);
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
fn paint_labels(ui: &mut egui::Ui, cell: Rect, node: &TreeNode, fill: Color32) -> bool {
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
        // FUP3: spelled out — the r2 `F`/`D` abbreviations read as cryptic.
        (f, d) if d > 1 => format!("{} files · {} dirs", comma(f), comma(d)),
        (f, _) => format!("{} files", comma(f)),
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
