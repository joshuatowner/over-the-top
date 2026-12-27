//! DD5 live I/O band — the 60 s dual R/W sparklines under the partition
//! map (`disk_detail_*_1120x720.png` left column, `LIVE I/O · 60 S
//! WINDOW (T−60S > NOW)`).
//!
//! Grammar (rectilinear, straight from the r2 reference):
//! - **Section header + rule** with the window-busy peak right-anchored
//!   (`BUSY PK 31%`, quiet window `BUSY PK 0%` — one grammar, PA5 DD-1).
//! - **One trace per direction:** a `READ` row and a `WRITE` row, each a
//!   dim bold label + the right-anchored `NOW <rate> · PK <rate>` meta over
//!   a chart: `#333333` vertical time gridlines at ⅓/⅔, a `#4D4D4D`
//!   baseline, the white 1.5px rate polyline with a 6%-white area fill and
//!   the white `NOW` dot riding the newest sample at the right edge.
//! - **Per-series honest scaling:** each chart scales to its *own* window
//!   peak (`NOW 96 MB/s · PK 412 MB/s`), so a quiet write trace never gets
//!   flattened by a loud read burst. An all-zero window paints the dim
//!   flat-baseline glyph + an in-band `NO ACTIVITY` tag with the
//!   `FLAT 0 MB/s` meta (the r2 sdb write story, PA5 DD-4); an empty window
//!   degrades to the dim `NO DATA` meta — never a blank hole, never a
//!   stretched lie. Captions/meta pin inside their own band's top row
//!   (PA5 DD-3) so neither reads as labeling the band above.
//!
//! Red discipline: the I/O band is strictly monochrome — `#c40606` never
//! fires here (the r2 reserves red for capacity/SMART stories only).

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke};
use ott_core::DiskIoSample;

use crate::{format, theme};

use super::label_node;

/// Section-header baseline + rule inside the band.
const HEADER_CY: f32 = 16.0;
const HEADER_RULE_Y: f32 = 28.0;
/// PA5 DD-3: the captions pin INSIDE their own band's top row, so the band
/// chrome is rule → READ chart top → WRITE chart top → bottom pad (no
/// floating label rows between the bands anymore).
const READ_LEAD: f32 = 8.0;
const WRITE_GAP: f32 = 16.0;
/// Caption baseline below its own chart top (the in-band top row).
const CAP_INSET: f32 = 7.0;
/// Bottom pad below the last chart/caption row. QW8b/N5: the pad doubles
/// as the ink moat of the WRITE row — in the compressed branch (charts at
/// zero) the caption IS the band's last ink, and the band bottom is the
/// pinned footer rule, so a flush row would collide with any taller
/// caption. 12px leaves a visible 6px breathing room under the ink.
const BOTTOM_PAD: f32 = 12.0;
/// Chart height at the band's natural height, then the stretch clamp:
/// taller bodies split the slack between the two charts, never exceeding
/// [`CHART_MAX_H`] (the r2's 46px charts keep their proportions).
const BASE_CHART_H: f32 = 40.0;
const CHART_MAX_H: f32 = 56.0;
/// QW3: the band's minimum legible height — header + rule + both in-band
/// caption rows with the charts compressed to zero. A rect shorter than
/// this paints nothing at all: a caption spilling past the band bottom
/// into the pinned footer is worse than no band (the DD5 body split keeps
/// `>= MIN_BAND_H` for the band whenever the body can afford it).
pub const MIN_BAND_H: f32 = HEADER_RULE_Y + READ_LEAD + WRITE_GAP + BOTTOM_PAD;
/// Vertical time-gridline fractions (the r2's ⅓/⅔ ticks).
const GRID_FRACS: [f32; 2] = [1.0 / 3.0, 2.0 / 3.0];
/// `NOW` dot radius (the r2 `circle r=2.5`).
const NOW_DOT_R: f32 = 2.5;
/// Trace stroke (the r2 `stroke-width 1.5`).
const TRACE_STROKE: f32 = 1.5;
/// Area-fill alpha: white at 6% (the r2 `fill-opacity 0.06`).
const FILL_ALPHA: u8 = 15;
/// Section title (r2 verbatim, `>` escaped as the reference prints it).
const HEADER_TITLE: &str = "LIVE I/O · 60 S WINDOW (T−60S > NOW)";
/// Empty-window meta (honest degrade, never a blank hole).
const NO_DATA_META: &str = "NO DATA · /PROC/DISKSTATS";
/// All-zero-window meta (PA5 DD-4: the `NO ACTIVITY` story moves in-band as
/// its own tag next to the flat-baseline glyph, so the right meta stays a
/// rate readout).
const FLAT_META: &str = "FLAT 0 MB/s";
/// The in-band all-zero tag (painted mid-band beside the flat glyph).
const NO_ACTIVITY_TAG: &str = "NO ACTIVITY";

