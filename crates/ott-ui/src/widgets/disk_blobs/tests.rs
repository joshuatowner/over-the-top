//! Disk blob chart unit tests (split out of `disk_blobs.rs` to keep the
//! source under the T24 500-line file-size gate — same pattern as
//! [`crate::widgets::settings`]).

use ott_core::voronoi::{Cell, Site};

use super::*;

/// DF1: minimal row fixture for the chart→row hover-key resolution.
fn part(label: &str, mount: &str) -> PartitionInfo {
    PartitionInfo {
        label: label.to_owned(),
        mount_point: mount.to_owned(),
        fs_type: "ext4".to_owned(),
        capacity: 100,
        usage: 0,
        usage_percent: 0.0,
        inodes_pct: None,
    }
}

/// Synthetic clustered cell over a viewBox quadrant (shared test fixture).
fn cell(id: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> ClusteredCell {
    ClusteredCell {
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
    }
}

/// V4 split: an 850px band caps the chart at 360px (chart left, 20px
/// margins + 1px divider, list right); the 1440×900 C4 3-cell band
/// (150px) still renders the circular clip under the title bar; anything
/// under the 140px floor stays list-only. T4: the whole composite (chart,
/// divider, list) starts on the shared title-bar gap.
#[test]
fn chart_gate_and_split_rects() {
    let tall = Rect::from_min_max(Pos2::new(25.0, 725.0), Pos2::new(1075.0, 1575.0));
    assert!(chart_visible(tall));
    let gap = framing::TITLE_CONTENT_GAP;
    assert_eq!(chart_rect(tall).min.y, tall.min.y + gap);
    assert_eq!(divider_rect(tall).min.y, tall.min.y + gap);
    assert_eq!(list_rect(tall).min.y, tall.min.y + gap);
    assert_eq!(
        chart_rect(tall),
        Rect::from_min_max(Pos2::new(25.0, 741.0), Pos2::new(385.0, 1575.0))
    );
    assert_eq!(
        divider_rect(tall),
        Rect::from_min_max(Pos2::new(405.0, 741.0), Pos2::new(406.0, 1575.0))
    );
    assert_eq!(
        list_rect(tall),
        Rect::from_min_max(Pos2::new(426.0, 741.0), Pos2::new(1075.0, 1575.0))
    );
    assert_eq!(
        content_rect(chart_rect(tall)),
        Rect::from_min_max(Pos2::new(25.0, 978.0), Pos2::new(385.0, 1338.0))
    );
    let band = Rect::from_min_max(Pos2::new(45.0, 725.0), Pos2::new(1395.0, 875.0));
    assert!(chart_visible(band));
    assert_eq!(
        chart_rect(band),
        Rect::from_min_max(Pos2::new(45.0, 741.0), Pos2::new(195.0, 875.0))
    );
    // The 150px C4 band keeps the chart under the title gap (134px square).
    assert_eq!(
        content_rect(chart_rect(band)),
        Rect::from_min_size(Pos2::new(53.0, 741.0), Vec2::splat(134.0))
    );
    let short = Rect::from_min_max(Pos2::new(45.0, 725.0), Pos2::new(1095.0, 825.0));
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

/// Q5: hovering a disk cell reports the pointing-hand cursor; the
/// river (never hoverable) keeps the default cursor. Synthetic
/// quadrant split over a 400px chart (viewBox 1:1).
#[test]
fn blob_hover_reports_pointing_hand_over_disks_only() {
    use crate::widgets::testutil::cursor_icon_at;

    let data = Clustered {
        cells: vec![
            cell("a", 0.0, 0.0, 200.0, 400.0),
            cell(RIVER, 200.0, 200.0, 400.0, 400.0),
        ],
        borders: BTreeMap::new(),
        centroids: BTreeMap::new(),
    };
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(VIEWBOX));

    // Over disk "a": pointing hand, shared hover state set — DF1 resolves
    // the chart disk to its first row's unique `(label, mount_point)` key.
    let rows = [part("a", "/mnt/a")];
    let mut hovered = None;
    assert_eq!(
        cursor_icon_at(rect, Pos2::new(100.0, 200.0), |ui| {
            paint_chart(ui, &data, &rows, &mut hovered);
        }),
        egui::CursorIcon::PointingHand
    );
    assert_eq!(hovered, Some(("a".to_owned(), "/mnt/a".to_owned())));

    // Over the river: never hoverable — default cursor, no hover.
    let mut hovered = None;
    assert_eq!(
        cursor_icon_at(rect, Pos2::new(300.0, 300.0), |ui| {
            paint_chart(ui, &data, &rows, &mut hovered);
        }),
        egui::CursorIcon::Default
    );
    assert_eq!(hovered, None);
}

/// DD5: a blob click is the deep-dive trigger — clicking a disk cell
/// returns its disk id; the river (never a hover or click target) stays
/// inert. Same synthetic quadrant split as the hover probe.
#[test]
fn blob_click_returns_the_disk_id_only_over_disks() {
    use crate::widgets::testutil::click_at;

    let data = Clustered {
        cells: vec![
            cell("a", 0.0, 0.0, 200.0, 400.0),
            cell(RIVER, 200.0, 200.0, 400.0, 400.0),
        ],
        borders: BTreeMap::new(),
        centroids: BTreeMap::new(),
    };
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(VIEWBOX));

    // Over disk "a": the click reports the disk id (clicks stay keyed by
    // the label — DF1 only rekeys the hover state).
    let mut hovered = None;
    let mut clicked = None;
    click_at(rect, Pos2::new(100.0, 200.0), |ui| {
        clicked = paint_chart(ui, &data, &[], &mut hovered);
    });
    assert_eq!(clicked.as_deref(), Some("a"));

    // Over the river: never a click target — no trigger.
    let mut clicked = Some("stale".to_owned());
    click_at(rect, Pos2::new(300.0, 300.0), |ui| {
        clicked = paint_chart(ui, &data, &[], &mut hovered);
    });
    assert_eq!(clicked, None);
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
        let mine: Vec<&ClusteredCell> = first.cells.iter().filter(|c| c.disk_id == disk).collect();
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
    let sdb2: Vec<&ClusteredCell> = first.cells.iter().filter(|c| c.disk_id == "sdb2").collect();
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
