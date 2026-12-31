//! DD2 Space Map painter — the interactive horizontal tile band that leads
//! the deep-dive body (`comp_a1_tab_merge.png`, Option A1 seamless tab
//! merge). The pure contract (tiles, water-filling allocator, resolvers)
//! lives in [`super::partitions`]; this module stays the dumb painter.
//!
//! Grammar (rectilinear, strict monochrome):
//! - **Header:** bold white `SPACE MAP · CLICK PARTITION TO INSPECT` left,
//!   the dim `<used> / <total> USED · MIN TILE 66 PX (≈ FLOORED)` right.
//! - **Small tiles** (`< 110 px`): centered short label + compact size;
//!   mounted tiles carry a slim usage bar; floored unmounted tiles get the
//!   subtle bottom hatch + `≈` floor mark; the `FREE` tail hatches whole.
//! - **Large tiles:** `pN · mount` top-left, `<pct>%` top-right (`#c40606`
//!   ONLY at ≥ 90 %), `<size> · <fs>` middle, bottom usage bar.
//! - **Selected tile (A1):** `#282828` fill extending flush down to the
//!   band bottom (where the inspector's top rule lands in DD3), a `2 px`
//!   white top cap and `#4D4D4D` rule side walls — tile + inspector read as
//!   one continuous surface (zero stem, zero bump).
//!
//! Clicking a partition tile pins [`DiskDetailUiState::selected_partition`];
//! the `FREE` tail is never selectable. Missing fields degrade per-field to
//! a dim `—` (E09 §5 rule 1); red discipline holds (`theme::ERROR` only at
//! ≥ 90 % usage).

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{format, theme, widgets::processes};

use super::{
    label_node,
    partitions::{self, SpaceTile, TileSlot, SMALL_TILE_W},
    DiskDetailUiState, DiskDetailView,
};

/// Narrowest band that paints tiles at all (degrade, never spill).
const MIN_MAP_W: f32 = 140.0;
/// Small-tile inner pads (label / size / bar baselines from the tile top).
const SMALL_LABEL_CY: f32 = 15.0;
const SMALL_SIZE_CY: f32 = 29.0;
const SMALL_BAR_CY: f32 = 46.0;
const SMALL_BAR_H: f32 = 3.0;
/// Large-tile baselines from the tile top + the bottom bar.
const LARGE_TOP_CY: f32 = 14.0;
const LARGE_META_CY: f32 = 32.0;
const LARGE_BAR_H: f32 = 4.0;
/// Inner x pads for the large-tile rows.
const TILE_PAD_X: f32 = 8.0;
/// Selected-tile top cap height (the A1 mock's 2 px white cap).
const CAP_H: f32 = 2.0;
/// Hatch spacing / band geometry for the floor marks.
const HATCH_SPACING: f32 = 5.0;
const HATCH_BAND_H: f32 = 8.0;