/// One resolved chart: plot box, gridline x's, trace points, NOW dot.
#[derive(Debug, Clone, PartialEq)]
pub struct IoChart {
    /// Chart top edge (the peak scale ceiling).
    pub top: f32,
    /// Baseline y the trace stands on (0 rate).
    pub baseline: f32,
    /// Vertical gridline x positions (⅓/⅔ of the plot width).
    pub grid_xs: Vec<f32>,
    /// Rate polyline, oldest → newest (screen coords; empty = no data).
    pub points: Vec<Pos2>,
    /// The white `NOW` dot at the newest sample (right edge).
    pub now_dot: Option<Pos2>,
}

impl IoChart {
    /// `true` when the chart has a trace to paint (n ≥ 1 samples).
    pub fn has_trace(&self) -> bool {
        !self.points.is_empty()
    }
}

/// One resolved R/W row: in-band caption baseline, right meta, the flat
/// window flag and its chart.
#[derive(Debug, Clone, PartialEq)]
pub struct IoSeriesLayout {
    /// In-band caption row baseline (`READ` / `WRITE` left, meta right).
    pub cap_cy: f32,
    /// Right-anchored meta (`NOW … · PK …`, `FLAT …`, `NO DATA …`).
    pub meta: String,
    /// `true` for an all-zero window (explicit flat glyph + in-band tag).
    pub flat: bool,
    /// The direction's chart.
    pub chart: IoChart,
}

/// Resolved I/O band layout (measure-then-paint, the BA4 grammar): every
/// anchor the painter consumes, with the degenerate-rect guards already
/// applied so the painter stays dumb and the contract stays testable.
#[derive(Debug, Clone, PartialEq)]
pub struct IoLayout {
    /// Section-title baseline + rule y.
    pub header_cy: f32,
    pub rule_y: f32,
    /// Window-busy peak meta (right-anchored on the header row).
    pub busy_meta: String,
    /// The READ row.
    pub read: IoSeriesLayout,
    /// The WRITE row.
    pub write: IoSeriesLayout,
}

/// Window peak of one direction's rate (bytes/sec).
fn peak_of(samples: &[DiskIoSample], pick: fn(&DiskIoSample) -> f64) -> f64 {
    samples.iter().map(|s| pick(s).max(0.0)).fold(0.0, f64::max)
}

/// Window peak of the busy percentage.
fn busy_peak(samples: &[DiskIoSample]) -> f64 {
    peak_of(samples, |s| s.busy_pct)
}

/// PA5 DD-4: `true` for an all-zero window — the trace is then an explicit
/// flat-baseline glyph with an in-band `NO ACTIVITY` tag, never a hairline
/// the viewer has to interpret.
fn is_flat(samples: &[DiskIoSample], pick: fn(&DiskIoSample) -> f64) -> bool {
    !samples.is_empty() && peak_of(samples, pick) <= 0.0
}

/// The right-anchored meta for one direction: `NO DATA` without samples,
/// `FLAT 0 MB/s · NO ACTIVITY` for an all-zero window, else the honest
/// `NOW <rate> · PK <rate>` pair (r2 grammar, decimal bytes via
/// [`format::format_rate_bytes`]).
pub fn series_meta(samples: &[DiskIoSample], pick: fn(&DiskIoSample) -> f64) -> String {
    let Some(last) = samples.last() else {
        return NO_DATA_META.to_owned();
    };
    let peak = peak_of(samples, pick);
    if peak <= 0.0 {
        return FLAT_META.to_owned();
    }
    // The r2 meta grammar: `NOW 96 MB/s · PK 412 MB/s` (the `/s` rides
    // the caller, matching [`format::format_rate`]'s convention).
    format!(
        "NOW {}/s · PK {}/s",
        format::format_rate_bytes(pick(last).max(0.0)),
        format::format_rate_bytes(peak)
    )
}

