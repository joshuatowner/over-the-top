//! DD1 compact 60 s dual-trace `LIVE I/O` sparkline — the right ~45 % of
//! the top disk-level band (`comp_a1_tab_merge.png` +
//! `opt_a1_smart_triggers.png` row `S2`, the A1 mock's `compact_io_spark`).
//!
//! Grammar (rectilinear, strict monochrome):
//! - **One header row:** dim bold `LIVE I/O · 60 S` left, the right-anchored
//!   `READ <n> MiB/s  WRITE <n> MiB/s` legend (DF6: the explicit `MiB/s`
//!   unit rides BOTH directions — white READ value, `#9A9A9A` WRITE value,
//!   dim labels + units). An empty ring degrades the legend to a dim
//!   `NO DATA` — never a blank hole, never a stretched lie.
//! - **One plot box** (`#333333` hairline frame + mid hairline) carrying
//!   both traces on ONE shared scale (window peak × 1.12 headroom, floored
//!   at 1 MiB/s so a quiet window never divides by zero): the white 1.5 px
//!   READ polyline with a white area fill under it and the dim 1.2 px WRITE
//!   polyline, plus the dim `PK <n>` read-peak tag top-right inside the box.
//!
//! Red discipline: strictly monochrome — `#c40606` never fires here (the
//! r2/A1 reserves red for capacity/SMART stories only).
//!
//! Line-budget sibling of [`super::io`] (the r2 full-band painter), the
//! same house split as `ledger` / `ledger_collapsed`: the compact band owns
//! its own resolver + painter so both stay under the 500-line gate.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind};
use ott_core::DiskIoSample;

use crate::{theme, widgets::processes};

use super::label_node;

/// Bytes per MiB — the legend's honest binary rate unit (the A1 mock's
/// `MiB/s` grammar; `format::format_rate_bytes` stays the decimal twin).
const MIB: f64 = 1_048_576.0;
/// Header/legend baseline inside the band (the A1 mock's `y + 7`).
const ROW_CY: f32 = 7.0;
/// Plot-box top inset below the band top (the A1 mock's `y + 18`).
const PLOT_TOP: f32 = 18.0;
/// Trace inset from the plot edges (the A1 mock's `+2` x / `−3` y pads).
const PLOT_PAD_X: f32 = 2.0;
const PLOT_PAD_Y: f32 = 3.0;
/// Scale headroom over the window peak (the A1 mock's `× 1.12`).
const PEAK_HEADROOM: f64 = 1.12;
/// Shared-scale floor: 1 MiB/s (a fully quiet window stays honest-flat).
const SCALE_FLOOR_BPS: f64 = MIB;
/// Section title (A1 mock verbatim).
const HEADER_TITLE: &str = "LIVE I/O · 60 S";
/// Empty-window legend (honest degrade, never a blank hole).
const NO_DATA: &str = "NO DATA";
/// The legend's rate unit — DF6 spells it out after BOTH directions
/// (`READ <n> MiB/s` + `WRITE <n> MiB/s`), never a single shared suffix.
const UNIT: &str = "MiB/s";
/// Legend direction labels (DF6: spelled out, not the bare `R`/`W` glyphs).
const READ_LABEL: &str = "READ";
const WRITE_LABEL: &str = "WRITE";
/// Trace strokes (the A1 mock: READ 1.5 white, WRITE 1.2 dim).
const READ_STROKE: f32 = 1.5;
const WRITE_STROKE: f32 = 1.2;
/// Area-fill alpha under READ: white at 8 % (the A1 mock's `0.08`).
const FILL_ALPHA: u8 = 20;
/// `NOW`-style single-sample dot radius (a 1-point ring has no polyline).
const DOT_R: f32 = 2.0;
/// Degenerate rects below this paint nothing at all (never spill).
const MIN_PLOT_W: f32 = 60.0;
const MIN_PLOT_H: f32 = 36.0;

/// One right-anchored legend segment: text + font + ink + the gap after it
/// (the A1 mock lays the run out right-to-left with per-piece gaps).
#[derive(Debug, Clone, PartialEq)]
pub struct LegendSeg {
    /// Segment text (`READ`, `97`, `MiB/s`, `WRITE`, `32`, `MiB/s`).
    pub text: String,
    /// Segment font.
    pub font: FontId,
    /// Segment ink.
    pub ink: Color32,
    /// Gap to the next segment (px; 0 on the last).
    pub gap_after: f32,
}

