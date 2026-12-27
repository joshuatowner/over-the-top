//! Unit tests for [`super::gpu`] — the preserved v1 bar formulas, the GS2
//! strip-v1 telemetry rail (formatting, honest degrade, red discipline) and
//! the headless paint contracts (rail above bars, pre-first-update strip).

use super::*;
use crate::theme;

/// v1 `GpuVRamBars`: `count = floor(w/10)`, `spacing = w/(count+1)`,
/// 2px bars centered on `spacing * (i + 1)`.
#[test]
fn bar_geometry_matches_v1_formulas() {
    let geo = bar_geometry(830.0);
    assert_eq!(geo.count, 83);
    assert!((geo.spacing - 830.0 / 84.0).abs() < 1e-6);
    assert_eq!(geo.width, 2.0);
    // Degenerate widths fit nothing.
    assert_eq!(bar_geometry(9.9).count, 0);
    assert_eq!(bar_geometry(0.0).count, 0);
    // Exactly one pitch fits a single bar, centered.
    let geo = bar_geometry(10.0);
    assert_eq!(geo.count, 1);
    assert!((geo.spacing - 5.0).abs() < 1e-6);
}

/// v1's sequential fill: `usage * count` units handed left-to-right, each
/// bar taking up to 1.0 (the edge bar carries the remainder).
#[test]
fn bar_usages_fill_sequentially_with_a_fractional_edge() {
    assert_eq!(bar_usages(4, 0.5), vec![1.0, 1.0, 0.0, 0.0]);
    assert_eq!(bar_usages(3, 0.5), vec![1.0, 0.5, 0.0]);
    assert_eq!(bar_usages(4, 1.0), vec![1.0; 4]);
    assert_eq!(bar_usages(4, 0.0), vec![0.0; 4]);
    // Out-of-range usage clamps (v1 clamps each bar to 0..=1).
    assert_eq!(bar_usages(2, 2.0), vec![1.0, 1.0]);
    assert_eq!(bar_usages(2, -1.0), vec![0.0, 0.0]);
    assert!(bar_usages(0, 0.5).is_empty());
}

/// The lit-bar fraction tracks the VRAM used fraction: fully-lit bars
/// floor the used fraction and the sum lands exactly on `usage * count`.
#[test]
fn used_bar_fraction_tracks_the_vram_fraction() {
    let count = 22;
    let usage = 5.16f32 / 8.0;
    let usages = bar_usages(count, usage);
    let lit: f32 = usages.iter().sum();
    assert!((lit - usage * count as f32).abs() < 1e-4, "lit {lit}");
    assert_eq!(
        usages.iter().filter(|&&v| v >= 1.0).count(),
        (usage * count as f32) as usize,
        "fully-lit bar count must floor the used fraction"
    );
}

/// The strip-v1 fixture: ~5.16 GiB of 8 GiB (64.5%) with the reference
/// scenario's rail cells (87% core, 91 °C, 244 W, 1665 MHz, 78% fan).
fn fixture() -> GpuSnapshot {
    GpuSnapshot {
        vram_used_bytes: 5_546_181_664,
        vram_total_bytes: 8 * 1024 * 1024 * 1024,
        gpu_usage: 87.0,
        temperature_c: Some(91.0),
        power_watts: Some(244.0),
        core_clock_mhz: Some(1665),
        fan_percent: Some(78),
    }
}

/// GS2: the rail cells format the strip v1 grammar exactly — `87%`,
/// `91°C`, `244 W`, `1665 MHz`, `78%` — with the TEMP cell alone critical
/// at ≥90 °C and nothing degraded.
#[test]
fn rail_cells_format_the_strip_v1_grammar() {
    let cells = rail_cells(&fixture());
    let values: Vec<&str> = cells.iter().map(|c| c.value.as_str()).collect();
    assert_eq!(values, ["87%", "91°C", "244 W", "1665 MHz", "78%"]);
    let labels: Vec<&str> = cells.iter().map(|c| c.label).collect();
    assert_eq!(labels, ["CORE", "TEMP", "PWR", "CLK", "FAN"]);
    // The unit-free narrow fallbacks drop the unit suffix only.
    let bares: Vec<&str> = cells.iter().map(|c| c.bare.as_str()).collect();
    assert_eq!(bares, ["87", "91", "244", "1665", "78"]);
    assert!(cells[1].critical, "91 °C >= 90 °C fires the TEMP cell");
    assert!(cells.iter().all(|c| !c.degraded));
    // Below the threshold (and on every other cell) nothing is critical —
    // `#c40606` never fires gratuitously.
    let cool = GpuSnapshot {
        temperature_c: Some(89.0),
        ..fixture()
    };
    let cells = rail_cells(&cool);
    assert_eq!(cells[1].value, "89°C");
    assert!(!cells[1].critical);
    assert!(cells.iter().all(|c| !c.critical));
}

