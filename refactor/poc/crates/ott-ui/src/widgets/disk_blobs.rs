//! T33: Disk Voronoi blob chart — v1 `disk/usageblob/usageBlobChart.tsx` +
//! the `diskDisplay.tsx` chart half: filled polygon cells (used `#FFFFFF` /
//! free `rgb(50,50,50)`, river untouched), `#4D4D4D` border chains, and the
//! hover white border + centroid label. The chart renders only when the
//! panel is ≥400px tall (v1 `chartWidth = min(pixelSize.height, 400)` gate)
//! and shares one hover state with the T29 partition list.

use std::collections::BTreeMap;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::voronoi::{
    build_adjacency, clip_to_disk, filter_min_proportional_sites, generate_sites, lloyd_relaxation,
    mark_used_cells, optimizing_assign, v1_disk_site_config, Bbox, BorderPath, ClusterRequest,
    ClusteredCell, DiskAnalyzer, Prng, Pt, RIVER, V1_OPTIMIZER_RUNS, V1_RELAXATION_ITERATIONS,
    V1_VISIBLE_RADIUS,
};
use ott_core::PartitionInfo;

use crate::theme;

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
/// v1 hover label: 16px bold Exo on an 8px-padded `#333333` plate.
const LABEL_FONT_SIZE: f32 = 16.0;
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

/// v1 `chartWidth >= 400` gate: the chart renders only on ≥400px-tall panels.
pub fn chart_visible(rect: Rect) -> bool {
    rect.height() >= VIEWBOX
}

/// v1 chart div: `[panel.min.x, +min(panel.height, 400)]` × full panel height.
pub fn chart_rect(rect: Rect) -> Rect {
    Rect::from_min_size(
        rect.min,
        Vec2::new(VIEWBOX.min(rect.height()), rect.height()),
    )
}

/// v1 `vertical-divider`: 1px `#444` after the chart's 20px right margin.
pub fn divider_rect(rect: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(chart_rect(rect).max.x + MARGIN, rect.min.y),
        Vec2::new(1.0, rect.height()),
    )
}

/// v1 list wrapper: the remainder after the divider + 20px left margin.
pub fn list_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(divider_rect(rect).max.x + MARGIN, rect.min.y),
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

/// T33: v1 `DiskDisplay` composite — blob chart (only on ≥400px-tall panels)
/// plus the 1px `#444` divider and the T29 list, sharing one hover state.
pub fn paint_display(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut DiskBlobsState,
    partitions: &[PartitionInfo],
    hovered: &mut Option<String>,
) {
    if !chart_visible(rect) {
        paint_list(ui, rect, partitions, hovered);
        return;
    }
    state.ensure_chart(partitions);
    let Some(clustered) = state.chart() else {
        paint_list(ui, rect, partitions, hovered);
        return;
    };
    let chart_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("disk_blobs_panel"),
        egui::UiBuilder::new().max_rect(chart_rect(rect)),
    );
    paint_chart(&chart_ui, clustered, hovered);
    let divider = divider_rect(rect);
    ui.painter().vline(
        divider.center().x,
        divider.y_range(),
        Stroke::new(1.0, theme::SECONDARY),
    );
    paint_list(ui, list_rect(rect), partitions, hovered);
}

/// The T29 partition list as its own top-level child ui (scroll + hover).
fn paint_list(
    ui: &mut egui::Ui,
    rect: Rect,
    partitions: &[PartitionInfo],
    hovered: &mut Option<String>,
) {
    let mut child = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("disk_panel"),
        egui::UiBuilder::new().max_rect(rect),
    );
    crate::widgets::disk::paint(&mut child, partitions, hovered);
}

/// Pointer hover over the chart region (v1 cell `onMouseEnter`).
fn hover_from_pointer(ui: &egui::Ui, data: &Clustered, content: &Rect) -> Option<String> {
    let resp = ui.interact(
        ui.max_rect(),
        egui::Id::unique("disk_blob_chart"),
        Sense::hover(),
    );
    let pos = resp.hover_pos()?;
    hover_disk_at(&data.cells, screen_to_viewbox(*content, pos))
}

/// Paint cells → borders → hover border + centroid label into the chart ui.
pub fn paint_chart(ui: &egui::Ui, data: &Clustered, hovered: &mut Option<String>) {
    let chart = ui.max_rect();
    let content = content_rect(chart);
    *hovered = hover_from_pointer(ui, data, &content);
    let painter = ui.painter_at(chart);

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
        painter.add(PathShape::convex_polygon(pts, fill, CELL_STROKE));
    }
    for (disk, paths) in &data.borders {
        let stroke = if hovered.as_deref() == Some(disk.as_str()) {
            HOVER_BORDER_STROKE
        } else {
            BORDER_STROKE
        };
        for path in paths {
            painter.add(egui::epaint::Shape::line(
                screen_points(&content, &path.vertices),
                stroke,
            ));
        }
    }
    if let Some(disk) = hovered {
        paint_hover_label(&painter, &content, data, disk);
    }
}