/// Resolved compact band layout (measure-then-paint, the BA4 grammar): every
/// anchor the painter consumes, with the degenerate-rect guards already
/// applied so the painter stays dumb and the contract stays testable.
#[derive(Debug, Clone, PartialEq)]
pub struct IoCompactLayout {
    /// Header/legend baseline (`LIVE I/O · 60 S` left, legend right).
    pub row_cy: f32,
    /// The right-anchored legend run (left → right order).
    pub legend: Vec<LegendSeg>,
    /// The plot box (hairline frame + mid hairline).
    pub plot: Rect,
    /// Mid hairline y (halfway down the plot).
    pub mid_y: f32,
    /// The `PK <n>` read-peak tag text (`None` = empty window).
    pub pk: Option<String>,
    /// READ polyline, oldest → newest (screen coords; empty = no data).
    pub read: Vec<Pos2>,
    /// WRITE polyline, oldest → newest (screen coords; empty = no data).
    pub write: Vec<Pos2>,
}

/// Window peak of one direction's rate (bytes/sec).
fn peak_of(samples: &[DiskIoSample], pick: fn(&DiskIoSample) -> f64) -> f64 {
    samples.iter().map(|s| pick(s).max(0.0)).fold(0.0, f64::max)
}

/// Maps one direction's samples onto the shared-scale plot: x spreads the
/// ring evenly across the plot (oldest left → newest right), y scales every
/// trace to the ONE window peak (`0` → all-zero flat baseline).
fn trace_for(
    samples: &[DiskIoSample],
    pick: fn(&DiskIoSample) -> f64,
    plot: Rect,
    vmax: f64,
) -> Vec<Pos2> {
    let n = samples.len();
    if n == 0 {
        return Vec::new();
    }
    let denom = (n - 1).max(1) as f32;
    let span_x = (plot.width() - 2.0 * PLOT_PAD_X).max(0.0);
    let span_y = (plot.height() - 2.0 * PLOT_PAD_Y).max(0.0);
    samples
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let frac = if n > 1 { i as f32 / denom } else { 1.0 };
            let x = plot.min.x + PLOT_PAD_X + frac * span_x;
            let y = plot.max.y - PLOT_PAD_Y - (pick(s).max(0.0) / vmax) as f32 * span_y;
            Pos2::new(x, y)
        })
        .collect()
}

/// One spelled-out rate group: dim `READ`/`WRITE` label, bold value, dim
/// `MiB/s` unit (DF6: the explicit unit rides BOTH directions). `unit_gap`
/// is the breathing room after the unit — the wider gap between the READ
/// group and the WRITE group visually separates the two rates.
fn rate_group(label: &str, value: u64, value_ink: Color32, unit_gap: f32) -> [LegendSeg; 3] {
    [
        LegendSeg {
            text: label.to_owned(),
            font: theme::exo(theme::MICRO_SIZE),
            ink: theme::INK_DIM,
            gap_after: 4.0,
        },
        LegendSeg {
            text: value.to_string(),
            font: theme::exo_bold(theme::TAG_SIZE),
            ink: value_ink,
            gap_after: 4.0,
        },
        LegendSeg {
            text: UNIT.to_owned(),
            font: theme::exo(theme::MICRO_SIZE),
            ink: theme::INK_DIM,
            gap_after: unit_gap,
        },
    ]
}

/// The legend run: `READ <n> MiB/s  WRITE <n> MiB/s` over the newest
/// samples (DF6: spelled-out direction + explicit `MiB/s` on BOTH), or the
/// dim `NO DATA` when the ring is empty (honest degrade, E10 §5 rule 1).
fn legend_for(samples: &[DiskIoSample]) -> Vec<LegendSeg> {
    let Some(last) = samples.last() else {
        return vec![LegendSeg {
            text: NO_DATA.to_owned(),
            font: theme::exo(theme::MICRO_SIZE),
            ink: theme::INK_DIM,
            gap_after: 0.0,
        }];
    };
    let r = (last.read_bps.max(0.0) / MIB).round() as u64;
    let w = (last.write_bps.max(0.0) / MIB).round() as u64;
    let mut segs = Vec::with_capacity(6);
    // READ keeps the white value (mirroring the white READ trace); WRITE
    // the `#9A9A9A` sub value (mirroring its dimmer trace). The wider
    // 10 px gap after the READ unit splits the two rate groups.
    segs.extend(rate_group(READ_LABEL, r, theme::PRIMARY, 10.0));
    segs.extend(rate_group(WRITE_LABEL, w, theme::INK_SUB, 0.0));
    segs
}

