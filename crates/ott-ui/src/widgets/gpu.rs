//! GPU/VRAM widget — strip v1 (GS2): `strip_a/v1` (bars + split telemetry
//! rail) from `refactor/research/gpu_deep_dive/03_gpu_variations/strip_a/`.
//!
//! The v1 `GpuVRamBars` bar strip is preserved exactly — 2px vertical VRAM
//! bars on `bar_geometry`'s formula (`count = floor(w / 10)`,
//! `spacing = w / (count + 1)`), each bar filled through v1's
//! `GREY_WHITE_GRADIENT` (`rgb(50,50,50)` → `#FFFFFF`) by its own usage
//! fraction, bars filling left-to-right with a fractional edge bar (v1
//! `vrambars/index.tsx`).
//!
//! GS2 adds the strip's split telemetry rail between the shared framing tag
//! rule and the bars: five cells (CORE / TEMP / PWR / CLK / FAN) on an even
//! pitch with crisp half-px `#333333` cell dividers (strip v1), wired to the
//! GS1 `GpuSnapshot` telemetry fields. Every optional cell degrades honestly
//! to a `—` dash (`INK_SUB`) when its source reads `None` — never a
//! fabricated number. `#c40606` stays strictly critical: only the TEMP cell
//! fires it, at ≥90 °C (the strip v1 / `02_GPU_STATS_README` threshold);
//! the VRAM bars keep the honest gradient and never turn red.
//!
//! The Memory-matched title rule is unchanged (F1/B4): the `GPU` title +
//! binary `used / total` readout ride `paint_top_tag_rule` above the widget
//! rect (`app/panels.rs`), suppressed pre-first-sample — the widget paints
//! no header text of its own. Pre-first-update (`None`) renders v1's
//! no-data state: the full free-gray bar strip, no rail, no reserved band.
//!
//! Layout-agnostic: the bar formula fits both the wide horizontal strips
//! (standard / 1080p / portrait 2c bands) and the narrow vertical row slot
//! (ultra-wide 5c × full-row column); starved rail cells fall back to the
//! unit-free value, then an ellipsis (M3-style clean degrade).

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::GpuSnapshot;

use crate::{
    format, theme,
    widgets::{framing, memory, processes},
};

/// Bar edge width in px (v1 `barSize = 2`).
pub const BAR_WIDTH: f32 = 2.0;
/// Distance between bar origins in px (v1 `barSpacing = 10`).
pub const BAR_SPACING: f32 = 10.0;
/// Bottom air (px) the bar strip keeps inside the content rect so the strip
/// reads clear of the rect bottom (F1: the reference's 6px under-bar margin;
/// the top air is now the telemetry rail band). The content rect already
/// insets 12px top/bottom, so the bars sit 18px clear of the rect bottom.
const VERT_PAD: f32 = 6.0;

// ── GS2 strip-v1 telemetry rail ───────────────────────────────────────────
/// Rail band height in px (the label row + value row between the tag rule
/// and the bars; strip v1's split rail compressed to the production content
/// budget).
const RAIL_HEIGHT: f32 = 26.0;
/// Air between the rail band and the bar strip in px (strip v1's
/// value→bars rhythm).
const RAIL_GAP: f32 = 5.0;
/// Text inset from the cell origin in px (strip v1: `cx + 10`).
const RAIL_TEXT_INSET: f32 = 10.0;
/// Right clearance kept between the cell text and the next divider in px.
const RAIL_RIGHT_CLEAR: f32 = 6.0;
/// Label row center below the rail band top in px.
const RAIL_LABEL_Y: f32 = 5.0;
/// Value row center below the rail band top in px.
const RAIL_VALUE_Y: f32 = 16.5;
/// Divider inset from the rail band top/bottom in px (the dividers bracket
/// the two text rows, strip v1: y 27–51 of the 520×110 reference).
const RAIL_DIV_INSET: f32 = 2.0;
/// Minimum bar band height in px: below it the widget drops the rail and
/// keeps the pre-v1 full-content bars (degenerate rects only — the layout
/// never produces a strip shorter than this).
const MIN_BAR_BAND: f32 = 8.0;
/// The five strip-v1 rail cells: CORE / TEMP / PWR / CLK / FAN.
const RAIL_CELLS: usize = 5;
/// Critical temperature threshold in °C: the TEMP cell fires `#c40606` at
/// or above it (strip v1 / `02_GPU_STATS_README`: ≥90 °C critical — the
/// one red the strip may ever paint).
const TEMP_CRITICAL_C: f32 = 90.0;

