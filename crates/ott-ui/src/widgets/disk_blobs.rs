//! T33: Disk Voronoi blob chart — v1 `disk/usageblob/usageBlobChart.tsx` +
//! the `diskDisplay.tsx` chart half: filled polygon cells (used `#FFFFFF` /
//! free `rgb(50,50,50)`, river untouched), `#4D4D4D` border chains, and the
//! hover white border + centroid label. V4: the chart scales to the panel —
//! a `≥140px` floor (the C4 3-cell disk band is 150px) and a `360px` cap,
//! with the 2px v1 strokes scaled by the viewBox ratio so small bands stay
//! crisp — and shares one hover state with the T29 partition list.

use std::collections::BTreeMap;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::voronoi::{
    build_adjacency, clip_to_disk, filter_min_proportional_sites, generate_sites, lloyd_relaxation,
    mark_used_cells, optimizing_assign, v1_disk_site_config, Bbox, BorderPath, ClusterRequest,
    ClusteredCell, DiskAnalyzer, Prng, Pt, RIVER, V1_OPTIMIZER_RUNS, V1_RELAXATION_ITERATIONS,
    V1_VISIBLE_RADIUS,
};
use ott_core::{display_label, PartitionInfo};

use crate::{theme, widgets::framing};

/// v1 `internalResolution`: the SVG `viewBox` side length (px).
pub const VIEWBOX: f32 = 400.0;
/// v1 `diskDisplay.tsx`: proportional-site filter denominator / minimum.
const FILTER_NUM_SITES: usize = 1000;
const FILTER_MIN_SITES: usize = 5;
/// Fixed cluster seed — v1 used `Math.random()`; pinned for determinism.
const CLUSTER_SEED: u64 = 0x07150;
/// Fixed seed for the used-cell shuffle (v1 `shuffleArray`).
const USED_SEED: u64 = 0x5EA0001;
/// v1 cell stroke: `#242424` 2px negative-space separators.
const CELL_STROKE: Stroke = Stroke {
    width: 2.0,
    color: theme::BG,
};
/// v1 disk border stroke: `rgb(76.5,76.5,76.5)` = `#4D4D4D`, 2px.
const BORDER_STROKE: Stroke = Stroke {
    width: 2.0,
    color: theme::GUIDE_PRIMARY,
};
/// v1 hovered-disk border: white, 2px.
const HOVER_BORDER_STROKE: Stroke = Stroke {
    width: 2.0,
    color: theme::PRIMARY,
};
/// v1 hover label: bold Exo on an 8px-padded `#333333` plate — Q3 scale
/// title step (was a private 16px).
const LABEL_FONT_SIZE: f32 = theme::TITLE_SIZE;
const LABEL_PADDING: f32 = 8.0;
/// v1 chart/list side margins around the 1px `vertical-divider`.
const MARGIN: f32 = 20.0;

/// Clustered chart data from the T30–T32 pipeline over one partition table.
#[derive(Debug, Clone, PartialEq)]
pub struct Clustered {
    /// Clustered cells in diagram order.
    pub cells: Vec<ClusteredCell>,
    /// Per-disk chained border polylines (v1 `getDiskBorders`).
    pub borders: BTreeMap<String, Vec<BorderPath>>,
    /// Per-disk largest-component centroids (v1 `getComponentCentroids`).
    pub centroids: BTreeMap<String, Pt>,
}

/// Cached blob chart. The T30–T32 geometry + assignment pipeline (~27ms)
/// reruns only when the partition *set* (labels + capacities) changes; the
/// assignment keys on capacity alone, so usage-only drift just recolors the
/// cached cells — bit-identical to a full rebuild (F7: a 5s usage tick must
/// never hitch the UI thread).
#[derive(Default)]
pub struct DiskBlobsState {
    fingerprint: Vec<(String, u64)>,
    usage_bits: Vec<u32>,
    chart: Option<Clustered>,
}

impl DiskBlobsState {
    /// Rebuild the chart when the partition set changes; recolor the cached
    /// cells when only usage drifts ([`DiskBlobsState::recolor`]).
    pub fn ensure_chart(&mut self, partitions: &[PartitionInfo]) {
        let fingerprint: Vec<(String, u64)> = partitions
            .iter()
            .map(|p| (p.label.clone(), p.capacity))
            .collect();
        let usage_bits: Vec<u32> = partitions
            .iter()
            .map(|p| p.usage_percent.to_bits())
            .collect();
        if self.chart.is_some() && self.fingerprint == fingerprint {
            if self.usage_bits != usage_bits {
                self.recolor(partitions);
                self.usage_bits = usage_bits;
            }
            return;
        }
        self.fingerprint = fingerprint;
        self.usage_bits = usage_bits;
        self.chart = Some(build_cluster(partitions));
    }