/// GS2 honesty: every optional cell degrades to the `—` dash on `None`
/// (the AMD-minimal / sensor-less story), non-finite readings degrade too,
/// and a degraded cell is never critical.
#[test]
fn rail_cells_degrade_to_em_dashes_on_missing_readings() {
    let minimal = GpuSnapshot {
        temperature_c: None,
        power_watts: None,
        core_clock_mhz: None,
        fan_percent: None,
        ..fixture()
    };
    let cells = rail_cells(&minimal);
    // CORE always lands (the VRAM strip's mandatory core reading).
    assert_eq!(cells[0].value, "87%");
    assert!(!cells[0].degraded);
    for cell in &cells[1..] {
        assert_eq!(cell.value, "—", "{} must degrade to the dash", cell.label);
        assert_eq!(cell.bare, "—");
        assert!(cell.degraded);
        assert!(!cell.critical);
    }
    // A non-finite temperature degrades like `None` (never "NaN").
    let nan_temp = GpuSnapshot {
        temperature_c: Some(f32::NAN),
        ..fixture()
    };
    let cells = rail_cells(&nan_temp);
    assert_eq!(cells[1].value, "—");
    assert!(cells[1].degraded);
    assert!(!cells[1].critical);
}

/// GS2 layout: the rail band pins to the content top, the bar band sits
/// below rail + gap and [`VERT_PAD`] clear of the bottom; content too short
/// for rail + gap + a minimum bar band drops the rail (pre-v1 fallback).
#[test]
fn strip_layout_reserves_the_rail_band_above_the_bars() {
    let content = Rect::from_min_size(Pos2::new(10.0, 12.0), Vec2::new(380.0, 76.0));
    let layout = strip_layout(content).expect("76px content keeps the rail");
    assert_eq!(
        layout.rail,
        Rect::from_min_size(content.min, Vec2::new(380.0, RAIL_HEIGHT))
    );
    assert!((layout.bars.min.y - (content.min.y + RAIL_HEIGHT + RAIL_GAP)).abs() < 1e-6);
    assert!((layout.bars.max.y - (content.max.y - VERT_PAD)).abs() < 1e-6);
    assert_eq!(layout.bars.width(), content.width());
    // The minimum panel content (140×56) still keeps the rail + a usable
    // bar band.
    let tiny_panel = Rect::from_min_size(Pos2::ZERO, Vec2::new(140.0, 56.0));
    assert!(strip_layout(tiny_panel).is_some());
    // Degenerate content (< rail + gap + min band) drops the rail.
    let starved = Rect::from_min_size(Pos2::ZERO, Vec2::new(280.0, 30.0));
    assert!(strip_layout(starved).is_none());
}

/// T4: the strip's content box sits on the shared title-bar rhythm —
/// [`strip_content`] puts the rail band exactly [`framing::TITLE_CONTENT_GAP`]
/// below the panel's tag rule (four points below the §4.2 content inset),
/// and the bar band keeps the rest.
#[test]
fn strip_content_starts_on_the_shared_title_gap() {
    let rect = Rect::from_min_size(Pos2::new(45.0, 25.0), Vec2::new(380.0, 100.0));
    let strip = strip_content(rect);
    assert_eq!(strip.min.y, rect.min.y + framing::TITLE_CONTENT_GAP);
    assert!(strip.min.y > memory::content_rect(rect).min.y);
    let layout = strip_layout(strip).expect("100px strip keeps the rail");
    assert_eq!(layout.rail.min.y, rect.min.y + framing::TITLE_CONTENT_GAP);
    assert_eq!(
        layout.bars.max.y,
        memory::content_rect(rect).max.y - VERT_PAD
    );
}

/// Headless paint helper: one frame of `paint` into `rect`, shapes back.
fn paint_shapes(rect: Rect, snapshot: Option<&GpuSnapshot>) -> egui::FullOutput {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(rect);
            paint(ui.ctx(), &painter, rect, snapshot);
        },
    );
    output.textures_delta.clear();
    output
}

/// The first glyph-section color of a painted text shape (the ink the
/// painter was handed).
fn text_color(shape: &egui::epaint::ClippedShape) -> eframe::egui::Color32 {
    let egui::epaint::Shape::Text(text) = &shape.shape else {
        panic!("expected a text shape");
    };
    text.galley.job.sections[0].format.color
}

