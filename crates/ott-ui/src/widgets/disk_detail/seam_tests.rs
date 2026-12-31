//! Q5 merged-frame pins: the selected Space Map tile's side walls and the
//! Selected Partition Inspector's perimeter ride ONE stroke grammar — 1.0 px
//! `theme::GUIDE_PRIMARY` (the A1 mock's card perimeter), pixel-snapped — so
//! the tab-merged surface reads as one continuous frame. The box's right
//! wall snaps one pixel inside the rect: a stroke centered on `rect.max.x`
//! falls outside the scroll clip and vanishes (the Q5 cull). Shape-level
//! witnesses over headless paint frames (the `FullOutput::shapes` stream —
//! the sysinfo hero test's probe grammar).

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use ott_core::{
    mock_partition_usage, DiskInventoryProvider as _, MockDiskInventory, MockSmartBackend,
    PhysicalDisk, SmartBackend as _,
};

use crate::theme;

use super::{inspector, partitions, spacemap, DiskDetailUiState, DiskDetailView};

/// One painted line: the segment's two points + ink + width.
type Line = ([Pos2; 2], Color32, f32);

/// The mock disk by name.
fn disk(name: &str) -> PhysicalDisk {
    MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == name)
        .expect("mock disk")
}

/// The mock SMART snapshot by name.
fn smart(name: &str) -> ott_core::SmartSnapshot {
    MockSmartBackend::standard()
        .smart_for(name)
        .expect("mock smart snapshot")
}

/// One headless paint frame: run `paint` into the root ui and hand back the
/// shape stream (the paint closures only paint — no clicks ride these pins).
fn pass(rect: Rect, paint: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        paint,
    );
    output.textures_delta.clear();
    output
}

/// The frame's `LineSegment` strokes (the walls + rules; the hatch marks
/// ride `Path`s, the tile/card chrome rides `Rect`s, the chip a `Rect`).
fn lines(output: &egui::FullOutput) -> Vec<Line> {
    output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::epaint::Shape::LineSegment { points, stroke } => {
                Some((*points, stroke.color, stroke.width))
            }
            _ => None,
        })
        .collect()
}

/// Whether a line is vertical (constant x).
fn vertical(line: &Line) -> bool {
    (line.0[0].x - line.0[1].x).abs() < 0.01
}

/// The vertical lines at one x.
fn verticals_at(lines: &[Line], x: f32) -> Vec<&Line> {
    lines
        .iter()
        .filter(|l| vertical(l) && (l.0[0].x - x).abs() < 0.01)
        .collect()
}

/// The horizontal lines at one y.
fn horizontals_at(lines: &[Line], y: f32) -> Vec<&Line> {
    lines
        .iter()
        .filter(|l| (l.0[0].y - l.0[1].y).abs() < 0.01 && (l.0[0].y - y).abs() < 0.01)
        .collect()
}

/// Q5 pin 1: the inspector card's perimeter — both side walls, top rule and
/// bottom rule — rides one 1.0 px `GUIDE_PRIMARY` ink (the A1 mock's card
/// perimeter = the selected tile's wall color), and the right wall snaps one
/// pixel inside `rect.max.x`: a stroke centered on the rect edge falls
/// outside the scroll clip and the box reads open on the right (the Q5
/// mismatch).
#[test]
fn the_inspector_perimeter_rides_one_ink_and_snaps_inside() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let model = inspector::inspector_model(&d, &u, None, None).expect("default model");
    let rect = Rect::from_min_size(
        Pos2::new(20.0, 0.0),
        Vec2::new(1180.0, inspector::INSPECTOR_H),
    );
    let output = pass(rect, |ui| {
        inspector::paint_inspector(ui, rect, &model, None);
    });
    let ls = lines(&output);
    // The two side walls: one at the card's left edge, one a pixel inside the
    // right edge — never at `rect.max.x` itself (the culled position).
    let left = verticals_at(&ls, rect.min.x);
    let right = verticals_at(&ls, rect.max.x - 1.0);
    assert_eq!(left.len(), 1, "the left wall rides the card edge");
    assert_eq!(right.len(), 1, "the right wall snaps one pixel inside");
    assert!(
        verticals_at(&ls, rect.max.x).is_empty(),
        "no wall rides the clipped rect edge"
    );
    // The top + bottom rules complete the perimeter (the KV rows' inner
    // rules + the column divider never ride the card's edge rows).
    let top = horizontals_at(&ls, rect.min.y);
    let bottom = horizontals_at(&ls, rect.max.y);
    assert_eq!(top.len(), 1, "the top rule");
    assert_eq!(bottom.len(), 1, "the bottom rule");
    // One ink for the whole merged frame: every perimeter stroke rides
    // 1.0 px GUIDE_PRIMARY — the walls and the box share the exact stroke.
    let perimeter: Vec<&Line> = left
        .into_iter()
        .chain(right)
        .chain(top)
        .chain(bottom)
        .collect();
    for l in perimeter {
        assert_eq!(
            l.1,
            theme::GUIDE_PRIMARY,
            "the perimeter rides GUIDE_PRIMARY"
        );
        assert_eq!(l.2, 1.0, "1 px perimeter");
    }
}

