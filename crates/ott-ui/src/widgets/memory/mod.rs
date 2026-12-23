//! Memory widget: v1's 2D block-matrix usage grid (`SPEC.md` §5.2, v1
//! `src/ts/ui/memory/**`) — a centered matrix of 8×8px square cells on a
//! 12px pitch, filled in deterministic shuffled order under a reserved header
//! band (R2: the bold `MEMORY` title and the binary `active / total` readout
//! ride the shared framing tag rule above the widget rect instead). Cells have
//! no strokes or borders (v1 `.usage-grid-item { stroke: none }`), and the
//! matrix never overflows its content box: when the body cannot fit a full
//! cell the widget renders the header band only. R3 (`Swap Alt 1`, C3 study
//! `swap_alt1_refined`): when the machine has swap, a refined 2-row swap
//! block band with its own `SWAP` / `used / total` sub-header rides the
//! bottom of the content rect behind a crisp 1px `#333333` tier hairline.

use eframe::egui::emath::GuiRounding;
use eframe::egui::epaint;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use ott_core::MemorySnapshot;

use crate::{format, theme, widgets::framing};

/// Cell edge length in px (v1 `gridSize = 8`).
pub const CELL_SIZE: f32 = 8.0;
/// Gap between neighbouring cells in px (v1 `spacing = 4`).
pub const CELL_SPACING: f32 = 4.0;
/// Cell pitch: cell edge + gap (v1 `gridSizePadding = 12`).
pub const CELL_PITCH: f32 = CELL_SIZE + CELL_SPACING;
/// Header row height in px (SPEC §5.2: a ~15–20px row for the 15px Exo
/// `.memory-info` header). R2: the band stays reserved while its title and
/// readout ride the framing tag rule above the widget rect.
const HEADER_HEIGHT: f32 = 20.0;
/// §4.2 content inset (v1 `Widget.getContentSize`): the widget draws inside
/// the pixel rect minus 20px width / 24px height.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
/// §4.2 content box of a lattice rect (same inset as the network widget).
pub fn content_rect(rect: Rect) -> Rect {
    Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    )
}
/// Fixed seed of the deterministic fill-order shuffle (SPEC §5.2: the v1
/// `shuffleArray` permutation is seeded in v2 so snapshots are stable).
pub const SHUFFLE_SEED: u64 = 0x5EED;

/// Cell fill tier — strictly binary per v1 `graph.tsx` (T19): active memory
/// paints the white tier, everything else stays free. The v1 buff/cache grid
/// entry is commented out, so there is NO mid-gray tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellState {
    /// Free memory — `rgb(50,50,50)` (grey-white gradient stop 0).
    Free,
    /// Active memory — `#FFFFFF` (grey-white gradient stop 1).
    Active,
}

impl CellState {
    /// Monochrome tier fill of this state.
    pub fn color(self) -> Color32 {
        match self {
            CellState::Free => theme::FREE_CELL,
            CellState::Active => theme::USED_CELL,
        }
    }
}

/// Centered grid geometry of a body rect (SPEC §5.2 / v1 `resetGrid`):
/// `rows = floor(H / 12)`, `columns = floor(W / 12)`, and the matrix is
/// centered via `offset = (body - (n * 12 - 4)) / 2` per axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridMetrics {
    pub rows: usize,
    pub columns: usize,
    /// Top-left offset of the cell matrix inside the body.
    pub offset: Vec2,
}

/// Grid metrics for a body of `body` size (0 rows/cols when a full cell does
/// not fit, so the caller can render the header only).
pub fn grid_metrics(body: Vec2) -> GridMetrics {
    let rows = (body.y / CELL_PITCH).floor().max(0.0) as usize;
    let columns = (body.x / CELL_PITCH).floor().max(0.0) as usize;
    let grid_w = columns as f32 * CELL_PITCH - CELL_SPACING;
    let grid_h = rows as f32 * CELL_PITCH - CELL_SPACING;
    GridMetrics {
        rows,
        columns,
        offset: Vec2::new(
            (body.x - grid_w).max(0.0) / 2.0,
            (body.y - grid_h).max(0.0) / 2.0,
        ),
    }
}