/// The window-busy meta: one grammar for every disk — the window peak
/// always reads `BUSY PK <n>%`, a quiet window included (`BUSY PK 0%`).
/// PA5 DD-1: the old `BUSY ~ 0%` variant broke the per-disk caption grammar.
pub fn busy_meta(samples: &[DiskIoSample]) -> String {
    format!("BUSY PK {}%", busy_peak(samples).round() as u32)
}

/// Maps one direction's samples onto the chart box (`chart`: plot edges,
/// top = the peak scale ceiling, bottom = the 0-rate baseline): x spreads
/// the ring evenly across the plot (oldest left → newest right), y scales
/// each series to its own window peak (`0` → all-zero flat baseline).
fn chart_for(samples: &[DiskIoSample], pick: fn(&DiskIoSample) -> f64, chart: Rect) -> IoChart {
    let n = samples.len();
    let mut grid_xs = Vec::with_capacity(GRID_FRACS.len());
    for frac in GRID_FRACS {
        grid_xs.push(chart.min.x + frac * chart.width());
    }
    let mut points = Vec::with_capacity(n);
    let mut now_dot = None;
    if n > 0 {
        let peak = peak_of(samples, pick);
        let h = chart.height();
        let denom = (n - 1).max(1) as f32;
        for (i, s) in samples.iter().enumerate() {
            let frac = if n > 1 { i as f32 / denom } else { 1.0 };
            let x = chart.min.x + frac * chart.width();
            let y = if peak > 0.0 {
                chart.max.y - (pick(s).max(0.0) / peak) as f32 * h
            } else {
                chart.max.y
            };
            points.push(Pos2::new(x, y));
        }
        now_dot = points.last().copied();
    }
    IoChart {
        top: chart.min.y,
        baseline: chart.max.y,
        grid_xs,
        points,
        now_dot,
    }
}

/// Resolves the full I/O band layout for `rect` (measure-then-paint).
pub fn io_layout(rect: Rect, samples: &[DiskIoSample]) -> IoLayout {
    let left = rect.min.x;
    let width = (rect.max.x - left).max(0.0);
    // Fixed chrome: rule + both chart leads + pad (captions live in-band).
    let chrome = HEADER_RULE_Y + READ_LEAD + WRITE_GAP + BOTTOM_PAD;
    let avail = rect.height() - chrome;
    // The slack splits evenly between the two charts, capped at the r2
    // proportion ceiling; a short band compresses (never overflows).
    let chart_h = if avail <= 0.0 {
        0.0
    } else {
        (avail / 2.0).min(CHART_MAX_H)
    };
    let read_top = rect.min.y + HEADER_RULE_Y + READ_LEAD;
    let read_baseline = read_top + chart_h;
    let write_top = read_baseline + WRITE_GAP;
    let write_baseline = write_top + chart_h;
    let read_box = Rect::from_min_max(
        Pos2::new(left, read_top),
        Pos2::new(left + width, read_baseline),
    );
    let write_box = Rect::from_min_max(
        Pos2::new(left, write_top),
        Pos2::new(left + width, write_baseline),
    );
    let cap_cy = |top: f32, chart_h: f32| top + CAP_INSET.min(chart_h * 0.5);
    IoLayout {
        header_cy: rect.min.y + HEADER_CY,
        rule_y: rect.min.y + HEADER_RULE_Y,
        busy_meta: busy_meta(samples),
        read: IoSeriesLayout {
            cap_cy: cap_cy(read_top, chart_h),
            meta: series_meta(samples, |s| s.read_bps),
            flat: is_flat(samples, |s| s.read_bps),
            chart: chart_for(samples, |s| s.read_bps, read_box),
        },
        write: IoSeriesLayout {
            cap_cy: cap_cy(write_top, chart_h),
            meta: series_meta(samples, |s| s.write_bps),
            flat: is_flat(samples, |s| s.write_bps),
            chart: chart_for(samples, |s| s.write_bps, write_box),
        },
    }
}

