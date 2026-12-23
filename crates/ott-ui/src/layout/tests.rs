use super::*;

fn rect_at(layout: &Layout, panel: Panel) -> egui::Rect {
    layout
        .rect(panel)
        .unwrap_or_else(|| panic!("{panel:?} missing from layout"))
}

/// Exact §4.2/§4.3 pixel-rect assertions (±0px).
fn assert_rect(rect: egui::Rect, x0: f32, y0: f32, x1: f32, y1: f32) {
    assert_eq!(
        rect,
        egui::Rect::from_two_pos(egui::pos2(x0, y0), egui::pos2(x1, y1)),
        "expected ({x0},{y0})–({x1},{y1}), got {rect:?}"
    );
}

#[test]
fn lattice_math_matches_v1_point_to_pixel() {
    assert_eq!(num_points(1800.0), 36);
    assert_eq!(total_cells(1800.0), 35);
    assert_eq!(lattice_margin(1800.0), 0.0);
    // 1440 centers with a 20px X margin.
    assert_eq!(num_points(1440.0), 28);
    assert_eq!(total_cells(1440.0), 27);
    assert_eq!(lattice_margin(1440.0), 20.0);
    assert_eq!(point_to_pixel(0.0, 20.0), 45.0);
    assert_eq!(point_to_pixel(7.0, 20.0), 395.0);
    // Sub-lattice viewports host no points.
    assert_eq!(num_points(49.0), 0);
    assert_eq!(total_cells(49.0), 0);
}

#[test]
fn standard_1800x1000_exact_budget() {
    let layout = Layout::compute(egui::vec2(1800.0, 1000.0));
    assert_eq!(layout.mode, LayoutMode::Standard);
    assert_eq!(layout.grid_cells, (35, 19));
    assert_eq!(layout.rects.len(), 6);
    // R5 C4: CPU (0,0)–(6,6) cells; Memory (7,0)–(28,6) in the center column.
    assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
    assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1425.0, 325.0);
}

#[test]
fn standard_1440x900_exact_budget() {
    let layout = Layout::compute(egui::vec2(1440.0, 900.0));
    assert_eq!(layout.mode, LayoutMode::Standard);
    assert_eq!(layout.grid_cells, (27, 17));
    assert_eq!(layout.rects.len(), 6);
    // marginX = ((1440-50) % 50)/2 = 20 shifts the CPU right by 20px.
    assert_rect(rect_at(&layout, Panel::Cpu), 45.0, 25.0, 345.0, 325.0);
    assert_rect(rect_at(&layout, Panel::Memory), 395.0, 25.0, 1045.0, 325.0);
}

#[test]
fn standard_tall_1800x1600_c4_topology() {
    let layout = Layout::compute(egui::vec2(1800.0, 1600.0));
    assert_eq!(layout.mode, LayoutMode::Standard);
    assert_eq!(layout.grid_cells, (35, 31));
    assert_eq!(layout.rects.len(), 6);
    // Left column: dial + capped probe column (spare lattice stays empty).
    assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
    assert_rect(rect_at(&layout, Panel::PingWeb), 25.0, 375.0, 325.0, 775.0);
    // Center: memory over a tall dotflow band (15 rows above the 8-cell disk).
    assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1425.0, 325.0);
    assert_rect(
        rect_at(&layout, Panel::Network),
        375.0,
        375.0,
        1425.0,
        1125.0,
    );
    // Right ledger full height; disk band pinned to the bottom (V4: the
    // 31-row grid grows the band to 8 cells / 400px for the Voronoi chart).
    assert_rect(
        rect_at(&layout, Panel::Processes),
        1475.0,
        25.0,
        1775.0,
        1125.0,
    );
    assert_rect(rect_at(&layout, Panel::Disk), 25.0, 1175.0, 1775.0, 1575.0);
}