    /// F7: usage-only drift — clear the used flags and re-mark from the
    /// cached assignment with the fresh seeded shuffle: exactly the
    /// [`mark_used_cells`] stage of a full rebuild, without rerunning the
    /// geometry/assignment pipeline.
    fn recolor(&mut self, partitions: &[PartitionInfo]) {
        let Some(chart) = &mut self.chart else {
            return;
        };
        for cell in &mut chart.cells {
            cell.is_used = false;
        }
        mark_used_cells(&mut chart.cells, partitions, &mut Prng::new(USED_SEED));
    }

    /// The built chart, once [`ensure_chart`](Self::ensure_chart) has run.
    pub fn chart(&self) -> Option<&Clustered> {
        self.chart.as_ref()
    }
}

/// v1 `diskDisplay.tsx` pipeline: 1016 sites → Lloyd 5 → clip r=180 →
/// adjacency → ≥5-proportional-site filter → 3-run optimizer → seeded
/// used-cell marking, then border/centroid tracing for rendering.
pub fn build_cluster(partitions: &[PartitionInfo]) -> Clustered {
    let cfg = v1_disk_site_config();
    let bbox = Bbox::new(0.0, 0.0, VIEWBOX as f64, VIEWBOX as f64);
    let sites = generate_sites(&cfg, CLUSTER_SEED);
    let relaxed = lloyd_relaxation(&sites, bbox, V1_RELAXATION_ITERATIONS);
    let diagram = clip_to_disk(&relaxed, cfg.center, V1_VISIBLE_RADIUS);
    let adjacency = build_adjacency(&diagram);
    let filtered = filter_min_proportional_sites(partitions, FILTER_NUM_SITES, FILTER_MIN_SITES);
    let req = ClusterRequest {
        diagram: &diagram,
        adjacency: &adjacency,
        partitions: &filtered,
        num_sites: diagram.cells.len(),
        width: VIEWBOX as f64,
        height: VIEWBOX as f64,
        seed: CLUSTER_SEED,
    };
    let mut cells = optimizing_assign(&req, V1_OPTIMIZER_RUNS);
    mark_used_cells(&mut cells, &filtered, &mut Prng::new(USED_SEED));
    let (borders, centroids) = {
        let analyzer = DiskAnalyzer::new(&cells, &adjacency);
        (analyzer.border_paths(), analyzer.component_centroids())
    };
    Clustered {
        cells,
        borders,
        centroids,
    }
}

/// V4 chart floor/cap: the blob chart renders from a 140px-tall panel up
/// (the C4 3-cell disk band is 150px), side capped at 360px so tall/4K bands
/// keep breathing room around the circular clip.
pub const CHART_MIN_PX: f32 = 140.0;
pub const CHART_MAX_PX: f32 = 360.0;

/// `true` when the panel carries the blob chart (V4 ≥140px floor).
pub fn chart_visible(rect: Rect) -> bool {
    rect.height() >= CHART_MIN_PX
}

/// T4: the composite's content top — the chart, divider and list all start on
/// [`framing::TITLE_CONTENT_GAP`] below the panel's tag rule, so the DISK
/// title bar keeps the shared breathing room (the circle used to touch the
/// rule). The V4 chart gate still reads the full panel rect: the title bar is
/// chrome, the chart draws in what the band leaves under it.
fn content_top(rect: Rect) -> f32 {
    framing::content_top(rect)
}

/// Chart div: `[panel.min.x, +min(panel_height, CHART_MAX_PX)]` wide, from
/// the title-bar gap down to the band bottom.
pub fn chart_rect(rect: Rect) -> Rect {
    let top = content_top(rect);
    Rect::from_min_size(
        Pos2::new(rect.min.x, top),
        Vec2::new(rect.height().min(CHART_MAX_PX), (rect.max.y - top).max(0.0)),
    )
}

/// v1 `vertical-divider`: 1px `#444` after the chart's 20px right margin,
/// spanning the content band below the title bar.
pub fn divider_rect(rect: Rect) -> Rect {
    let top = content_top(rect);
    Rect::from_min_size(
        Pos2::new(chart_rect(rect).max.x + MARGIN, top),
        Vec2::new(1.0, (rect.max.y - top).max(0.0)),
    )
}

/// v1 list wrapper: the remainder after the divider + 20px left margin,
/// below the title bar.
pub fn list_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(divider_rect(rect).max.x + MARGIN, content_top(rect)),
        rect.max,
    )
}