// ── R3 swap tier (C3 `swap_alt1_refined`) ────────────────────────────────
/// Rows in the swap block band (C3: a clean 2-row band, same cell language
/// as the RAM matrix).
pub const SWAP_ROWS: usize = 2;
/// Height of the `SWAP` / `used / total` sub-header row in px (C3: 16px).
pub const SWAP_HEADER_HEIGHT: f32 = 16.0;
/// Air between the sub-header and the swap band in px (C3: 4px).
pub const SWAP_GAP_BAND: f32 = 4.0;
/// Air below the swap band before the content inset in px (C3: ~7px).
pub const SWAP_MARGIN_BOTTOM: f32 = 7.0;
/// Air between the tier hairline and the RAM matrix in px (C3: ~6px).
pub const SWAP_AIR_TOP: f32 = 6.0;

/// Pure swap-tier layout of a content rect (R3/C3): the crisp tier hairline,
/// the sub-header row, the 2-row block band and the remaining RAM body.
/// `None` when the machine has no swap (`swap_total == 0`) — the RAM matrix
/// then keeps the full height — or when the content is too short to reserve
/// the band without starving the RAM matrix below one cell pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwapBand {
    /// Pixel-snapped y of the crisp 1px `#333333` tier hairline.
    pub rule_y: f32,
    /// The `SWAP` / `used / total` sub-header row.
    pub header: Rect,
    /// The 2-row swap block band (cell-grid region).
    pub band: Rect,
    /// RAM grid body: below the reserved header band, above the tier air.
    pub ram_body: Rect,
}

/// Layout math of the R3 swap tier (pure, unit-tested in `tests.rs`).
pub fn swap_band_layout(content: Rect, swap_total: u64) -> Option<SwapBand> {
    if swap_total == 0 {
        return None;
    }
    let band_h = SWAP_ROWS as f32 * CELL_PITCH - CELL_SPACING;
    let band = Rect::from_min_size(
        Pos2::new(content.min.x, content.max.y - SWAP_MARGIN_BOTTOM - band_h),
        Vec2::new(content.width(), band_h),
    );
    let header = Rect::from_min_size(
        Pos2::new(
            content.min.x,
            band.min.y - SWAP_GAP_BAND - SWAP_HEADER_HEIGHT,
        ),
        Vec2::new(content.width(), SWAP_HEADER_HEIGHT),
    );
    let rule_y = header.min.y.round() + 0.5;
    let ram_body = Rect::from_min_max(
        Pos2::new(content.min.x, content.min.y + HEADER_HEIGHT),
        Pos2::new(content.max.x, rule_y - 0.5 - SWAP_AIR_TOP),
    );
    if ram_body.height() < CELL_PITCH {
        return None;
    }
    Some(SwapBand {
        rule_y,
        header,
        band,
        ram_body,
    })
}

/// Tiny xorshift64 PRNG driving the deterministic fill shuffle.
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// Deterministic Fisher-Yates permutation of `cells` accessor indices,
/// seeded per [`SHUFFLE_SEED`].
pub fn shuffled_accessors(cells: usize) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..cells).collect();
    let mut rng = XorShift64(SHUFFLE_SEED);
    for i in (1..cells).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        perm.swap(i, j);
    }
    perm
}

/// Per-cell fill states in accessor order: the first `round(cells ·
/// active/total)` slots take the active white tier, the rest stay free.
pub fn cell_states(cells: usize, active: u64, total: u64) -> Vec<CellState> {
    let mut states = vec![CellState::Free; cells];
    if cells == 0 || total == 0 {
        return states;
    }
    let n_active = (cells as f32 * (active as f32 / total as f32).clamp(0.0, 1.0)).round() as usize;
    for state in states.iter_mut().take(n_active.min(cells)) {
        *state = CellState::Active;
    }
    states
}

/// Cache of the fill-order permutation keyed by `(rows, cols)` (T19): the
/// shuffle depends only on grid size, so it regenerates on resize only —
/// mirroring v1 `UsageGrid.resetGrid`.
#[derive(Debug, Default)]
pub struct PermutationCache {
    key: Option<(usize, usize)>,
    accessors: Vec<usize>,
}

impl PermutationCache {
    /// The shuffled accessor permutation for a `(rows, cols)` grid.
    pub fn accessors(&mut self, rows: usize, cols: usize) -> &[usize] {
        if self.key != Some((rows, cols)) {
            self.accessors = shuffled_accessors(rows * cols);
            self.key = Some((rows, cols));
        }
        &self.accessors
    }
}