#[test]
fn standard_1024x768_centers_lattice() {
    let layout = Layout::compute(egui::vec2(1024.0, 768.0));
    assert_eq!(layout.mode, LayoutMode::Standard);
    assert_eq!(layout.grid_cells, (19, 14));
    // marginX = 12, marginY = 9.
    assert_rect(rect_at(&layout, Panel::Cpu), 37.0, 34.0, 337.0, 334.0);
    assert_rect(rect_at(&layout, Panel::Memory), 387.0, 34.0, 987.0, 334.0);
}

#[test]
fn ultrawide_2400x600_exact_budget() {
    let layout = Layout::compute(egui::vec2(2400.0, 600.0));
    assert_eq!(layout.mode, LayoutMode::UltraWide);
    assert_eq!(layout.grid_cells, (47, 11));
    assert_eq!(layout.rects.len(), 5);
    // SPEC §4.3: CPU full height 11×11 cells; Memory 17×11 cells.
    assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 575.0, 575.0);
    assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 575.0);
}

/// R5 C4 topology at 1800×1000: 3 columns over the full-width disk band
/// (V4: the 19-row grid grows the band to 5 cells / 250px).
#[test]
fn standard_1800x1000_places_all_widgets() {
    let layout = Layout::compute(egui::vec2(1800.0, 1000.0));
    assert_eq!(layout.rects.len(), 6);
    assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 325.0, 325.0);
    assert_rect(rect_at(&layout, Panel::PingWeb), 25.0, 375.0, 325.0, 675.0);
    assert_rect(rect_at(&layout, Panel::Memory), 375.0, 25.0, 1425.0, 325.0);
    assert_rect(
        rect_at(&layout, Panel::Network),
        375.0,
        375.0,
        1425.0,
        675.0,
    );
    assert_rect(
        rect_at(&layout, Panel::Processes),
        1475.0,
        25.0,
        1775.0,
        675.0,
    );
    assert_rect(rect_at(&layout, Panel::Disk), 25.0, 725.0, 1775.0, 975.0);
}

/// R5 C4 topology at 1440×900 (20px X-lattice centering margin).
#[test]
fn standard_1440x900_places_all_widgets() {
    let layout = Layout::compute(egui::vec2(1440.0, 900.0));
    assert_eq!(layout.rects.len(), 6);
    assert_rect(rect_at(&layout, Panel::Cpu), 45.0, 25.0, 345.0, 325.0);
    assert_rect(rect_at(&layout, Panel::PingWeb), 45.0, 375.0, 345.0, 675.0);
    assert_rect(rect_at(&layout, Panel::Memory), 395.0, 25.0, 1045.0, 325.0);
    assert_rect(
        rect_at(&layout, Panel::Network),
        395.0,
        375.0,
        1045.0,
        675.0,
    );
    assert_rect(
        rect_at(&layout, Panel::Processes),
        1095.0,
        25.0,
        1395.0,
        675.0,
    );
    assert_rect(rect_at(&layout, Panel::Disk), 45.0, 725.0, 1395.0, 875.0);
}

#[test]
fn ultrawide_2400x600_places_row_widgets() {
    let layout = Layout::compute(egui::vec2(2400.0, 600.0));
    assert_eq!(layout.rects.len(), 5);
    assert_rect(rect_at(&layout, Panel::Cpu), 25.0, 25.0, 575.0, 575.0);
    assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 575.0);
    assert_rect(
        rect_at(&layout, Panel::Network),
        1525.0,
        25.0,
        2025.0,
        375.0,
    );
    assert_rect(
        rect_at(&layout, Panel::PingWeb),
        2075.0,
        25.0,
        2375.0,
        375.0,
    );
    assert_rect(
        rect_at(&layout, Panel::Processes),
        1525.0,
        425.0,
        2375.0,
        575.0,
    );
    assert!(layout.rect(Panel::Gpu).is_none());
}