/// SVG `viewBox 0 0 400 400` with `xMidYMid meet` inside the chart div.
pub fn content_rect(chart: Rect) -> Rect {
    let side = VIEWBOX.min(chart.width().min(chart.height()));
    let min = Pos2::new(
        chart.min.x + (chart.width() - side) / 2.0,
        chart.min.y + (chart.height() - side) / 2.0,
    );
    Rect::from_min_size(min, Vec2::splat(side))
}

/// Map a viewBox point to screen space (uniform `meet` scale, centered).
pub fn viewbox_to_screen(content: Rect, v: Pt) -> Pos2 {
    let scale = f64::from(content.width()) / f64::from(VIEWBOX);
    Pos2::new(
        content.min.x + (v.x * scale) as f32,
        content.min.y + (v.y * scale) as f32,
    )
}

/// Map a screen point back into viewBox space (hover hit-testing).
fn screen_to_viewbox(content: Rect, p: Pos2) -> Pt {
    let scale = f64::from(content.width()) / f64::from(VIEWBOX);
    Pt::new(
        f64::from(p.x - content.min.x) / scale,
        f64::from(p.y - content.min.y) / scale,
    )
}

/// Ray-cast point-in-polygon (the v1 per-cell SVG hit-test equivalent).
pub fn point_in_polygon(p: Pt, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// Disk under a viewBox-space pointer, if any (river cells never hover).
pub fn hover_disk_at(cells: &[ClusteredCell], p: Pt) -> Option<String> {
    cells
        .iter()
        .filter(|c| c.disk_id != RIVER && c.cell.polygon.len() >= 3)
        .find(|c| point_in_polygon(p, &c.cell.polygon))
        .map(|c| c.disk_id.clone())
}

/// T33: v1 `DiskDisplay` composite — blob chart (V4: on panels ≥140px tall,
/// side capped at 360px) plus the 1px `#444` divider and the T29 list,
/// sharing one hover state. Returns the clicked disk (DD5 deep-dive
/// trigger: blob-cell click preferred, list-row click fallback).
/// `interactive` (NM1): `false` while a modal overlay owns the screen —
/// the list's scroll area goes inert so the modal keeps the wheel. The
/// sixth arg rides under the workspace `too_many_arguments` lint.
#[allow(clippy::too_many_arguments)]
pub fn paint_display(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut DiskBlobsState,
    partitions: &[PartitionInfo],
    hovered: &mut Option<(String, String)>,
    interactive: bool,
) -> Option<String> {
    if !chart_visible(rect) {
        return paint_list(ui, rect, partitions, hovered, interactive);
    }
    state.ensure_chart(partitions);
    let Some(clustered) = state.chart() else {
        return paint_list(ui, rect, partitions, hovered, interactive);
    };
    let chart_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("disk_blobs_panel"),
        egui::UiBuilder::new().max_rect(chart_rect(rect)),
    );
    let clicked = paint_chart(&chart_ui, clustered, partitions, hovered);
    let divider = divider_rect(rect);
    ui.painter().vline(
        divider.center().x,
        divider.y_range(),
        Stroke::new(1.0, theme::SECONDARY),
    );
    clicked.or_else(|| paint_list(ui, list_rect(rect), partitions, hovered, interactive))
}

/// The T29 partition list as its own top-level child ui (scroll + hover).
/// `!interactive` (NM1) disables the child: its `disk_list` scroll area
/// stops consuming the wheel and its rows stop taking hits while a modal
/// overlay owns the screen.
fn paint_list(
    ui: &mut egui::Ui,
    rect: Rect,
    partitions: &[PartitionInfo],
    hovered: &mut Option<(String, String)>,
    interactive: bool,
) -> Option<String> {
    let mut builder = egui::UiBuilder::new().max_rect(rect);
    if !interactive {
        builder = builder.disabled();
    }
    let mut child = egui::Ui::new(ui.ctx().clone(), egui::Id::unique("disk_panel"), builder);
    crate::widgets::disk::paint(&mut child, partitions, hovered)
}

/// Pointer interaction over the chart region (v1 cell `onMouseEnter` +
/// DD5 click trigger): the hovered disk and the clicked disk.
fn interact_from_pointer(
    ui: &egui::Ui,
    data: &Clustered,
    content: &Rect,
) -> (Option<String>, Option<String>) {
    let resp = ui.interact(
        ui.max_rect(),
        egui::Id::unique("disk_blob_chart"),
        Sense::click(),
    );
    let disk = resp
        .hover_pos()
        .and_then(|pos| hover_disk_at(&data.cells, screen_to_viewbox(*content, pos)));
    // DD5: a click lands on the disk under the press point (the river —
    // never a hover target — stays inert).
    let clicked = resp
        .interact_pointer_pos()
        .and_then(|pos| hover_disk_at(&data.cells, screen_to_viewbox(*content, pos)));
    // Q5: pointing-hand cursor while over a disk cell (river never hovers,
    // so it keeps the default cursor).
    if disk.is_some() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    (disk, clicked)
}

