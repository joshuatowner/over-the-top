//! Memory widget: the v1 2D block-matrix usage grid (`SPEC.md` §5.2, v1
//! `src/ts/ui/memory/**`).
//!
//! The widget renders v1's `UsageGrid`: a centered matrix of 8×8px square
//! cells on a 12px pitch (4px gaps), filled in a deterministic shuffled order
//! under a header row carrying the bold `MEMORY` title (left) and the binary
//! `active / total` readout (right). Cells have no strokes or borders (v1
//! `.usage-grid-item { stroke: none }`), and the matrix never overflows its
//! content box: when the body cannot fit a full cell the widget renders the
//! header only.
//!
//! **T19 — strict 2-tier shading:** v1 `graph.tsx` maps ONLY
//! `memoryActiveUsage` onto the grid (`getGridValues`; the buff/cache entry
//! is commented out), so cells are binary: active `#FFFFFF`, free
//! `rgb(50,50,50)` — no mid-gray buff/cache tier. The shuffled fill-order
//! permutation depends only on the grid size, so it is cached per
//! `(rows, cols)` ([`PermutationCache`]) and regenerated only on resize, not
//! on every paint.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use ott_core::MemorySnapshot;

use crate::{format, theme};

/// Cell edge length in px (v1 `gridSize = 8`).
pub const CELL_SIZE: f32 = 8.0;
/// Gap between neighbouring cells in px (v1 `spacing = 4`).
pub const CELL_SPACING: f32 = 4.0;
/// Cell pitch: cell edge + gap (v1 `gridSizePadding = 12`).
pub const CELL_PITCH: f32 = CELL_SIZE + CELL_SPACING;
/// Header row height in px (SPEC §5.2: a ~15–20px row for the 15px Exo
/// `.memory-info` header).
const HEADER_HEIGHT: f32 = 20.0;
/// Side margins of the `.memory-info` header row (v1 SCSS: 6px per side).
const HEADER_SIDE_MARGIN: f32 = 6.0;
/// v1 `.memory-info` base font size: 15px Exo (bold title, regular value).
const HEADER_FONT_SIZE: f32 = 15.0;
/// §4.2 content inset (v1 `Widget.getContentSize`): the widget draws inside
/// the pixel rect minus 20px width / 24px height.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);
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

/// Deterministic Fisher-Yates permutation of `cells` accessor indices
/// (SPEC §5.2: v1 `shuffleArray` is seeded deterministically in v2 so
/// headless snapshots stay stable run to run).
pub fn shuffled_accessors(cells: usize) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..cells).collect();
    let mut rng = XorShift64(SHUFFLE_SEED);
    for i in (1..cells).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        perm.swap(i, j);
    }
    perm
}

/// Per-cell fill states in accessor order — strictly 2-tier per v1
/// `graph.tsx` (T19): the first `round(cells · active/total)` slots take the
/// active white tier, the rest stay free. The v1 buff/cache grid entry is
/// commented out (`// map.set(0.3, memUsage.memoryCacheUsage)`), so buff/cache
/// bytes never tint a cell.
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

/// Cache of the deterministic fill-order permutation, keyed by grid size
/// (T19): the shuffle depends only on `(rows, cols)`, so it is generated once
/// per size and reused across paints — regenerated only on resize, mirroring
/// v1 `UsageGrid.resetGrid`, which reshuffles `accessors` solely when the
/// row/column count changes.
#[derive(Debug, Default)]
pub struct PermutationCache {
    key: Option<(usize, usize)>,
    accessors: Vec<usize>,
}

impl PermutationCache {
    /// The shuffled accessor permutation for a `(rows, cols)` grid, caching
    /// the result until the grid size changes.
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

/// Paint the memory block-matrix widget into `rect` (read-only: the matrix
/// is a pure function of the snapshot). The rect is the widget's full lattice
/// rect — v1 widgets are borderless floaters (§3.3), so no frame chrome is
/// drawn around them; the header row and matrix draw inside the §4.2 content
/// box (rect − 20px width / −24px height). `cache` holds the shuffled
/// fill-order permutation, regenerated only when the grid size changes (T19).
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