#[test]
fn ultrawide_gpu_toggle_reduces_memory_and_adds_gpu_strip() {
    let layout = Layout::compute_with_options(
        egui::vec2(2400.0, 600.0),
        LayoutOptions {
            gpu_enabled: true,
            ..Default::default()
        },
    );
    assert_eq!(layout.rects.len(), 6);
    assert_rect(rect_at(&layout, Panel::Memory), 625.0, 25.0, 1475.0, 425.0);
    assert_rect(rect_at(&layout, Panel::Gpu), 625.0, 475.0, 1475.0, 575.0);
}

#[test]
fn standard_conditional_hiding_matches_v1_minimums() {
    // 300×700: grid = (5, 13), CPU = 5. Net is hidden below its 14×6
    // minimum, and v1's disk height also collapses to zero.
    let narrow = Layout::compute(egui::vec2(300.0, 700.0));
    assert_eq!(narrow.grid_cells, (5, 13));
    assert_eq!(narrow.rect(Panel::Network), None);
    assert_eq!(narrow.rect(Panel::PingWeb), None);
    assert_rect(
        rect_at(&narrow, Panel::Processes),
        25.0,
        325.0,
        275.0,
        675.0,
    );
    assert_eq!(narrow.rect(Panel::Disk), None);

    // 775×425: grid = (14, 7), CPU = 6. The remaining 0 rows hide net,
    // ping/web, processes, and disk.
    let short = Layout::compute(egui::vec2(775.0, 425.0));
    assert_eq!(short.grid_cells, (14, 7));
    assert_eq!(short.rect(Panel::Network), None);
    assert_eq!(short.rect(Panel::PingWeb), None);
    assert_eq!(short.rect(Panel::Processes), None);
    assert_eq!(short.rect(Panel::Disk), None);

    // 825×725: grid = (15, 13), CPU = 6. The remaining 6 rows make net
    // visible; ping/web is too narrow and processes has no columns left
    // after the 14-cell net + gutter, while disk has no rows left.
    let visible = Layout::compute(egui::vec2(825.0, 725.0));
    assert_eq!(visible.grid_cells, (15, 13));
    assert_rect(rect_at(&visible, Panel::Network), 37.5, 387.5, 737.5, 687.5);
    assert_eq!(visible.rect(Panel::PingWeb), None);
    assert_eq!(visible.rect(Panel::Processes), None);
    assert_eq!(visible.rect(Panel::Disk), None);
}

#[test]
fn expanded_layouts_stay_in_bounds_and_non_overlapping() {
    for size in [
        egui::vec2(1800.0, 1000.0),
        egui::vec2(1440.0, 900.0),
        egui::vec2(1800.0, 1600.0),
        egui::vec2(2400.0, 600.0),
    ] {
        let layout = Layout::compute(size);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        assert!(layout.rects.len() >= 5, "{size:?} lost an expanded widget");

        for (panel, rect) in &layout.rects {
            assert!(rect.is_positive(), "{panel:?} rect not positive");
            assert!(
                screen.contains_rect(*rect),
                "{panel:?} rect {rect:?} escapes {screen:?}"
            );
            assert!(rect.min.x >= 15.0 && rect.min.y >= 15.0);
            assert!(screen.max.x - rect.max.x >= 15.0);
            assert!(screen.max.y - rect.max.y >= 15.0);
        }

        for i in 0..layout.rects.len() {
            for j in (i + 1)..layout.rects.len() {
                let a = layout.rects[i].1;
                let b = layout.rects[j].1;
                let gap_x = (b.min.x - a.max.x).max(a.min.x - b.max.x);
                let gap_y = (b.min.y - a.max.y).max(a.min.y - b.max.y);
                assert!(
                    gap_x.max(gap_y) >= 40.0,
                    "{:?} {:?} and {:?} {:?} overlap or are too close",
                    layout.rects[i].0,
                    a,
                    layout.rects[j].0,
                    b
                );
            }
        }
    }
}

