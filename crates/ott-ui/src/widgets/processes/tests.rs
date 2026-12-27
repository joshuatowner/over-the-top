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

/// R4 row grammar: 56/76px right-aligned value columns, the 22px micro-bar
/// slot between the name band and the CPU column, 35px row pitch below the
/// legend rule.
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
    assert_eq!(mem.width(), MEM_COL_WIDTH);
    assert_eq!(mem.max.x, geo.value_right);
    let cpu = value_cell(&geo, 0, false);
    assert_eq!(cpu.width(), CPU_COL_WIDTH);
    assert_eq!(cpu.max.x, mem.min.x);
    assert!(geo.name_x < cpu.min.x);

    assert_eq!(
        value_cell(&geo, 1, false).min.y - value_cell(&geo, 0, false).min.y,
        ROW_HEIGHT
    );
    assert_eq!(ROW_HEIGHT, 35.0);
}

/// R4: the micro-bar slot sits in the air band left of the CPU column,
/// vertically centered in the row, and the name band ends at its left air
/// gap (`row_rects` shares that geometry with the painter).
#[test]
fn bar_slot_sits_in_the_gap_band_left_of_cpu() {
    let geo = geometry(Rect::from_min_size(
        Pos2::new(1145.0, 375.0),
        Vec2::new(250.0, 150.0),
    ));
    let cpu = value_cell(&geo, 0, false);
    let bar = bar_cell(&cpu);
    assert_eq!(bar.width(), BAR_WIDTH);
    assert_eq!(bar.height(), BAR_HEIGHT);
    assert_eq!(bar.max.x, cpu.min.x - BAR_GAP);
    assert_eq!(bar.min.y, cpu.min.y + (ROW_HEIGHT - BAR_HEIGHT) / 2.0);
    assert!(geo.name_x < bar.min.x - NAME_GAP);
    assert_eq!(name_width(&geo), bar.min.x - NAME_GAP - geo.name_x);

    let cells = row_rects(geo.name_x, geo.value_right, geo.list.min.y);
    assert_eq!(cells.name_x, geo.name_x);
    assert_eq!(cells.name_right, bar.min.x - NAME_GAP);
    assert_eq!(cells.bar, bar);
    assert_eq!(cells.cpu, cpu);
}

/// R4/R5: at the real 1440×900 processes panel the C4 ledger column (300px)
/// widens the name band further — every mock name renders unclipped,
/// `rust-analyzer` included (the v1 85px columns clipped `chrome` to `chr…`
/// and R4 only kept an 8-char stem for the longest name).
#[test]
fn name_band_fits_short_names_at_standard_panel() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let font = theme::exo(FONT_SIZE);
    let rect = crate::layout::Layout::compute(egui::Vec2::new(1440.0, 900.0))
        .rect(crate::layout::Panel::Processes)
        .expect("processes rect at 1440x900");
    let geo = geometry(rect);
    let name_w = name_width(&geo);
    assert!(name_w >= 60.0, "name band collapsed to {name_w}px");
    for name in ["chrome", "cargo", "ott-ui", "node", "rust-analyzer"] {
        assert_eq!(
            truncate(&ctx, &font, name, name_w),
            name,
            "{name} clipped at {name_w}px"
        );
    }
}

/// R4 micro-bar fill: proportional to the normalized share, saturating at the
/// track width and never negative / overflowing (a 233%-of-one-core reading
/// clamps like the value-cell tint does).
#[test]
fn bar_fill_is_proportional_and_clamped() {
    let bar = bar_cell(&value_cell(
        &geometry(Rect::from_min_size(Pos2::ZERO, Vec2::new(250.0, 150.0))),
        0,
        false,
    ));
    assert_eq!(bar_fill_width(0.0), 0.0);
    assert!((bar_fill_width(0.88) - 0.88 * BAR_WIDTH).abs() < 1e-6);
    assert_eq!(bar_fill_width(1.0), BAR_WIDTH);
    assert_eq!(bar_fill_width(2.33), BAR_WIDTH);
    assert_eq!(bar_fill_width(-1.0), 0.0);
    let fill = Rect::from_min_size(bar.min, Vec2::new(bar_fill_width(0.5), bar.height()));
    assert!(fill.max.x <= bar.max.x && fill.max.y == bar.max.y);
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

/// V-6/V-7: the dim filler hairlines rule the empty tray below the last
/// row — one per empty row pitch down to the panel bottom — and never
/// appear once the rows fill or overflow it. The disk band (35px legend)
/// rules with the same helper.
#[test]
fn ledger_filler_rules_rule_the_empty_tray() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
    // 5 rows: content bottom 47+5*35=222; fillers at 256.5 and 291.5.
    assert_eq!(
        ledger_filler_rule_ys(rect, LEGEND_HEIGHT, 5),
        vec![256.5, 291.5]
    );
    // A full or overflowing list gets no filler at all.
    assert!(ledger_filler_rule_ys(rect, LEGEND_HEIGHT, 8).is_empty());
    // The 1440×900 disk band: 2 rows in a 250px band leave 4 empty
    // pitches below the list.
    let band = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 250.0));
    assert_eq!(
        ledger_filler_rule_ys(band, crate::widgets::disk::LEGEND_HEIGHT, 2),
        vec![139.5, 174.5, 209.5, 244.5]
    );
}