/// Paints the Space Map band into `rect` and pins the clicked partition on
/// [`DiskDetailUiState::selected_partition`] (the only interactive element
/// of the band; the `FREE` tail stays inert). Returns the selected tile's
/// body rect: DD3's inspector masks its top rule under it so the A1 tab
/// merge reads as one continuous surface.
pub fn paint_space_map(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
    state: &mut DiskDetailUiState,
) -> Option<Rect> {
    if rect.width() < MIN_MAP_W {
        return None;
    }
    // Header: bold white title left, the honest used/total + floor note right.
    let ctx = ui.ctx();
    label_node(ctx, partitions::HEADER_TITLE);
    ui.painter().text(
        Pos2::new(rect.min.x, rect.min.y + partitions::HEADER_CY),
        Align2::LEFT_CENTER,
        partitions::HEADER_TITLE,
        theme::exo_bold(theme::TAG_SIZE),
        theme::PRIMARY,
    );
    let right = partitions::map_header_right(view.disk, view.usage);
    label_node(ctx, &right);
    ui.painter().text(
        Pos2::new(rect.max.x, rect.min.y + partitions::HEADER_CY),
        Align2::RIGHT_CENTER,
        &right,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    let tiles = partitions::space_tiles(view.disk, view.usage);
    if tiles.is_empty() || rect.height() < partitions::TILE_TOP + partitions::TILE_H {
        return None;
    }
    // Water-filling allocation + the pinned/default selection.
    let weights: Vec<f64> = tiles.iter().map(|t| t.size_bytes as f64).collect();
    let slots = partitions::water_fill(
        rect.width(),
        &weights,
        partitions::MIN_TILE_W,
        partitions::TILE_GAP,
    );
    let selected =
        partitions::resolve_selection(view.disk, view.usage, state.selected_partition.as_deref());
    // Click sense first (house borrow-clean idiom: allocate, then paint).
    let mut pinned: Option<String> = None;
    let mut selected_body: Option<Rect> = None;
    let mut x = rect.min.x;
    for (tile, slot) in tiles.iter().zip(slots.iter()) {
        let body = Rect::from_min_size(
            Pos2::new(x, rect.min.y + partitions::TILE_TOP),
            Vec2::new(slot.width, partitions::TILE_H),
        );
        if !tile.is_free {
            let resp = ui
                .allocate_rect(body, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                pinned = Some(tile.name.clone());
            }
        }
        let is_sel = !tile.is_free && selected.as_deref() == Some(tile.name.as_str());
        if is_sel {
            selected_body = Some(body);
        }
        paint_tile(ui, rect, tile, *slot, body, is_sel);
        x += slot.width + partitions::TILE_GAP;
    }
    if let Some(name) = pinned {
        state.selected_partition = Some(name);
    }
    selected_body
}

/// One tile: the A1 selected chrome (or the raised card), the floor marks
/// and the size-variant content. Pure painter code.
#[allow(clippy::too_many_arguments)] // the `hero::paint_cell` precedent
fn paint_tile(
    ui: &mut egui::Ui,
    rect: Rect,
    tile: &SpaceTile,
    slot: TileSlot,
    body: Rect,
    selected: bool,
) {
    let painter = ui.painter();
    if selected {
        // A1 seamless tab merge: the #282828 fill extends flush down to the
        // band bottom (the inspector's top rule lands there in DD3 and is
        // masked under the tile), capped by the 2 px white cap + rule walls.
        // Q5: the walls snap to the fill's edge columns — left rides
        // `body.min.x` (the fill's first column), right one pixel inside
        // `body.max.x` (the fill's last column, the inspector perimeter's
        // right-wall rule) — one continuous GUIDE_PRIMARY merged frame.
        let full = Rect::from_min_size(body.min, Vec2::new(slot.width, rect.max.y - body.min.y));
        painter.rect_filled(full, theme::RADIUS_SHARP, theme::CARD_SELECTED);
        painter.rect_filled(
            Rect::from_min_size(body.min, Vec2::new(slot.width, CAP_H)),
            theme::RADIUS_SHARP,
            theme::PRIMARY,
        );
        for wx in [body.min.x, body.max.x - 1.0] {
            painter.vline(
                wx,
                (body.min.y + CAP_H)..=rect.max.y,
                Stroke::new(1.0, theme::GUIDE_PRIMARY),
            );
        }
    } else {
        painter.rect_filled(body, theme::RADIUS_SHARP, theme::CARD_RAISED);
        painter.rect_stroke(
            body,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::HAIRLINE),
            StrokeKind::Middle,
        );
    }
    paint_floor_marks(ui, tile, slot, body);
    if body.width() < SMALL_TILE_W {
        paint_small_tile(ui, tile, body);
    } else {
        paint_large_tile(ui, tile, body);
    }
}