/// Paints the I/O band into `rect`. Pure painter code — the DD5 trigger
/// owns interactivity; a rect shorter than [`MIN_BAND_H`] paints nothing
/// (QW3: captions never spill past the band bottom into the footer).
pub fn paint_io(ui: &mut egui::Ui, rect: Rect, samples: &[DiskIoSample]) {
    if rect.height() < MIN_BAND_H {
        return;
    }
    let layout = io_layout(rect, samples);
    let painter = ui.painter();
    let ctx = ui.ctx();

    // Section header + rule + window-busy peak.
    label_node(ctx, HEADER_TITLE);
    painter.text(
        Pos2::new(rect.min.x, layout.header_cy),
        Align2::LEFT_CENTER,
        HEADER_TITLE,
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    label_node(ctx, &layout.busy_meta);
    painter.text(
        Pos2::new(rect.max.x, layout.header_cy),
        Align2::RIGHT_CENTER,
        &layout.busy_meta,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        layout.rule_y,
        Stroke::new(1.0, theme::HAIRLINE),
    );

    paint_series(ui, rect, &layout.read, "READ");
    paint_series(ui, rect, &layout.write, "WRITE");
}

/// One R/W row: gridlines + baseline, then the trace (fill, polyline, NOW
/// dot) — and last the in-band caption row (label left, meta right) so the
/// caption never floats between bands (PA5 DD-3).
fn paint_series(ui: &mut egui::Ui, rect: Rect, series: &IoSeriesLayout, label: &str) {
    let chart = &series.chart;
    // QW3: a zero-height chart (band at [`super::io::MIN_BAND_H`]) frames
    // nothing — gridlines/baselines/`NO ACTIVITY` tag would land on the
    // caption row, so the row degrades to caption + meta alone.
    let framed = chart.baseline - chart.top > 0.0;
    if framed {
        let painter = ui.painter();
        for x in &chart.grid_xs {
            painter.vline(
                *x,
                chart.top..=chart.baseline,
                Stroke::new(1.0, theme::HAIRLINE),
            );
        }
        painter.hline(
            (rect.min.x)..=(rect.max.x),
            chart.baseline,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
        );
    }
    if series.flat {
        // PA5 DD-4: the explicit flat-baseline glyph (dim, never a glowing
        // white "live" line) + the dim in-band `NO ACTIVITY` tag.
        if framed && chart.has_trace() {
            ui.painter().add(Shape::line(
                chart.points.clone(),
                Stroke::new(TRACE_STROKE, theme::INK_DIM),
            ));
        }
        if framed {
            label_node(ui.ctx(), NO_ACTIVITY_TAG);
            ui.painter().text(
                Pos2::new(rect.min.x + 6.0, (chart.top + chart.baseline) / 2.0),
                Align2::LEFT_CENTER,
                NO_ACTIVITY_TAG,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
    } else if framed && chart.has_trace() {
        // Area fill: one convex trapezoid per trace segment (shared vertical
        // edges, zero overlap) — an exact under-curve fill without relying on
        // convex-polygon tessellation for the non-convex outline.
        let fill = Color32::from_white_alpha(FILL_ALPHA);
        for pair in chart.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            ui.painter().add(Shape::convex_polygon(
                vec![
                    a,
                    b,
                    Pos2::new(b.x, chart.baseline),
                    Pos2::new(a.x, chart.baseline),
                ],
                fill,
                Stroke::NONE,
            ));
        }
        ui.painter().add(Shape::line(
            chart.points.clone(),
            Stroke::new(TRACE_STROKE, theme::PRIMARY),
        ));
        if let Some(dot) = chart.now_dot {
            ui.painter().circle_filled(dot, NOW_DOT_R, theme::PRIMARY);
        }
    }
    paint_cap_row(ui, rect, series, label);
}

/// The in-band top row: dim bold label left, right-anchored meta — painted
/// after the trace so the caption always reads (PA5 DD-3).
fn paint_cap_row(ui: &mut egui::Ui, rect: Rect, series: &IoSeriesLayout, label: &str) {
    let ctx = ui.ctx();
    label_node(ctx, label);
    ui.painter().text(
        Pos2::new(rect.min.x, series.cap_cy),
        Align2::LEFT_CENTER,
        label,
        theme::exo_bold(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    label_node(ctx, &series.meta);
    ui.painter().text(
        Pos2::new(rect.max.x, series.cap_cy),
        Align2::RIGHT_CENTER,
        &series.meta,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
}

/// Measures the band's natural height for the body split (chrome + two
/// base charts) — the layout resolver stretches charts up to
/// [`CHART_MAX_H`] inside a taller band, never past it.
pub fn min_band_h() -> f32 {
    HEADER_RULE_Y + READ_LEAD + WRITE_GAP + BOTTOM_PAD + 2.0 * BASE_CHART_H
}