    // Header row (v1 `.memory-info` + `label.tsx`): bold `MEMORY` left,
    // binary `active / total` readout right, both registered as accessibility
    // label nodes (egui painter text never reaches the widget tree on its own
    // — T4 API note).
    let title = "MEMORY".to_string();
    let values = format::format_binary_bytes(snapshot.active)
        + " / "
        + &format::format_binary_bytes(snapshot.total);
    ctx.accesskit_node_builder(egui::Id::unique(("memory_title", &title)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&title);
    });
    ctx.accesskit_node_builder(egui::Id::unique(("memory_values", &values)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(&values);
    });
    let header_cy = content.min.y + HEADER_HEIGHT * 0.5;
    painter.text(
        Pos2::new(content.min.x + HEADER_SIDE_MARGIN, header_cy),
        Align2::LEFT_CENTER,
        &title,
        theme::exo_bold(HEADER_FONT_SIZE),
        theme::PRIMARY,
    );
    painter.text(
        Pos2::new(content.max.x - HEADER_SIDE_MARGIN, header_cy),
        Align2::RIGHT_CENTER,
        &values,
        theme::exo(HEADER_FONT_SIZE),
        theme::PRIMARY,
    );

    // Body: the area below the header. The matrix never overflows the content
    // box — when a full cell does not fit, the header renders alone (§5.2).
    let body = Rect::from_min_max(
        Pos2::new(content.min.x, content.min.y + HEADER_HEIGHT),
        content.max,
    );
    let metrics = grid_metrics(body.size());
    if metrics.rows == 0 || metrics.columns == 0 {
        return;
    }

    let cells = metrics.rows * metrics.columns;
    let states = cell_states(cells, snapshot.active, snapshot.total);
    let accessors = cache.accessors(metrics.rows, metrics.columns);
    let origin = body.min + metrics.offset;
    // v1 render order: column-major (`i` = column, `j` = row), with the fill
    // value taken through the shuffled accessor permutation.
    for col in 0..metrics.columns {
        for row in 0..metrics.rows {
            let value = states[accessors[col * metrics.rows + row]];
            let pos = origin + Vec2::new(col as f32, row as f32) * CELL_PITCH;
            painter.rect_filled(
                Rect::from_min_size(pos, Vec2::splat(CELL_SIZE)),
                0.0,
                value.color(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn grid_math_matches_v1_reset_grid() {
        // SPEC §5.2: rows = floor(H/12), columns = floor(W/12), centered via
        // (body - (n*12 - 4)) / 2. The 1440×900 memory body is 980×256.
        let m = grid_metrics(Vec2::new(980.0, 256.0));
        assert_eq!(m.rows, 21);
        assert_eq!(m.columns, 81);
        assert_eq!(m.offset.x, (980.0 - (81 * 12 - 4) as f32) / 2.0);
        assert_eq!(m.offset.y, (256.0 - (21 * 12 - 4) as f32) / 2.0);
        assert_eq!(m.offset.x, 6.0);
        assert_eq!(m.offset.y, 4.0);
    }

    #[test]
    fn grid_metrics_center_the_matrix_on_odd_remainders() {
        let m = grid_metrics(Vec2::new(100.0, 100.0));
        assert_eq!((m.rows, m.columns), (8, 8));
        let grid_w = (8 * 12 - 4) as f32;
        assert!((m.offset.x - (100.0 - grid_w) / 2.0).abs() < 1e-3);
        assert!((m.offset.y - (100.0 - grid_w) / 2.0).abs() < 1e-3);
        // The grid always fits inside the body with non-negative margins.
        assert!(m.offset.x >= 0.0 && m.offset.y >= 0.0);
        assert!(m.offset.x + grid_w <= 100.0 && m.offset.y + grid_w <= 100.0);
    }

    #[test]
    fn tiny_rects_fit_no_cells_and_render_header_only() {
        // Less than one 12px pitch on either axis: no cells at all.
        assert_eq!(grid_metrics(Vec2::new(11.0, 11.0)).rows, 0);
        assert_eq!(grid_metrics(Vec2::new(11.0, 11.0)).columns, 0);
        assert_eq!(grid_metrics(Vec2::new(0.0, 500.0)).columns, 0);
        assert_eq!(grid_metrics(Vec2::new(500.0, 0.0)).rows, 0);
        // Exactly one pitch on both axes fits a single cell.
        let m = grid_metrics(Vec2::new(12.0, 12.0));
        assert_eq!((m.rows, m.columns), (1, 1));
        assert_eq!(m.offset, Vec2::new(2.0, 2.0));
    }

    #[test]
    fn shuffle_is_a_deterministic_permutation() {
        let a = shuffled_accessors(60);
        let b = shuffled_accessors(60);
        assert_eq!(a, b, "the fixed seed must replay identically");
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..60).collect::<Vec<_>>(), "must be a permutation");
        assert_ne!(a, (0..60).collect::<Vec<_>>(), "the shuffle must scramble");
        assert!(shuffled_accessors(0).is_empty());
        assert_eq!(shuffled_accessors(1), vec![0]);
    }

    #[test]
    fn cell_states_partition_into_two_tiers() {
        // T19 / v1 graph.tsx: strictly binary shading — active white, free
        // dark gray. buff/cache bytes never tint a cell (the v1 cache entry
        // is commented out), so a 25%-cache snapshot paints ZERO mid-gray
        // cells: 50 active + 50 free, nothing in between.
        let states = cell_states(100, 50 * GIB, 100 * GIB);
        assert_eq!(
            states.iter().filter(|s| **s == CellState::Active).count(),
            50
        );
        assert_eq!(states.iter().filter(|s| **s == CellState::Free).count(), 50);
        // Tiers fill in accessor order: active first, free last (v1 onUpdate).
        assert_eq!(states[0], CellState::Active);
        assert_eq!(states[99], CellState::Free);

        // buffcache is not even a parameter any more: the fill follows
        // `active / total` alone (v1 `getGridValues` maps only active).
        assert_eq!(
            cell_states(10, 9 * GIB, 10 * GIB)
                .iter()
                .filter(|s| **s == CellState::Active)
                .count(),
            9
        );

        // Degenerate inputs never panic or overflow.
        assert!(cell_states(0, 0, 0).is_empty());
        assert!(cell_states(10, 0, 0).iter().all(|s| *s == CellState::Free));
        // Over-filled snapshots clamp to the grid.
        let full = cell_states(10, 10 * GIB, 10 * GIB);
        assert!(full.iter().all(|s| *s == CellState::Active));
        // The active fraction rounds: 0.56 of 100 cells → 56 white.
        let states = cell_states(100, 56, 100);
        assert_eq!(
            states.iter().filter(|s| **s == CellState::Active).count(),
            56
        );
    }

    #[test]
    fn tier_colors_are_monochrome_two_tier() {
        assert_eq!(CellState::Free.color(), Color32::from_rgb(50, 50, 50));
        assert_eq!(CellState::Active.color(), Color32::from_rgb(255, 255, 255));
        // Grey-white gradient endpoints and partial (edge) cells.
        assert_eq!(cell_gradient_color(0.0), Color32::from_rgb(50, 50, 50));
        assert_eq!(cell_gradient_color(1.0), Color32::from_rgb(255, 255, 255));
        let mid = cell_gradient_color(0.5);
        assert!((140..=165).contains(&mid.r()), "mid lerp got {mid:?}");
        assert_eq!(cell_gradient_color(-1.0), Color32::from_rgb(50, 50, 50));
        assert_eq!(cell_gradient_color(2.0), Color32::from_rgb(255, 255, 255));
    }

    #[test]
    fn permutation_cache_regenerates_only_on_resize() {
        let mut cache = PermutationCache::default();

        // First request generates the permutation for the grid size.
        let first: Vec<usize> = cache.accessors(21, 81).to_vec();
        assert_eq!(first, shuffled_accessors(21 * 81));

        // Repeated paints at the SAME (rows, cols) reuse the cached slice —
        // pointer-identical, so no per-paint regeneration (T19).
        let p1 = cache.accessors(21, 81).as_ptr();
        let p2 = cache.accessors(21, 81).as_ptr();
        assert_eq!(p1, p2, "same grid size must reuse the cached permutation");

        // A different grid size regenerates (resize).
        let resized: Vec<usize> = cache.accessors(10, 10).to_vec();
        assert_eq!(resized, shuffled_accessors(100));
        assert_eq!(resized.len(), 100);

        // Back to the original size regenerates again (cache is single-slot).
        let restored: Vec<usize> = cache.accessors(21, 81).to_vec();
        assert_eq!(restored, first);

        // The cached permutation is always a valid shuffle of the cell count.
        let mut sorted = restored;
        sorted.sort_unstable();
        assert_eq!(sorted, (0..21 * 81).collect::<Vec<_>>());
    }
}
