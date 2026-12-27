//! WF2 `b1` SIGNAL card: the last-PPDU signal hero number + the derived
//! AVG / SNR / NOISE rows + the 60-sample dBm sparkline (grayscale ramp
//! only — `#c40606` never fires in this lane). Pure geometry helpers are
//! unit-testable without a GPU.

use std::collections::VecDeque;

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::net_wifi::WifiRadio;

use super::{label_node, theme, CAP_H, PAD_X};
use crate::widgets::processes;

/// Sparkline x-axis label band height.
const XAXIS_H: f32 = 14.0;
/// Left gutter for the dBm axis labels.
const AXIS_W: f32 = 30.0;
/// The hero number's face size (the CPU-dial precedent: hero readouts
/// scale outside the shared type ramp).
const HERO: f32 = 34.0;

/// The derived SNR (dB) of one signal/noise pair, or `None` when either
/// side is missing (never a fabricated SNR).
pub(super) fn snr_dbm(signal_dbm: Option<i8>, noise_dbm: Option<i8>) -> Option<i16> {
    match (signal_dbm, noise_dbm) {
        (Some(s), Some(n)) => (s as i16).checked_sub(n as i16),
        _ => None,
    }
}

/// The history mean (the `SIGNAL_AVG` fallback when the driver reports
/// none); `None` on an empty ring.
pub(super) fn history_avg(history: &VecDeque<i8>) -> Option<f64> {
    if history.is_empty() {
        return None;
    }
    let sum: i32 = history.iter().map(|&s| s as i32).sum();
    Some(sum as f64 / history.len() as f64)
}

/// The sparkline's y-range: `[min, max]` of the ring widened to at least
/// a 10 dBm span and padded 3 dBm top/bottom (a single-sample ring still
/// plots a readable band).
pub(super) fn spark_range(history: &VecDeque<i8>) -> (f32, f32) {
    let mut min = i8::MAX;
    let mut max = i8::MIN;
    for &s in history {
        min = min.min(s);
        max = max.max(s);
    }
    let lo = (min as f32 - 3.0).min(max as f32 - 10.0);
    let hi = (max as f32 + 3.0).max(min as f32 + 10.0);
    (lo, hi)
}

/// The x-axis start label: `60 s` on a full ring, else the sample count
/// (never a fake 60 s window).
pub(super) fn start_label(samples: usize) -> String {
    if samples >= 60 {
        "60 s".to_owned()
    } else {
        format!("{samples} SAMPLES")
    }
}

/// The signal noise floor: the survey row on the association channel
/// (the `GET_SURVEY` entry matching the association frequency).
fn survey_noise(radio: &WifiRadio) -> Option<i8> {
    let freq = radio.association.as_ref()?.freq_mhz?;
    radio
        .survey
        .iter()
        .find(|e| e.freq_mhz == freq)
        .and_then(|e| e.noise_dbm)
}

/// Paints the SIGNAL card: hero `NOW` number + AVG/SNR/NOISE rows + the
/// sparkline with its dBm axis (an empty ring degrades to the dim
/// `NO SIGNAL HISTORY YET` note — never a flat fake line).
pub(super) fn paint_signal(
    ui: &mut egui::Ui,
    rect: Rect,
    radio: &WifiRadio,
    history: &VecDeque<i8>,
) {
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        egui::StrokeKind::Inside,
    );
    let top = paint_head(ui, rect, radio, history);
    paint_sparkline(ui, rect, history, top.max(rect.min.y + CAP_H + 44.0));
}