/// Resolves the compact band layout for `rect` (measure-then-paint).
pub fn io_compact_layout(rect: Rect, samples: &[DiskIoSample]) -> IoCompactLayout {
    let plot = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + PLOT_TOP),
        Pos2::new(rect.max.x, rect.max.y),
    );
    let read_peak = peak_of(samples, |s| s.read_bps);
    let write_peak = peak_of(samples, |s| s.write_bps);
    // ONE shared scale across both traces (the A1 mock): the window peak
    // with headroom, floored so a fully quiet window stays flat, never NaN.
    let vmax = read_peak.max(write_peak).max(SCALE_FLOOR_BPS) * PEAK_HEADROOM;
    let pk = if samples.is_empty() {
        None
    } else {
        Some(format!("PK {}", (read_peak / MIB).round() as u64))
    };
    IoCompactLayout {
        row_cy: rect.min.y + ROW_CY,
        legend: legend_for(samples),
        plot,
        mid_y: plot.center().y,
        pk,
        read: trace_for(samples, |s| s.read_bps, plot, vmax),
        write: trace_for(samples, |s| s.write_bps, plot, vmax),
    }
}

/// Paints the compact I/O band into `rect` (the top band's right ~45 %).
/// Pure painter code — a degenerate rect paints nothing at all.
pub fn paint_io_compact(ui: &mut egui::Ui, rect: Rect, samples: &[DiskIoSample]) {
    if rect.width() < MIN_PLOT_W || rect.height() < MIN_PLOT_H {
        return;
    }
    let layout = io_compact_layout(rect, samples);
    let ctx = ui.ctx();
    let painter = ui.painter();

    // Header row: dim bold title left, right-anchored legend right.
    label_node(ctx, HEADER_TITLE);
    painter.text(
        Pos2::new(rect.min.x, layout.row_cy),
        Align2::LEFT_CENTER,
        HEADER_TITLE,
        theme::exo_bold(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    paint_legend(ui, rect, &layout.legend);

    // Plot box: canvas-toned well, hairline frame + mid hairline.
    let painter = ui.painter();
    painter.rect_filled(layout.plot, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        layout.plot,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::HAIRLINE),
        StrokeKind::Middle,
    );
    painter.hline(
        (layout.plot.min.x + 1.0)..=(layout.plot.max.x - 1.0),
        layout.mid_y,
        Stroke::new(1.0, theme::HAIRLINE),
    );

    paint_traces(ui, &layout);
    if let Some(pk) = &layout.pk {
        let ctx = ui.ctx();
        label_node(ctx, pk);
        ui.painter().text(
            Pos2::new(layout.plot.max.x - 6.0, layout.plot.min.y + 10.0),
            Align2::RIGHT_CENTER,
            pk,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
}

/// The right-anchored legend run: measure the whole run, then lay the
/// segments out left-to-right from `rect.max.x − total` (the A1 mock's
/// right-to-left accumulation, mirrored).
fn paint_legend(ui: &mut egui::Ui, rect: Rect, segs: &[LegendSeg]) {
    let ctx = ui.ctx();
    let total: f32 = segs
        .iter()
        .map(|s| processes::measure(ctx, s.font.clone(), &s.text) + s.gap_after)
        .sum();
    let mut x = rect.max.x - total;
    let painter = ui.painter();
    for seg in segs {
        let w = processes::measure(ctx, seg.font.clone(), &seg.text);
        label_node(ctx, &seg.text);
        painter.text(
            Pos2::new(x, rect.min.y + ROW_CY),
            Align2::LEFT_CENTER,
            &seg.text,
            seg.font.clone(),
            seg.ink,
        );
        x += w + seg.gap_after;
    }
}

/// Both traces on the shared scale: the white READ polyline with its area
/// fill (one convex trapezoid per segment — the house exact under-curve
/// fill), the dim WRITE polyline, and single-sample dots when the ring
/// carries exactly one point (a 1-point polyline draws nothing).
fn paint_traces(ui: &mut egui::Ui, layout: &IoCompactLayout) {
    let plot = layout.plot;
    let framed = plot.width() > 2.0 * PLOT_PAD_X && plot.height() > 2.0 * PLOT_PAD_Y;
    if !framed {
        return;
    }
    let fill = Color32::from_white_alpha(FILL_ALPHA);
    let baseline = plot.max.y - PLOT_PAD_Y;
    let read = &layout.read;
    if read.len() >= 2 {
        for pair in read.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            ui.painter().add(Shape::convex_polygon(
                vec![a, b, Pos2::new(b.x, baseline), Pos2::new(a.x, baseline)],
                fill,
                Stroke::NONE,
            ));
        }
        ui.painter().add(Shape::line(
            read.clone(),
            Stroke::new(READ_STROKE, theme::PRIMARY),
        ));
    } else if let Some(&p) = read.first() {
        ui.painter().circle_filled(p, DOT_R, theme::PRIMARY);
    }
    let write = &layout.write;
    if write.len() >= 2 {
        ui.painter().add(Shape::line(
            write.clone(),
            Stroke::new(WRITE_STROKE, theme::INK_DIM),
        ));
    } else if let Some(&p) = write.first() {
        ui.painter().circle_filled(p, DOT_R, theme::INK_DIM);
    }
}