/// v1 hover label: `#333333` plate + bold white 16px text at the centroid.
fn paint_hover_label(painter: &egui::Painter, content: &Rect, data: &Clustered, disk: &str) {
    let Some(center) = data.centroids.get(disk) else {
        return;
    };
    let center = viewbox_to_screen(*content, *center);
    let font = theme::exo_bold(LABEL_FONT_SIZE);
    let width = painter
        .layout(disk.to_owned(), font.clone(), theme::PRIMARY, f32::INFINITY)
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
    painter.text(center, Align2::CENTER_CENTER, disk, font, theme::PRIMARY);
}

/// Convert a viewBox vertex ring to screen points.
fn screen_points(content: &Rect, ring: &[Pt]) -> Vec<Pos2> {
    ring.iter()
        .map(|v| viewbox_to_screen(*content, *v))
        .collect()
}

#[cfg(test)]
mod tests {
    use ott_core::voronoi::{Cell, Site};

    use super::*;

    /// v1 split at the 1800×1600 disk rect (850px tall): chart left, 20px
    /// margins + 1px divider, list right; viewBox centered in the chart div.
    /// The 1440×900 rect (150px tall) fails the ≥400px gate.
    #[test]
    fn chart_gate_and_split_rects() {
        let tall = Rect::from_min_max(Pos2::new(25.0, 725.0), Pos2::new(1075.0, 1575.0));
        assert!(chart_visible(tall));
        assert_eq!(
            chart_rect(tall),
            Rect::from_min_max(Pos2::new(25.0, 725.0), Pos2::new(425.0, 1575.0))
        );
        assert_eq!(
            divider_rect(tall),
            Rect::from_min_max(Pos2::new(445.0, 725.0), Pos2::new(446.0, 1575.0))
        );
        assert_eq!(
            list_rect(tall),
            Rect::from_min_max(Pos2::new(466.0, 725.0), Pos2::new(1075.0, 1575.0))
        );
        assert_eq!(
            content_rect(chart_rect(tall)),
            Rect::from_min_max(Pos2::new(25.0, 950.0), Pos2::new(425.0, 1350.0))
        );
        let short = Rect::from_min_max(Pos2::new(45.0, 725.0), Pos2::new(1095.0, 875.0));
        assert!(!chart_visible(short));
    }

    /// ViewBox↔screen round-trip and polygon hover over a synthetic
    /// two-disk quadrant split; river cells never hover.
    #[test]
    fn viewbox_mapping_and_hover() {
        let content = Rect::from_min_size(Pos2::new(100.0, 200.0), Vec2::splat(VIEWBOX));
        assert_eq!(
            viewbox_to_screen(content, Pt::new(200.0, 200.0)),
            Pos2::new(300.0, 400.0)
        );
        assert_eq!(
            screen_to_viewbox(content, Pos2::new(300.0, 400.0)),
            Pt::new(200.0, 200.0)
        );

        let cell = |id: &str, x0: f64, y0: f64, x1: f64, y1: f64| ClusteredCell {
            cell: Cell {
                site: Site {
                    id: 0,
                    x: 0.0,
                    y: 0.0,
                },
                polygon: vec![
                    Pt::new(x0, y0),
                    Pt::new(x1, y0),
                    Pt::new(x1, y1),
                    Pt::new(x0, y1),
                ],
            },
            disk_id: id.to_owned(),
            is_used: false,
        };
        let cells = vec![
            cell("a", 0.0, 0.0, 200.0, 400.0),
            cell("b", 200.0, 0.0, 400.0, 200.0),
            cell(RIVER, 200.0, 200.0, 400.0, 400.0),
        ];
        assert_eq!(
            hover_disk_at(&cells, Pt::new(100.0, 300.0)).as_deref(),
            Some("a")
        );
        assert_eq!(
            hover_disk_at(&cells, Pt::new(300.0, 100.0)).as_deref(),
            Some("b")
        );
        assert_eq!(hover_disk_at(&cells, Pt::new(300.0, 300.0)), None);
        assert_eq!(hover_disk_at(&cells, Pt::new(500.0, 500.0)), None);
    }

    /// Full v1 pipeline over the mock table: both disks + river present,
    /// ~93.9% of sdb2 cells used, borders/centroids traced, reruns identical.
    #[test]
    fn build_cluster_pipeline_deterministic() {
        let partitions = ott_core::mock_provider::mock_disk_partitions();
        let first = build_cluster(&partitions);
        assert_eq!(first, build_cluster(&partitions));
        assert!(!first.cells.is_empty());
        for disk in ["sdb2", "nvme0n1p6"] {
            let mine: Vec<&ClusteredCell> =
                first.cells.iter().filter(|c| c.disk_id == disk).collect();
            assert!(!mine.is_empty(), "{disk} lost all cells");
            assert!(
                first.centroids.contains_key(disk),
                "{disk} missing centroid"
            );
            assert!(first.borders.contains_key(disk), "{disk} missing borders");
        }
        assert!(
            first.cells.iter().any(|c| c.disk_id == RIVER),
            "borders must erode to river"
        );
        let sdb2: Vec<&ClusteredCell> =
            first.cells.iter().filter(|c| c.disk_id == "sdb2").collect();
        let used = sdb2.iter().filter(|c| c.is_used).count();
        let pct = f64::from(
            partitions
                .iter()
                .find(|p| p.label == "sdb2")
                .map_or(0.0, |p| p.usage_percent),
        );
        let expected = (sdb2.len() as f64 * pct / 100.0).floor() as usize;
        assert_eq!(used, expected, "sdb2 used cells must match 93.9% floor");
    }
}