/// DF1: the unique `(label, mount_point)` hover key for a chart disk —
/// the first partition row carrying that label (the chart merges
/// same-label rows into one cell group, so the first row stands for the
/// group). Falls back to an empty mount when no row matches (a stale
/// chart over a changed partition set) — never a fabricated row.
fn hover_key_of(partitions: &[PartitionInfo], disk: &str) -> (String, String) {
    partitions.iter().find(|p| p.label == disk).map_or_else(
        || (disk.to_owned(), String::new()),
        |p| (p.label.clone(), p.mount_point.clone()),
    )
}

/// Paint cells → borders → hover border + centroid label into the chart ui.
/// Returns the clicked disk id (DD5 deep-dive trigger), if any. `hovered`
/// carries the DF1-unique `(label, mount_point)` row key (resolved from
/// the hovered disk via `partitions`); the border tint and centroid label
/// read the label half.
pub fn paint_chart(
    ui: &egui::Ui,
    data: &Clustered,
    partitions: &[PartitionInfo],
    hovered: &mut Option<(String, String)>,
) -> Option<String> {
    let chart = ui.max_rect();
    let content = content_rect(chart);
    let (hover, clicked) = interact_from_pointer(ui, data, &content);
    *hovered = hover.map(|disk| hover_key_of(partitions, &disk));
    let painter = ui.painter_at(chart);

    // V4: the v1 SVG strokes live in viewBox units, so they scale with the
    // chart — a fixed 2px separator would swallow the cells of a 150px band.
    let scale = content.width() / VIEWBOX;
    let cell_stroke = Stroke::new((CELL_STROKE.width * scale).max(0.5), CELL_STROKE.color);
    let border_stroke = Stroke::new((BORDER_STROKE.width * scale).max(0.5), BORDER_STROKE.color);
    let hover_stroke = Stroke::new(
        (HOVER_BORDER_STROKE.width * scale).max(1.0),
        HOVER_BORDER_STROKE.color,
    );

    for cell in &data.cells {
        if cell.disk_id == RIVER || cell.cell.polygon.len() < 3 {
            continue;
        }
        let pts = screen_points(&content, &cell.cell.polygon);
        let fill = if cell.is_used {
            theme::USED_CELL
        } else {
            theme::FREE_CELL
        };
        painter.add(PathShape::convex_polygon(pts, fill, cell_stroke));
    }
    for (disk, paths) in &data.borders {
        // DF1: the tint rides the label half of the row key — any row of
        // a same-label group tints the (merged) chart disk.
        let stroke = if hovered.as_ref().is_some_and(|(l, _)| l == disk) {
            hover_stroke
        } else {
            border_stroke
        };
        for path in paths {
            painter.add(egui::epaint::Shape::line(
                screen_points(&content, &path.vertices),
                stroke,
            ));
        }
    }
    if let Some((disk, _)) = hovered {
        paint_hover_label(&painter, &content, data, disk);
    }
    clicked
}

/// v1 hover label: `#333333` plate + bold white 16px text at the centroid.
/// Q6: the centroid text rides the display grammar (the `mapper/` join
/// prefix strips); the chart's disk id (the lookup key) stays intact.
fn paint_hover_label(painter: &egui::Painter, content: &Rect, data: &Clustered, disk: &str) {
    // Q6: the centroid lookup keeps the internal id; only the painted text
    // strips the `mapper/` join prefix.
    let text = display_label(disk);
    let Some(center) = data.centroids.get(disk) else {
        return;
    };
    let center = viewbox_to_screen(*content, *center);
    let font = theme::exo_bold(LABEL_FONT_SIZE);
    let width = painter
        .layout(text.to_owned(), font.clone(), theme::PRIMARY, f32::INFINITY)
        .rect
        .width();
    let plate = Rect::from_center_size(
        center,
        Vec2::new(
            width + 2.0 * LABEL_PADDING,
            LABEL_FONT_SIZE + 2.0 * LABEL_PADDING,
        ),
    );
    painter.rect_filled(plate, 0.0, theme::FEATURE_BG);
    painter.text(center, Align2::CENTER_CENTER, text, font, theme::PRIMARY);
}

/// Convert a viewBox vertex ring to screen points.
fn screen_points(content: &Rect, ring: &[Pt]) -> Vec<Pos2> {
    ring.iter()
        .map(|v| viewbox_to_screen(*content, *v))
        .collect()
}

#[cfg(test)]
mod tests;