/// The floor vocabulary: the `FREE` tail hatches whole; a floored unmounted
/// tile gets the subtle bottom hatch + `≈` mark (a floored mounted tile
/// speaks with its usage bar instead — the A1 mock's grammar).
fn paint_floor_marks(ui: &mut egui::Ui, tile: &SpaceTile, slot: TileSlot, body: Rect) {
    let painter = ui.painter();
    if tile.is_free {
        let inner = Rect::from_min_size(
            Pos2::new(body.min.x + 1.0, body.min.y + 1.0),
            Vec2::new(body.width() - 2.0, body.height() - 2.0),
        );
        for seg in partitions::hatch_45(inner, HATCH_SPACING) {
            painter.add(egui::Shape::line(
                seg.to_vec(),
                Stroke::new(1.0, theme::HAIRLINE),
            ));
        }
        return;
    }
    if !slot.floored || tile.mount.is_some() {
        return;
    }
    let band = Rect::from_min_size(
        Pos2::new(body.min.x + 1.0, body.max.y - HATCH_BAND_H),
        Vec2::new(body.width() - 2.0, HATCH_BAND_H - 1.0),
    );
    for seg in partitions::hatch_45(band, HATCH_SPACING) {
        painter.add(egui::Shape::line(
            seg.to_vec(),
            Stroke::new(1.0, theme::HAIRLINE),
        ));
    }
    let ctx = ui.ctx();
    label_node(ctx, partitions::FLOOR_MARK);
    painter.text(
        Pos2::new(body.center().x, body.max.y - HATCH_BAND_H - 4.0),
        Align2::CENTER_CENTER,
        partitions::FLOOR_MARK,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}

/// Small/floored tile: centered short label + compact size, the slim usage
/// bar when mounted (empty track = honest degrade without a story).
fn paint_small_tile(ui: &mut egui::Ui, tile: &SpaceTile, body: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    label_node(ctx, &tile.label);
    painter.text(
        Pos2::new(body.center().x, body.min.y + SMALL_LABEL_CY),
        Align2::CENTER_CENTER,
        &tile.label,
        theme::exo_bold(theme::MICRO_SIZE),
        theme::PRIMARY,
    );
    let size = partitions::compact_size(tile.size_bytes);
    label_node(ctx, &size);
    painter.text(
        Pos2::new(body.center().x, body.min.y + SMALL_SIZE_CY),
        Align2::CENTER_CENTER,
        &size,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    if tile.is_free || tile.mount.is_none() {
        return;
    }
    let track = Rect::from_min_size(
        Pos2::new(body.min.x + 6.0, body.min.y + SMALL_BAR_CY),
        Vec2::new(body.width() - 12.0, SMALL_BAR_H),
    );
    paint_usage_bar(ui, track, tile.usage_pct);
}

/// Large tile: `pN · mount` top-left, `<pct>%` top-right (`#c40606` only at
/// ≥ 90 %), `<size> · <fs>` middle, bottom usage bar when mounted. A top
/// row that cannot clear the tile degrades to the bare label (never clips).
fn paint_large_tile(ui: &mut egui::Ui, tile: &SpaceTile, body: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let pct = tile.usage_pct.map(|p| format!("{p:.0}%"));
    let pct_w = pct
        .as_deref()
        .map(|t| processes::measure(ctx, theme::exo_medium(theme::LABEL_SIZE), t))
        .unwrap_or(0.0);
    let right_inset = TILE_PAD_X;
    let full = tile
        .mount
        .as_deref()
        .map(|m| format!("{} · {m}", tile.label))
        .unwrap_or_else(|| tile.label.clone());
    let title = if processes::measure(ctx, theme::exo_medium(theme::LABEL_SIZE), &full)
        + TILE_PAD_X
        + pct_w
        + right_inset
        > body.width()
    {
        tile.label.clone()
    } else {
        full
    };
    label_node(ctx, &title);
    painter.text(
        Pos2::new(body.min.x + TILE_PAD_X, body.min.y + LARGE_TOP_CY),
        Align2::LEFT_CENTER,
        &title,
        theme::exo_medium(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
    let pct_text = pct.unwrap_or_else(format::em_dashes);
    label_node(ctx, &pct_text);
    painter.text(
        Pos2::new(body.max.x - right_inset, body.min.y + LARGE_TOP_CY),
        Align2::RIGHT_CENTER,
        &pct_text,
        theme::exo_medium(theme::LABEL_SIZE),
        partitions::usage_ink(tile.usage_pct),
    );
    let fs = tile.fs.as_deref().unwrap_or("");
    let meta = format!(
        "{} · {}",
        format::format_binary_bytes(tile.size_bytes),
        if fs.is_empty() {
            format::em_dashes()
        } else {
            fs.to_owned()
        }
    );
    label_node(ctx, &meta);
    painter.text(
        Pos2::new(body.min.x + TILE_PAD_X, body.min.y + LARGE_META_CY),
        Align2::LEFT_CENTER,
        &meta,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    if tile.is_free || tile.mount.is_none() {
        return;
    }
    let track = Rect::from_min_size(
        Pos2::new(body.min.x + TILE_PAD_X, body.max.y - LARGE_BAR_H - 6.0),
        Vec2::new(body.width() - 2.0 * TILE_PAD_X, LARGE_BAR_H),
    );
    paint_usage_bar(ui, track, tile.usage_pct);
}

/// The sharp usage track: `#333333` body, white (or `#c40606` at ≥ 90 %)
/// fill; `None` leaves the honest empty track.
fn paint_usage_bar(ui: &mut egui::Ui, track: Rect, pct: Option<f32>) {
    let painter = ui.painter();
    painter.rect_filled(track, theme::RADIUS_SHARP, theme::HAIRLINE);
    if let Some(p) = pct {
        let fill = Rect::from_min_size(
            track.min,
            Vec2::new(partitions::bar_fill_width(p, track.width()), track.height()),
        );
        painter.rect_filled(fill, theme::RADIUS_SHARP, partitions::usage_ink(Some(p)));
    }
}