#[test]
fn mode_boundary_is_standard_at_exactly_3_to_1() {
    assert_eq!(
        Layout::compute(egui::vec2(900.0, 300.0)).mode,
        LayoutMode::Standard
    );
    assert_eq!(
        Layout::compute(egui::vec2(900.1, 300.0)).mode,
        LayoutMode::UltraWide
    );
}

#[test]
fn cpu_size_raises_to_thirty_percent_when_needed() {
    // 500×1100: grid = (9, 21) cells → base cpu = min(6, 21, 9) = 6,
    // 6/21 < 0.3 raises to ceil(0.3*21) = 7, which still fits.
    let layout = Layout::compute(egui::vec2(500.0, 1100.0));
    let cpu = rect_at(&layout, Panel::Cpu);
    assert_eq!(cpu.width(), 350.0);
    assert_eq!(cpu.height(), 350.0);

    // 340×1000: grid = (5, 19) → base 5 would raise to 6, but 6 cells
    // do not fit the 340px width, so the un-raised 5-cell dial is kept.
    // Memory is skipped (no room after the CPU gutter); processes and
    // the 1-cell disk strip still fit below it.
    let layout = Layout::compute(egui::vec2(340.0, 1000.0));
    assert_eq!(rect_at(&layout, Panel::Cpu).width(), 250.0);
    assert_eq!(layout.rect(Panel::Memory), None);
    assert!(layout.rect(Panel::Processes).is_some());
    assert!(layout.rect(Panel::Disk).is_some());
}

#[test]
fn gutters_are_50px_and_widgets_stay_in_bounds() {
    for size in [
        egui::vec2(1800.0, 1000.0),
        egui::vec2(1440.0, 900.0),
        egui::vec2(1024.0, 768.0),
        egui::vec2(2400.0, 600.0),
    ] {
        let layout = Layout::compute(size);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        assert!(layout.rects.len() >= 2, "{size:?} lost a widget");

        for (panel, rect) in &layout.rects {
            assert!(rect.is_positive(), "{panel:?} rect not positive");
            assert!(
                screen.contains_rect(*rect),
                "{panel:?} rect {rect:?} escapes {screen:?}"
            );
            // In-bounds contract: ≥15px margin on all sides (SPEC §4.3).
            assert!(
                rect.min.x >= 15.0 && rect.min.y >= 15.0,
                "{panel:?} too close to top-left"
            );
            assert!(
                screen.max.x - rect.max.x >= 15.0 && screen.max.y - rect.max.y >= 15.0,
                "{panel:?} too close to bottom-right"
            );
        }

        // Non-overlap contract: pairwise disjoint with ≥40px separation.
        for i in 0..layout.rects.len() {
            for j in (i + 1)..layout.rects.len() {
                let a = layout.rects[i].1;
                let b = layout.rects[j].1;
                let gap_x = (b.min.x - a.max.x).max(a.min.x - b.max.x);
                let gap_y = (b.min.y - a.max.y).max(a.min.y - b.max.y);
                let separation = gap_x.max(gap_y);
                assert!(
                    separation >= 40.0,
                    "{:?} {:?} and {:?} {:?} only {separation}px apart",
                    layout.rects[i].0,
                    a,
                    layout.rects[j].0,
                    b
                );
            }
        }
    }
}

#[test]
fn degenerate_sizes_do_not_panic() {
    for size in [
        egui::vec2(0.0, 0.0),
        egui::vec2(1.0, 1.0),
        egui::vec2(49.0, 49.0),
        egui::vec2(100.0, 0.0),
        egui::vec2(-5.0, 300.0),
    ] {
        let layout = Layout::compute(size);
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        for (panel, rect) in &layout.rects {
            assert!(
                screen.contains_rect(*rect),
                "{panel:?} rect {rect:?} escapes {screen:?} for size {size:?}"
            );
        }
    }
    assert!(Layout::compute(egui::vec2(0.0, 0.0)).rects.is_empty());
}