/// v1 `GREY_WHITE_GRADIENT` / `getColorForPercentage`: linear lerp of each
/// channel from `FREE_CELL` (value 0.0) to `PRIMARY` (value 1.0); partial
/// (edge) cells use the intermediate gray tones (SPEC §5.2 state table).
pub fn cell_gradient_color(value: f32) -> Color32 {
    let t = value.clamp(0.0, 1.0);
    let free = theme::FREE_CELL;
    let mix =
        |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * t).round() as u8;
    Color32::from_rgb(mix(free.r(), 255), mix(free.g(), 255), mix(free.b(), 255))
}

/// Paint the memory block-matrix into `rect` (read-only: a pure function of
/// the snapshot). Borderless floater (§3.3); the matrix draws inside the §4.2
/// content box below the reserved header band. `cache` holds the shuffled
/// fill order (T19).
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &MemorySnapshot,
    cache: &mut PermutationCache,
) {
    let content = Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    );

    // R2: the header band stays reserved for the grid, but its title and
    // binary readout now ride the framing tag rule (`paint_top_tag_rule` in
    // `app/panels.rs`) — no duplicate `MEMORY` text inside the widget.

    // R3: when the machine has swap, the C3 tier claims the bottom of the
    // content rect; otherwise the RAM matrix keeps the full body.
    let swap = swap_band_layout(content, snapshot.swap_total);
    let body = swap.as_ref().map_or_else(
        || {
            Rect::from_min_max(
                Pos2::new(content.min.x, content.min.y + HEADER_HEIGHT),
                content.max,
            )
        },
        |band| band.ram_body,
    );

    // Body below the header; header-only when no full cell fits (§5.2).
    let metrics = grid_metrics(body.size());
    if metrics.rows > 0 && metrics.columns > 0 {
        let cells = metrics.rows * metrics.columns;
        let states = cell_states(cells, snapshot.active, snapshot.total);
        let accessors = cache.accessors(metrics.rows, metrics.columns);
        let origin = body.min + metrics.offset;
        // O2: batch the cells into two `epaint::Mesh`es (free/active)
        // instead of one `Shape::Rect` per cell — REDRAW_AUDIT §3.2 measured
        // a 10–18× win. Cells never overlap (8px cells on a 12px pitch; even
        // the feather skirt stays inside the 4px gap), so splitting the
        // emission into two meshes is render-identical.
        let ppp = ctx.pixels_per_point();
        let mut meshes = CellMeshes::default();
        push_grid(
            &mut meshes,
            &CellGrid {
                origin,
                rows: metrics.rows,
                columns: metrics.columns,
                states: &states,
                accessors,
            },
            ppp,
        );
        meshes.emit(painter);
    }

    if let Some(band) = &swap {
        paint_swap_tier(ctx, painter, content, band, snapshot);
    }
}

/// O2: the free/active `epaint::Mesh` pair a cell grid batches into.
#[derive(Default)]
struct CellMeshes {
    free: epaint::Mesh,
    active: epaint::Mesh,
}

impl CellMeshes {
    /// Emit the non-empty meshes as batched shapes (O2).
    fn emit(self, painter: &egui::Painter) {
        if !self.free.is_empty() {
            painter.add(epaint::Shape::Mesh(self.free.into()));
        }
        if !self.active.is_empty() {
            painter.add(epaint::Shape::Mesh(self.active.into()));
        }
    }
}

/// A cell grid ready to push: origin, extents and the fill states / accessor
/// permutation in v1 column-major render order.
struct CellGrid<'a> {
    origin: Pos2,
    rows: usize,
    columns: usize,
    states: &'a [CellState],
    accessors: &'a [usize],
}

/// Push a column-major cell grid (v1 render order: `i` = column, `j` = row,
/// fill taken through the shuffled accessor permutation) into the O2
/// free/active mesh pair — cells never overlap (8px cells on a 12px pitch;
/// even the feather skirt stays inside the 4px gap), so batching into two
/// meshes is render-identical.
fn push_grid(meshes: &mut CellMeshes, grid: &CellGrid, pixels_per_point: f32) {
    for col in 0..grid.columns {
        for row in 0..grid.rows {
            let value = grid.states[grid.accessors[col * grid.rows + row]];
            let pos = grid.origin + Vec2::new(col as f32, row as f32) * CELL_PITCH;
            let rect = Rect::from_min_size(pos, Vec2::splat(CELL_SIZE));
            let mesh = match value {
                CellState::Active => &mut meshes.active,
                CellState::Free => &mut meshes.free,
            };
            push_cell(mesh, rect, value.color(), pixels_per_point);
        }
    }
}