/// QW8b/N2: the filler is capped — a 5-row list in a tall tray rules at
/// most [`FILLER_MAX_RULES`] slots instead of a phantom row field, and the
/// dim `…` end-cap announces the ledger's end in the first dropped slot.
#[test]
fn filler_is_capped_with_an_end_cap() {
    // 500px tray, legend 47: 12 empty pitches below a 5-row list.
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 500.0));
    let rules = ledger_filler_rule_ys(rect, LEGEND_HEIGHT, 5);
    assert_eq!(
        rules.len(),
        crate::widgets::processes::FILLER_MAX_RULES,
        "the filler stops at the cap, not the tray bottom"
    );
    let cap = ledger_filler_end_cap(rect, LEGEND_HEIGHT, 5).expect("dropped slots announce");
    assert!(
        cap > *rules.last().unwrap() && cap < rect.max.y,
        "the end-cap rides the slot below the capped filler"
    );
    // A list that fills the tray (or the 2-rule case under the cap) gets no
    // end-cap: nothing was dropped.
    assert!(ledger_filler_end_cap(rect, LEGEND_HEIGHT, 8).is_none());
    assert!(ledger_filler_end_cap(
        Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)),
        LEGEND_HEIGHT,
        5
    )
    .is_none());
}

/// QW8b/N1: the scroll-row fade — a fully visible row paints at 1.0, the
/// partial row at the clip edge fades toward zero (its glyphs never slice
/// mid-glyph at the viewport bottom).
#[test]
fn row_fade_fades_only_the_partial_edge_row() {
    // Row 0 fully inside a 500px clip: opaque.
    assert_eq!(row_fade(500.0, 0.0), 1.0);
    // A row starting 482.5px into a 500px clip shows 17.5/35 of its height.
    let fade = row_fade(500.0, 482.5);
    assert!((fade - 0.5).abs() < 1e-6, "partial fade");
    // A row starting at (or past) the clip edge is fully faded.
    assert_eq!(row_fade(500.0, 500.0), 0.0);
    assert_eq!(row_fade(500.0, 900.0), 0.0);
}

/// V-7 headless probe: a 2-row ledger in a tall tray paints its filler
/// hairlines in the dim `HAIRLINE` tone — visibly below the real `#444`
/// separators, never ghost data.
#[test]
fn paint_rules_the_empty_tray_with_dim_hairlines() {
    let groups = vec![group("a", 10.0, 100), group("b", 5.0, 200)];
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("processes_filler_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            paint(&mut child, &groups, 100 * MIB, &mut ProcessSort::default());
        },
    );
    output.textures_delta.clear();
    let fillers = output
        .shapes
        .iter()
        .filter(|cs| {
            matches!(cs.shape, egui::epaint::Shape::LineSegment { stroke, .. }
                if stroke.color == theme::HAIRLINE)
        })
        .count();
    // 2 rows in a 300px tray: 5 empty pitches, but the QW8b/N2 cap rules
    // only `FILLER_MAX_RULES` of them (the `…` end-cap pins the dropped
    // slot in `filler_is_capped_with_an_end_cap`).
    assert_eq!(
        fillers,
        crate::widgets::processes::FILLER_MAX_RULES,
        "the empty tray's filler stays capped"
    );
}

/// Q5: the clickable ledger chrome — process rows (open the detail modal)
/// and the `CPU` / `MEM` sort toggles — report the pointing-hand cursor on
/// hover, each anchored off the same pure geometry the painter uses.
#[test]
fn clickable_rows_and_sort_toggles_report_pointing_hand() {
    use crate::widgets::testutil::cursor_icon_at;

    let groups = vec![group("chrome", 28.5, 1031), group("node", 15.5, 275)];
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(250.0, 300.0));
    let geo = geometry(rect);
    let paint = |ui: &mut egui::Ui| {
        let mut sort = ProcessSort::default();
        paint(ui, &groups, 100 * MIB, &mut sort);
    };

    // Row 0: just below the legend rule, inside the name band.
    let row0 = Pos2::new(geo.name_x + 40.0, geo.list.min.y + ROW_HEIGHT / 2.0);
    assert_eq!(
        cursor_icon_at(rect, row0, &paint),
        egui::CursorIcon::PointingHand
    );

    // Sort toggles: 95px buttons anchored at their value columns' right
    // edges, inside the legend band between the tag rule and the `#AAA`
    // rule (`LEGEND_HEIGHT - TAG_BAND` = the button band).
    let toggle_y = rect.min.y + TAG_BAND + (LEGEND_HEIGHT - TAG_BAND) / 2.0;
    for is_mem in [false, true] {
        let cell = value_cell(&geo, 0, is_mem);
        let at = Pos2::new(cell.max.x - 40.0, toggle_y);
        assert_eq!(
            cursor_icon_at(rect, at, &paint),
            egui::CursorIcon::PointingHand,
            "{} toggle lost the pointing-hand cursor",
            if is_mem { "MEM" } else { "CPU" }
        );
    }
}