/// The SIGNAL card's head: caption rule + hero `NOW` number + the derived
/// AVG / SNR / NOISE rows (right-aligned). Returns the y the sparkline's
/// plot band should start below.
fn paint_head(ui: &mut egui::Ui, rect: Rect, radio: &WifiRadio, history: &VecDeque<i8>) -> f32 {
    let ctx = ui.ctx();
    let title = "SIGNAL — STA_INFO_SIGNAL (u8 dBm · LAST PPDU)";
    label_node(ctx, title);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, rect.min.y + CAP_H / 2.0),
        Align2::LEFT_CENTER,
        title,
        theme::exo(theme::CAP_SIZE),
        theme::INK_SUB,
    );
    ui.painter().hline(
        (rect.min.x + 1.0)..=(rect.max.x - 1.0),
        rect.min.y + CAP_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    let stats = radio.station.as_ref();
    let now = stats.and_then(|s| s.signal_dbm);
    // The hero NOW number + its unit caption.
    let hero_y = rect.min.y + CAP_H + 26.0;
    let now_label = now.map(|s| s.to_string()).unwrap_or_else(|| "—".to_owned());
    label_node(ctx, &now_label);
    let hero_font = theme::exo(HERO);
    let now_w = processes::measure(ctx, hero_font.clone(), &now_label);
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X, hero_y),
        Align2::LEFT_CENTER,
        &now_label,
        hero_font,
        if now.is_some() {
            theme::INK_PRIMARY
        } else {
            theme::INK_SUB
        },
    );
    ui.painter().text(
        Pos2::new(rect.min.x + PAD_X + now_w + 8.0, hero_y + 8.0),
        Align2::LEFT_CENTER,
        "dBm NOW",
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
    // The derived rows, right-aligned under the caption rule.
    let noise = survey_noise(radio);
    let avg = stats
        .and_then(|s| s.signal_avg_dbm)
        .map(|s| s as f64)
        .or_else(|| history_avg(history));
    let mut lines: Vec<String> = Vec::new();
    if let Some(avg) = avg {
        lines.push(format!("AVG {avg:.1} dBm SIGNAL_AVG"));
    }
    if let Some(v) = snr_dbm(now, noise) {
        lines.push(format!("SNR {v} dB (DERIVED: SIG−NOISE)"));
    }
    if let Some(n) = noise {
        lines.push(format!("NOISE {n} dBm · GET_SURVEY"));
    }
    // The derived rows stack top-right (the `b1` grammar): every row stays
    // right-anchored at the panel edge — never a leftward shrink that would
    // collide with the hero number.
    let micro = theme::exo(theme::MICRO_SIZE);
    let mut row_y = rect.min.y + CAP_H + 12.0;
    for line in &lines {
        label_node(ctx, line);
        ui.painter().text(
            Pos2::new(rect.max.x - PAD_X, row_y),
            Align2::RIGHT_CENTER,
            line,
            micro.clone(),
            theme::INK_PRIMARY,
        );
        row_y += 14.0;
    }
    hero_y + HERO
}

/// The sparkline plot band: dBm gridlines + axis labels + the polyline,
/// stacked below the hero band and above the pinned x-axis labels.
fn paint_sparkline(ui: &mut egui::Ui, rect: Rect, history: &VecDeque<i8>, top: f32) {
    let ctx = ui.ctx();
    let plot_top = top + 8.0;
    let plot_bottom = (rect.max.y - XAXIS_H - 2.0).max(plot_top + 20.0);
    let plot = Rect::from_min_size(
        Pos2::new(rect.min.x + PAD_X + AXIS_W, plot_top),
        Vec2::new(
            (rect.width() - 2.0 * PAD_X - AXIS_W).max(0.0),
            (plot_bottom - plot_top).max(0.0),
        ),
    );
    if history.is_empty() || plot.width() <= 0.0 || plot.height() <= 0.0 {
        label_node(ctx, "NO SIGNAL HISTORY YET");
        ui.painter().text(
            plot.center(),
            Align2::CENTER_CENTER,
            "NO SIGNAL HISTORY YET",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    let (lo, hi) = spark_range(history);
    // Three dBm gridlines + their axis labels.
    for frac in [0.0, 0.5, 1.0] {
        let y = plot.min.y + frac * plot.height();
        let label = format!("{:.0}", hi - frac * (hi - lo));
        label_node(ctx, &label);
        ui.painter().hline(
            plot.min.x..=plot.max.x,
            y,
            Stroke::new(1.0, theme::GUIDE_SECONDARY),
        );
        ui.painter().text(
            Pos2::new(plot.min.x - 4.0, y),
            Align2::RIGHT_CENTER,
            &label,
            theme::exo(theme::CAP_SIZE),
            theme::INK_DIM,
        );
    }
    // The polyline: oldest → newest, x even across the plot band.
    let n = history.len();
    let x_of = |i: usize| plot.min.x + plot.width() * (i as f32 / (n - 1).max(1) as f32);
    let y_of = |dbm: f32| plot.min.y + (hi - dbm) / (hi - lo) * plot.height();
    let points: Vec<Pos2> = history
        .iter()
        .enumerate()
        .map(|(i, &s)| Pos2::new(x_of(i), y_of(s as f32)))
        .collect();
    for pair in points.windows(2) {
        ui.painter()
            .line(vec![pair[0], pair[1]], Stroke::new(1.5, theme::INK_PRIMARY));
    }
    // The x-axis labels: window start + NOW.
    let start = start_label(n);
    label_node(ctx, &start);
    ui.painter().text(
        Pos2::new(plot.min.x, rect.max.y - XAXIS_H / 2.0),
        Align2::LEFT_CENTER,
        &start,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
    ui.painter().text(
        Pos2::new(plot.max.x, rect.max.y - XAXIS_H / 2.0),
        Align2::RIGHT_CENTER,
        "NOW",
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}