/// Q5 pin 2: the selected tile's side walls are the band's only line
/// strokes, they ride the inspector perimeter's ink (1.0 px
/// `GUIDE_PRIMARY`), and they snap to the fill's edge columns — left at
/// `body.min.x` (the fill's first column), right one pixel inside
/// `body.max.x` (the fill's last column, the perimeter's right-wall rule) —
/// so the merged tab + box frame reads as one continuous surface.
#[test]
fn the_selected_tile_walls_ride_the_same_ink_on_the_fill_edges() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let s = smart("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, partitions::MAP_BAND_H));
    let mut state = DiskDetailUiState::default();
    let mut body = None;
    let output = pass(rect, |ui| {
        body = spacemap::paint_space_map(ui, rect, &view, &mut state);
    });
    let body = body.expect("a selected tile");
    let ls = lines(&output);
    assert_eq!(ls.len(), 2, "the two side walls");
    for l in &ls {
        assert!(vertical(l), "vertical walls");
        assert_eq!(l.1, theme::GUIDE_PRIMARY, "the walls ride GUIDE_PRIMARY");
        assert_eq!(l.2, 1.0, "1 px walls");
    }
    let xs: Vec<f32> = ls.iter().map(|l| l.0[0].x).collect();
    assert!(
        xs.iter().any(|x| (*x - body.min.x).abs() < 0.01),
        "the left wall rides the fill's first column"
    );
    assert!(
        xs.iter().any(|x| (*x - (body.max.x - 1.0)).abs() < 0.01),
        "the right wall rides the fill's last column"
    );
}

/// Q5 pin 3: the A1 seam — the card's top rule splits around the merged
/// tile, each segment reaching the tile's wall column (the left ends at
/// `span.min.x + 1`, covering the left wall's column; the right starts at
/// `span.max.x - 1`, the right wall's column — the mock masks the rule
/// strictly between the walls), the gap between them reading as one
/// surface; with no selection the rule runs the full width.
#[test]
fn the_top_rule_masks_under_the_merged_tile_span() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let model = inspector::inspector_model(&d, &u, None, None).expect("default model");
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, inspector::INSPECTOR_H));
    let span = Rect::from_min_size(Pos2::new(500.0, -17.0), Vec2::new(140.0, 17.0));
    let output = pass(rect, |ui| {
        inspector::paint_inspector(ui, rect, &model, Some(span));
    });
    let ls = lines(&output);
    let top = horizontals_at(&ls, rect.min.y);
    assert_eq!(top.len(), 2, "the top rule splits around the tile");
    let mut xs: Vec<f32> = top.iter().flat_map(|l| [l.0[0].x, l.0[1].x]).collect();
    xs.sort_by(f32::total_cmp);
    assert!(
        (xs[1] - (span.min.x + 1.0)).abs() < 0.01,
        "the left segment reaches the left wall column"
    );
    assert!(
        (xs[2] - (span.max.x - 1.0)).abs() < 0.01,
        "the right segment starts at the right wall column"
    );
    for l in &top {
        assert_eq!(l.1, theme::GUIDE_PRIMARY, "the rule rides GUIDE_PRIMARY");
    }
    // No selection: the top rule runs the full width in the same ink.
    let output = pass(rect, |ui| {
        inspector::paint_inspector(ui, rect, &model, None);
    });
    let ls = lines(&output);
    let top = horizontals_at(&ls, rect.min.y);
    assert_eq!(top.len(), 1, "one full-width top rule");
    assert_eq!(
        top[0].1,
        theme::GUIDE_PRIMARY,
        "the rule rides GUIDE_PRIMARY"
    );
}