/// v1 `GpuVRamBars` bar layout: `count = floor(width / barSpacing)` bars
/// evenly spread over `count + 1` divisions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarGeometry {
    /// Number of bars that fit.
    pub count: usize,
    /// Center-to-center spacing: `width / (count + 1)`.
    pub spacing: f32,
    /// Bar edge width (v1 `barSize`).
    pub width: f32,
}

/// Bar layout for a strip of `width` px (v1 `vrambars/index.tsx`).
pub fn bar_geometry(width: f32) -> BarGeometry {
    let count = (width / BAR_SPACING).floor().max(0.0) as usize;
    BarGeometry {
        count,
        spacing: width / (count as f32 + 1.0),
        width: BAR_WIDTH,
    }
}

/// Per-bar usage fractions — v1's sequential fill: `usage * count` units are
/// handed left-to-right, each bar taking up to 1.0, so the edge bar carries
/// the fractional remainder.
pub fn bar_usages(count: usize, usage: f32) -> Vec<f32> {
    let mut remaining = usage.clamp(0.0, 1.0) * count as f32;
    (0..count)
        .map(|_| {
            let value = remaining.clamp(0.0, 1.0);
            remaining -= value;
            value
        })
        .collect()
}

/// One split-rail cell (strip v1): dim micro-caps label + the live value in
/// its full and unit-free narrow forms.
#[derive(Debug, Clone, PartialEq)]
pub struct RailCell {
    /// Micro-caps cell label (`CORE` / `TEMP` / `PWR` / `CLK` / `FAN`).
    pub label: &'static str,
    /// The value with units (`1665 MHz`), or the `—` degrade.
    pub value: String,
    /// Unit-free fallback for starved cells (`1665`), or the `—` degrade.
    pub bare: String,
    /// Critical threshold firing — the TEMP cell at ≥90 °C (`#c40606`).
    pub critical: bool,
    /// The source cannot report this cell — the `—` degrade ink (`INK_SUB`).
    pub degraded: bool,
}

/// The degraded `—` cell (strip v1 honesty: an unavailable reading renders
/// the em-dash placeholder, never a fabricated number).
fn degraded_cell(label: &'static str) -> RailCell {
    RailCell {
        label,
        value: format::em_dashes(),
        bare: format::em_dashes(),
        critical: false,
        degraded: true,
    }
}

/// The five strip-v1 rail cells in order (CORE / TEMP / PWR / CLK / FAN),
/// built honestly from the snapshot: the GS1 optional cells each degrade to
/// a `—` dash when their source reading is `None` or non-finite.
pub fn rail_cells(gpu: &GpuSnapshot) -> [RailCell; RAIL_CELLS] {
    let core = gpu.gpu_usage.clamp(0.0, 100.0);
    let temp = match gpu.temperature_c {
        Some(c) if c.is_finite() => RailCell {
            label: "TEMP",
            value: format!("{c:.0}°C"),
            bare: format!("{c:.0}"),
            critical: c >= TEMP_CRITICAL_C,
            degraded: false,
        },
        _ => degraded_cell("TEMP"),
    };
    let pwr = match gpu.power_watts {
        Some(w) if w.is_finite() => RailCell {
            label: "PWR",
            value: format!("{w:.0} W"),
            bare: format!("{w:.0}"),
            critical: false,
            degraded: false,
        },
        _ => degraded_cell("PWR"),
    };
    let clk = match gpu.core_clock_mhz {
        Some(mhz) => RailCell {
            label: "CLK",
            value: format!("{mhz} MHz"),
            bare: format!("{mhz}"),
            critical: false,
            degraded: false,
        },
        None => degraded_cell("CLK"),
    };
    let fan = match gpu.fan_percent {
        Some(pct) => RailCell {
            label: "FAN",
            value: format!("{pct}%"),
            bare: format!("{pct}"),
            critical: false,
            degraded: false,
        },
        None => degraded_cell("FAN"),
    };
    [
        RailCell {
            label: "CORE",
            value: format!("{core:.0}%"),
            bare: format!("{core:.0}"),
            critical: false,
            degraded: false,
        },
        temp,
        pwr,
        clk,
        fan,
    ]
}