/// R3: paint the swap tier — the crisp 1px `#333333` tier hairline, the
/// `SWAP` / `used / total` sub-header (`INK_SUB` tag-rule grammar, both
/// strings registered as accesskit labels) and the 2-row shuffled block band
/// in the same binary cell language as the RAM matrix.
fn paint_swap_tier(
    ctx: &egui::Context,
    painter: &egui::Painter,
    content: Rect,
    band: &SwapBand,
    snapshot: &MemorySnapshot,
) {
    painter.hline(
        content.min.x..=content.max.x,
        band.rule_y,
        Stroke::new(1.0, theme::HAIRLINE),
    );

    ctx.accesskit_node_builder(egui::Id::unique(("memory_swap_tag", "SWAP")), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label("SWAP");
    });
    let stat = format::format_binary_bytes(snapshot.swap_used)
        + " / "
        + &format::format_binary_bytes(snapshot.swap_total);
    ctx.accesskit_node_builder(
        egui::Id::unique(("memory_swap_tag", stat.clone())),
        |node| {
            node.set_role(egui::accesskit::Role::Label);
            node.set_label(&stat);
        },
    );
    let label_font = theme::exo_bold(theme::TAG_SIZE);
    let stat_font = theme::exo(theme::TAG_SIZE);
    painter.text(
        Pos2::new(content.min.x + framing::TAG_MARGIN, band.header.center().y),
        Align2::LEFT_CENTER,
        "SWAP",
        label_font,
        theme::INK_SUB,
    );
    painter.text(
        Pos2::new(content.max.x - framing::TAG_MARGIN, band.header.center().y),
        Align2::RIGHT_CENTER,
        &stat,
        stat_font,
        theme::INK_SUB,
    );

    // 2-row block band: same shuffled binary tiers as the RAM matrix. The
    // band is tiny (~160 cells), so a fresh deterministic shuffle per paint
    // costs nothing and keeps the RAM permutation cache single-slot.
    let columns = (band.band.width() / CELL_PITCH).floor() as usize;
    if columns == 0 {
        return;
    }
    // V-10 (QA verify): the tier rides the RAM matrix's exact fill rule —
    // count-based `cell_states` over the deterministic Fisher-Yates
    // `shuffled_accessors` order (v1 `UsageGrid.resetGrid`) — so sparse
    // usage scatters isolated lit cells by design; contiguity is not part
    // of the swap tier's contract and this is no fill-rule regression.
    let states = cell_states(SWAP_ROWS * columns, snapshot.swap_used, snapshot.swap_total);
    let accessors = shuffled_accessors(states.len());
    let origin = band.band.min + grid_metrics(band.band.size()).offset;
    let ppp = ctx.pixels_per_point();
    let mut meshes = CellMeshes::default();
    push_grid(
        &mut meshes,
        &CellGrid {
            origin,
            rows: SWAP_ROWS,
            columns,
            states: &states,
            accessors: &accessors,
        },
        ppp,
    );
    meshes.emit(painter);
}

/// Append one cell to `mesh` with EXACTLY the geometry egui's tessellator
/// produces for `painter.rect_filled(rect, 0.0, color)` (O2 batching):
/// pixel-round the rect (the `round_rects_to_pixels` default for a
/// zero-radius filled rect), then run the same public `epaint` path pipeline
/// the `Tessellator` itself uses — `add_line_loop` (identical corner
/// normals) + `fill` (identical feathering skirt + fan at the
/// `feathering_size_in_pixels = 1.0` default). The
/// `batched_cells_are_tessellation_identical` test pins this against
/// `Context::tessellate`, and the snapshot PNGs stay byte-identical.
fn push_cell(mesh: &mut epaint::Mesh, rect: Rect, color: Color32, pixels_per_point: f32) {
    // 8px cells are never "thin" (the tessellator's line-segment fallback
    // needs width/height <= 2 * feathering = 2/ppp points, and ppp >= 1),
    // so the rect path always applies.
    let rect = rect.round_to_pixels(pixels_per_point);
    let mut path = epaint::tessellator::Path::default();
    path.add_line_loop(&[
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]);
    path.fill(1.0 / pixels_per_point, color, mesh);
}

#[cfg(test)]
mod tests;
