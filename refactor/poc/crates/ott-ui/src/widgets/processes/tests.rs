use super::*;

const MIB: u64 = 1024 * 1024;

fn group(name: &str, cpu: f32, mem_mib: u64) -> ProcessGroup {
    ProcessGroup {
        name: name.to_owned(),
        cpu,
        mem: mem_mib * MIB,
        processes: Vec::new(),
    }
}

fn names(rows: &[ProcessGroup]) -> Vec<&str> {
    rows.iter().map(|g| g.name.as_str()).collect()
}

/// v1 `sortEntries`: CPU desc by default, MEM desc on toggle.
#[test]
fn sorted_rows_cpu_desc_default_and_mem_desc_on_toggle() {
    let groups = vec![
        group("chrome", 28.5, 1031),
        group("cargo", 88.0, 320),
        group("node", 15.5, 275),
    ];
    assert_eq!(ProcessSort::default(), ProcessSort::Cpu);
    assert_eq!(
        names(&sorted_rows(&groups, ProcessSort::Cpu)),
        ["cargo", "chrome", "node"]
    );
    assert_eq!(
        names(&sorted_rows(&groups, ProcessSort::Mem)),
        ["chrome", "cargo", "node"]
    );
}

/// v1 SCSS paddings: 85px right-aligned columns, 35px row pitch below the
/// legend rule, name left of the CPU column.
#[test]
fn geometry_columns_right_aligned_at_35px_pitch() {
    let rect = Rect::from_min_size(Pos2::new(1145.0, 375.0), Vec2::new(250.0, 150.0));
    let geo = geometry(rect);
    assert_eq!(geo.list.min.y, rect.min.y + LEGEND_HEIGHT);
    assert_eq!(
        geo.value_right,
        rect.max.x - SIDE_BORDER - CONTAINER_PAD_X - ENTRY_PAD_X
    );

    let mem = value_cell(&geo, 0, true);
    assert_eq!(mem.width(), VALUE_COL_WIDTH);
    assert_eq!(mem.max.x, geo.value_right);
    let cpu = value_cell(&geo, 0, false);
    assert_eq!(cpu.max.x, mem.min.x);
    assert!(geo.name_x < cpu.min.x);

    assert_eq!(
        value_cell(&geo, 1, false).min.y - value_cell(&geo, 0, false).min.y,
        ROW_HEIGHT
    );
    assert_eq!(ROW_HEIGHT, 35.0);
}

/// v1 entry.tsx tint: white alpha `pct·12/255` over BG (hover first).
#[test]
fn tint_layers_hover_then_usage_and_clamps() {
    assert_eq!(cell_tint(0.0, false), theme::BG);
    assert_eq!(cell_tint(1.0, false), over(theme::BG, TINT_CEIL));
    assert_eq!(cell_tint(5.0, false), cell_tint(1.0, false));
    assert_eq!(
        cell_tint(1.0, true),
        over(over(theme::BG, HOVER_ALPHA), TINT_CEIL)
    );
    // cargo's 88%: a few grey steps above the `#242424` background.
    let cargo = cell_tint(0.88, false);
    assert!((40..=50).contains(&cargo.r()), "cargo tint got {cargo:?}");
    // The tint ceiling stays far below the `#444444` separators.
    assert!(cargo.r() < SEPARATOR.r());
}

/// F6: the row tint consumes the normalized (%-of-total) scale — a
/// process at 233% of one core on an 8-core host carries a 0.29125
/// share whose tint stays strictly below the saturation its raw
/// per-core reading (2.33, clamped to 1.0) would have produced.
#[test]
fn tint_uses_the_normalized_total_capacity_scale() {
    let share = ott_core::normalize_process_cpu(233.0, 8) / 100.0;
    assert!((share - 0.29125).abs() < 1e-6, "8-core share: {share}");
    let tint = cell_tint(share, false);
    assert!(tint.r() > theme::BG.r(), "tint must lift above the BG");
    assert!(
        tint.r() < cell_tint(1.0, false).r(),
        "normalized tint must stay below the saturated ceiling"
    );
    // The raw per-core reading saturates the clamp — the old behavior.
    assert_eq!(cell_tint(233.0 / 100.0, false), cell_tint(1.0, false));
}

/// O2: the virtualization window covers exactly the rows intersecting
/// the viewport — floor/ceil include partial edge rows, scrolled content
/// shifts the window, and everything clamps to the row count.
#[test]
fn visible_row_window_covers_viewport_and_clamps() {
    let clip = Rect::from_min_max(Pos2::new(0.0, 27.0), Pos2::new(250.0, 500.0));
    // At scroll 0 the content origin sits at the list top: the 473px
    // viewport shows rows 0..ceil(473/35) = 0..14.
    assert_eq!(visible_row_window(clip, Pos2::new(0.0, 27.0), 490), 0..14);
    // Scrolled 100px: the origin moves up, the window shifts down.
    assert_eq!(visible_row_window(clip, Pos2::new(0.0, -73.0), 490), 2..17);
    // Scrolled to the very bottom: clamped to the last rows.
    assert_eq!(
        visible_row_window(clip, Pos2::new(0.0, -16_650.0), 490),
        476..490
    );
    // Empty list: empty window.
    assert_eq!(visible_row_window(clip, Pos2::ZERO, 0), 0..0);
    // Degenerate (inverted) clip: empty window via the clamp, no panic.
    let inverted = Rect::from_min_max(Pos2::new(0.0, 500.0), Pos2::new(250.0, 27.0));
    assert_eq!(visible_row_window(inverted, Pos2::ZERO, 490), 14..14);
}

/// O2: only viewport-visible rows are painted. 490 synthetic rows in a
/// 250×500 widget: the unvirtualized painter emitted 3 Text shapes per
/// row (1470+); virtualization emits ~3 per visible row (the 473px
/// viewport below the legend shows ceil(473/35) = 14 rows) plus the
/// 3-shape legend chrome.
#[test]
fn only_visible_rows_are_painted() {
    let groups: Vec<ProcessGroup> = (0..490)
        .map(|i| group(&format!("proc-{i:03}"), i as f32, 100))
        .collect();
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(250.0, 500.0));
    let input = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("processes_virtualization_test"),
            egui::UiBuilder::new().max_rect(rect),
        );
        paint(&mut child, &groups, 100 * MIB, &mut ProcessSort::default());
    });
    let texts = output
        .shapes
        .iter()
        .filter(|cs| matches!(cs.shape, egui::Shape::Text(_)))
        .count();
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();
    assert!(
        (39..=60).contains(&texts),
        "expected only the ~14 visible rows' text, got {texts} shapes"
    );
}