/// Strip-v1 vertical layout of a content rect: the telemetry rail band and
/// the VRAM bar band below it. `None` when the content is too short to keep
/// the rail + gap + a minimum bar band — the caller then renders the
/// pre-v1 full-content bars with no rail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripLayout {
    /// The rail band (top of the content rect, [`RAIL_HEIGHT`] tall).
    pub rail: Rect,
    /// The bar band (below rail + gap, [`VERT_PAD`] clear of the bottom).
    pub bars: Rect,
}

/// T4: the strip's content box — the §4.2 content rect with its top on the
/// shared title-bar rhythm: [`framing::content_top`] (the rail band starts
/// [`framing::TITLE_CONTENT_GAP`] below the panel's tag rule instead of
/// flush with the content inset).
pub fn strip_content(rect: Rect) -> Rect {
    let content = memory::content_rect(rect);
    Rect::from_min_max(
        Pos2::new(content.min.x, framing::content_top(rect).max(content.min.y)),
        content.max,
    )
}

/// Layout math of the strip (pure, unit-tested in `tests.rs`).
pub fn strip_layout(content: Rect) -> Option<StripLayout> {
    let bars_top = content.min.y + RAIL_HEIGHT + RAIL_GAP;
    let bars_bottom = content.max.y - VERT_PAD;
    if bars_bottom - bars_top < MIN_BAR_BAND {
        return None;
    }
    Some(StripLayout {
        rail: Rect::from_min_size(content.min, Vec2::new(content.width(), RAIL_HEIGHT)),
        bars: Rect::from_min_max(
            Pos2::new(content.min.x, bars_top),
            Pos2::new(content.max.x, bars_bottom),
        ),
    })
}

/// Ink of a rail value: the critical TEMP cell fires `#c40606` (≥90 °C),
/// degraded cells stay on the secondary `—` ink, live cells read white.
fn rail_value_color(cell: &RailCell) -> eframe::egui::Color32 {
    if cell.degraded {
        theme::INK_SUB
    } else if cell.critical {
        theme::ERROR
    } else {
        theme::INK_PRIMARY
    }
}

/// Fit a cell value to its text column: the full form first, then the
/// unit-free fallback, then an ellipsis (the M3 clean-degrade grammar —
/// starved cells never collide with the next divider).
fn fit_rail_value(
    ctx: &egui::Context,
    font: &eframe::egui::FontId,
    cell: &RailCell,
    max_w: f32,
) -> String {
    if processes::measure(ctx, font.clone(), &cell.value) <= max_w {
        return cell.value.clone();
    }
    if processes::measure(ctx, font.clone(), &cell.bare) <= max_w {
        return cell.bare.clone();
    }
    processes::truncate(ctx, font, &cell.bare, max_w)
}