/// The painted text shapes, in paint order (interleaved per cell: label,
/// value — the values sit on odd indices).
fn painted_texts(output: &egui::FullOutput) -> Vec<&egui::epaint::ClippedShape> {
    output
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::epaint::Shape::Text(_)))
        .collect()
}

/// The painted bar rects.
fn painted_bars(output: &egui::FullOutput) -> Vec<&egui::epaint::RectShape> {
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::epaint::Shape::Rect(bar) => Some(bar),
            _ => None,
        })
        .collect()
}

/// The painted cell dividers (`LineSegment` shapes).
fn painted_dividers(output: &egui::FullOutput) -> Vec<&egui::epaint::ClippedShape> {
    output
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::epaint::Shape::LineSegment { .. }))
        .collect()
}

/// GS2/F1: headless paint — the strip is the rail (5 labels + 5 values +
/// 4 crisp dividers) above the preserved v1 bar strip: 28 plain gradient
/// rects pinned between the rail band and the bottom pad, the lit-bar
/// counts flooring the used fraction.
#[test]
fn paint_renders_the_rail_above_the_v1_bar_strip() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let snap = fixture();
    let output = paint_shapes(rect, Some(&snap));
    let layout = strip_layout(strip_content(rect)).expect("300x100 keeps the rail");

    // 5 labels + 5 values, 4 cell dividers, 28 bars (content 280 wide).
    assert_eq!(
        painted_texts(&output).len(),
        10,
        "five labels + five values"
    );
    assert_eq!(
        painted_dividers(&output).len(),
        RAIL_CELLS - 1,
        "four crisp cell dividers"
    );
    let bars = painted_bars(&output);
    assert_eq!(bars.len(), 28, "one rect per bar");

    // The bar band: plain gradient rects between the rail band and the
    // bottom pad; 64.5% of 28 bars lights 18 white + one fractional edge.
    let (mut white, mut free) = (0usize, 0usize);
    for bar in &bars {
        assert!((bar.rect.min.y - layout.bars.min.y).abs() < 1e-3);
        assert!((bar.rect.max.y - layout.bars.max.y).abs() < 1e-3);
        let fill = [bar.fill.r(), bar.fill.g(), bar.fill.b()];
        assert!(
            fill.iter().all(|&c| (50..=255).contains(&c)),
            "fill {fill:?} outside the GREY_WHITE_GRADIENT span"
        );
        white += (fill == [255, 255, 255]) as usize;
        free += (fill == [50, 50, 50]) as usize;
    }
    assert_eq!(white, 18, "fully-lit bars floor the used fraction");
    assert_eq!(free, 9, "the free bars carry the remainder");
}

/// GS2: the four cell dividers sit on the half-px cell boundaries of the
/// rail band, bracketing the two text rows (strip v1: `floor(cx) + 0.5`).
#[test]
fn paint_dividers_snap_to_the_cell_boundaries() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let snap = fixture();
    let output = paint_shapes(rect, Some(&snap));
    let layout = strip_layout(strip_content(rect)).expect("300x100 keeps the rail");
    let pitch = layout.rail.width() / RAIL_CELLS as f32;
    let dividers = painted_dividers(&output);
    assert_eq!(dividers.len(), RAIL_CELLS - 1);
    for (i, divider) in dividers.iter().enumerate() {
        let egui::epaint::Shape::LineSegment { points, .. } = &divider.shape else {
            unreachable!()
        };
        let expected_x = (layout.rail.min.x + pitch * (i as f32 + 1.0)).floor() + 0.5;
        assert!((points[0].x - expected_x).abs() < 1e-3, "divider x");
        assert!((points[0].y - (layout.rail.min.y + RAIL_DIV_INSET)).abs() < 1e-3);
        assert!((points[1].y - (layout.rail.max.y - RAIL_DIV_INSET)).abs() < 1e-3);
    }
}

/// GS2: red discipline at the paint level — the 91 °C TEMP value fires
/// `#c40606` and it is the ONLY red on the strip; every other value reads
/// white (shapes interleave per cell: label, value, so the values sit on
/// odd indices).
#[test]
fn paint_fires_red_only_on_the_critical_temp_cell() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let snap = fixture();
    let output = paint_shapes(rect, Some(&snap));
    let texts = painted_texts(&output);
    let values: Vec<_> = texts.iter().skip(1).step_by(2).collect();
    assert_eq!(values.len(), RAIL_CELLS);
    let reds: Vec<_> = values
        .iter()
        .filter(|t| text_color(t) == theme::ERROR)
        .collect();
    assert_eq!(reds.len(), 1, "exactly one critical red (TEMP ≥ 90 °C)");
    assert_eq!(text_color(reds[0]), theme::ERROR);
    for (i, value) in values.iter().enumerate() {
        if i != 1 {
            assert_eq!(text_color(value), theme::INK_PRIMARY, "cell {i} ink");
        }
    }
}