/// Register one painter-only rail string as an `accesskit::Role::Label`
/// node (painter text never reaches the widget tree on its own).
fn register_rail_label(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("gpu_rail", text)), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Paint the strip-v1 split telemetry rail into `rail`: five cells on an
/// even pitch, each a dim micro-caps label over the live value, with crisp
/// half-px `#333333` dividers on the cell boundaries (strip v1).
fn paint_rail(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rail: Rect,
    cells: &[RailCell; RAIL_CELLS],
) {
    let pitch = rail.width() / RAIL_CELLS as f32;
    let label_font = theme::exo(theme::CAP_SIZE);
    let value_font = theme::exo_bold(theme::LABEL_SIZE);
    let divider = Stroke::new(1.0, theme::HAIRLINE);
    for (i, cell) in cells.iter().enumerate() {
        let origin_x = rail.min.x + pitch * i as f32;
        // Crisp half-px divider on the cell's left edge (strip v1:
        // `floor(cx) + 0.5`), bracketing the two text rows.
        if i > 0 {
            let x = origin_x.floor() + 0.5;
            painter.vline(
                x,
                rail.min.y + RAIL_DIV_INSET..=rail.max.y - RAIL_DIV_INSET,
                divider,
            );
        }
        let text_x = origin_x + RAIL_TEXT_INSET;
        let max_w = pitch - RAIL_TEXT_INSET - RAIL_RIGHT_CLEAR;
        register_rail_label(ctx, cell.label);
        painter.text(
            Pos2::new(text_x, rail.min.y + RAIL_LABEL_Y),
            Align2::LEFT_CENTER,
            cell.label,
            label_font.clone(),
            theme::INK_DIM,
        );
        let value = fit_rail_value(ctx, &value_font, cell, max_w);
        register_rail_label(ctx, &value);
        painter.text(
            Pos2::new(text_x, rail.min.y + RAIL_VALUE_Y),
            Align2::LEFT_CENTER,
            &value,
            value_font.clone(),
            rail_value_color(cell),
        );
    }
}

/// Paint the v1 VRAM bar strip into `body`: `count` 2px bars centered on
/// `spacing * (i + 1)`, filled left-to-right through the
/// `GREY_WHITE_GRADIENT` by the sequential usage fractions.
fn paint_bars(painter: &egui::Painter, body: Rect, usage: f32) {
    let geo = bar_geometry(body.width());
    for (i, value) in bar_usages(geo.count, usage).iter().enumerate() {
        // v1: each bar is centered on `spacing * (i + 1)` with `barSize` width.
        let center_x = body.min.x + geo.spacing * (i as f32 + 1.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(center_x - geo.width * 0.5, body.min.y),
                Vec2::new(geo.width, body.height()),
            ),
            0.0,
            memory::cell_gradient_color(*value),
        );
    }
}

/// Paint the GPU strip v1 into `rect`. `None` renders v1's pre-first-update
/// state: the full free-gray bar strip with no rail and no reserved header
/// band (v1 `label.tsx` hides the header until both VRAM values arrive).
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: Option<&GpuSnapshot>,
) {
    let content = memory::content_rect(rect);
    let Some(gpu) = snapshot else {
        // Pre-first-update: the tag rule is suppressed (panels.rs) and the
        // bars keep the whole content box.
        paint_bars(painter, content, 0.0);
        return;
    };
    // T4: the telemetry rail starts on the shared title-bar rhythm (the
    // strip's content box sits [`framing::TITLE_CONTENT_GAP`] below the
    // panel's tag rule) so the GPU title bar breathes like every other
    // panel's.
    let strip = strip_content(rect);
    let usage = (gpu.vram_used_bytes as f32 / gpu.vram_total_bytes.max(1) as f32).clamp(0.0, 1.0);
    match strip_layout(strip) {
        Some(layout) => {
            paint_rail(ctx, painter, layout.rail, &rail_cells(gpu));
            paint_bars(painter, layout.bars, usage);
        }
        // Degenerate short content: the bars keep the whole shifted box
        // (pre-v1) and the rail drops cleanly rather than overlapping.
        None => paint_bars(painter, strip, usage),
    }
}

#[cfg(test)]
#[path = "gpu/tests.rs"]
mod tests;