/// GS2: below the critical threshold the strip paints no red at all — the
/// `#c40606` discipline is "critical only", never gratuitous.
#[test]
fn paint_below_the_threshold_is_red_free() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let snap = GpuSnapshot {
        temperature_c: Some(58.0),
        ..fixture()
    };
    let output = paint_shapes(rect, Some(&snap));
    for shape in &output.shapes {
        if let egui::epaint::Shape::Text(text) = &shape.shape {
            assert_ne!(
                text.galley.job.sections[0].format.color,
                theme::ERROR,
                "no gratuitous red below 90 °C"
            );
        }
    }
}

/// GS2: the honest degraded fixture (AMD-minimal: VRAM + core usage land,
/// every GS1 sensor reads `None`) paints the five `—` dashes on the
/// secondary ink — no red, no fabricated numbers — over the free/white
/// bar strip.
#[test]
fn paint_degrades_missing_sensors_to_secondary_dashes() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let snap = GpuSnapshot {
        temperature_c: None,
        power_watts: None,
        core_clock_mhz: None,
        fan_percent: None,
        ..fixture()
    };
    let output = paint_shapes(rect, Some(&snap));
    let texts = painted_texts(&output);
    assert_eq!(texts.len(), 10);
    // Shapes arrive interleaved per cell (label, value): the four degraded
    // values (TEMP / PWR / CLK / FAN, odd indices 3..9) ride the secondary
    // ink; the CORE value (index 1) stays live white.
    for shape in texts.iter().skip(3).step_by(2) {
        assert_eq!(text_color(shape), theme::INK_SUB, "degraded dash ink");
    }
    assert_eq!(text_color(texts[1]), theme::INK_PRIMARY, "CORE stays live");
}

/// F1/v1: pre-first-update the header is hidden (panels.rs suppresses the
/// tag rule), there is no rail, and the bars keep the WHOLE content box —
/// every bar in the free-gray tier.
#[test]
fn pre_first_update_renders_the_full_free_strip() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let output = paint_shapes(rect, None);
    // Full content box 280×76 (no rail, no reserved band) → 28 free bars.
    assert_eq!(output.shapes.len(), 28);
    let content = memory::content_rect(rect);
    for shape in &output.shapes {
        let egui::epaint::Shape::Rect(bar) = &shape.shape else {
            panic!("expected plain bar rects (no rail chrome pre-first-update)");
        };
        assert_eq!(bar.fill, theme::FREE_CELL);
        // The strip keeps the full content box.
        assert!((bar.rect.min.y - content.min.y).abs() < 1e-3);
        assert!((bar.rect.max.y - content.max.y).abs() < 1e-3);
    }
}

/// GS2: degenerate short content drops the rail cleanly — bars only, no
/// text, no dividers (the pre-v1 fallback).
#[test]
fn starved_content_falls_back_to_bars_only() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 40.0));
    let snap = fixture();
    let output = paint_shapes(rect, Some(&snap));
    assert!(
        output
            .shapes
            .iter()
            .all(|s| matches!(s.shape, egui::epaint::Shape::Rect(_))),
        "starved content must paint bars only"
    );
    assert_eq!(output.shapes.len(), 28);
}

/// GS2: the starved-cell value ladder — full form → unit-free fallback →
/// ellipsis — measured with the real bundled Exo faces.
#[test]
fn fit_rail_value_ladders_full_bare_ellipsis() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let font = theme::exo_bold(theme::LABEL_SIZE);
    let cell = RailCell {
        label: "CLK",
        value: "1665 MHz".to_owned(),
        bare: "1665".to_owned(),
        critical: false,
        degraded: false,
    };
    // Roomy cell: the full form fits.
    assert_eq!(fit_rail_value(&ctx, &font, &cell, 200.0), "1665 MHz");
    // Medium cell: the unit-free fallback keeps the number whole.
    let bare_w = processes::measure(&ctx, font.clone(), "1665");
    assert_eq!(fit_rail_value(&ctx, &font, &cell, bare_w + 1.0), "1665");
    // Starved cell: the ellipsis takes over (never a clipped overflow).
    let starved = fit_rail_value(&ctx, &font, &cell, 4.0);
    assert!(
        starved.ends_with('…'),
        "starved value ellipsizes: {starved}"
    );
}
