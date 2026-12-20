//! Memory & Swap widget: segmented RAM / Swap usage bars, 60-sample rolling
//! history bars, and `Used / Total GiB` + `%` readouts. Monochrome (T7):
//! RAM renders in `PRIMARY` white, Swap in the `GUIDE_PRIMARY` gray tier;
//! the full v1 block-matrix redesign lands in T9. When swap is absent
//! (`swap_total == 0`) the swap row degrades gracefully to `No Swap` / `0%`.

use eframe::egui::accesskit;
use eframe::egui::{self, Color32, FontId, Rect, Vec2};
use ott_core::{MemorySnapshot, RingBuffer};

use crate::{format, theme};

/// Number of samples retained in the history ring.
pub const HISTORY_SAMPLES: usize = 60;
/// Usage fraction considered "high". The v1 monochrome palette has no alert
/// hue — the alert tier collapses to `PRIMARY` white until the T9 memory
/// redesign restores v1's white/mid-gray/free-cell gradient tiers.
pub const ALERT_THRESHOLD: f32 = 0.90;
/// Track color behind the bars.
const TRACK: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);

/// Rolling RAM + Swap usage history for the widget.
///
/// Kept outside the draw function so history persists across frames. The
/// **app** pushes a sample only when a new telemetry snapshot arrives (never
/// on plain repaints); painting is read-only.
#[derive(Debug, Clone)]
pub struct MemoryHistory {
    ram: RingBuffer<f32>,
    swap: RingBuffer<f32>,
}

impl Default for MemoryHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryHistory {
    /// Create an empty history.
    pub fn new() -> Self {
        Self {
            ram: RingBuffer::with_capacity(HISTORY_SAMPLES),
            swap: RingBuffer::with_capacity(HISTORY_SAMPLES),
        }
    }

    /// RAM fraction (0.0..=1.0) of the latest snapshot.
    pub fn ram_fraction(snapshot: &MemorySnapshot) -> f32 {
        fraction(snapshot.used, snapshot.total)
    }

    /// Swap fraction (0.0..=1.0) of the latest snapshot (0 when no swap).
    pub fn swap_fraction(snapshot: &MemorySnapshot) -> f32 {
        fraction(snapshot.swap_used, snapshot.swap_total)
    }

    /// Push one RAM/Swap sample pair.
    pub fn push(&mut self, snapshot: &MemorySnapshot) {
        self.ram.push(Self::ram_fraction(snapshot).clamp(0.0, 1.0));
        self.swap
            .push(Self::swap_fraction(snapshot).clamp(0.0, 1.0));
    }

    /// Number of RAM samples currently buffered.
    pub fn ram_sample_count(&self) -> usize {
        self.ram.len()
    }

    /// Number of swap samples currently buffered.
    pub fn swap_sample_count(&self) -> usize {
        self.swap.len()
    }

    /// RAM history samples (oldest → newest). Copies out; cheap (≤60 f32).
    pub fn ram_samples(&self) -> Vec<f32> {
        self.ram.iter().copied().collect()
    }

    /// Swap history samples (oldest → newest). Copies out; cheap (≤60 f32).
    pub fn swap_samples(&self) -> Vec<f32> {
        self.swap.iter().copied().collect()
    }
}

/// Safe used/total fraction (0 when total is 0).
fn fraction(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// Bar fill color: above the alert threshold the accent collapses to
/// `PRIMARY` white — the monochrome palette has no alert hue (T7).
fn usage_color(fraction: f32, accent: Color32) -> Color32 {
    if fraction > ALERT_THRESHOLD {
        theme::PRIMARY
    } else {
        accent
    }
}

/// Paint the Memory & Swap widget content into `rect`. The rect is the
/// widget's full lattice rect — v1 widgets are borderless floaters (§3.3),
/// so no frame chrome is drawn around them. Read-only w.r.t. history: the
/// caller pushes new samples when fresh telemetry arrives.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: &MemorySnapshot,
    history: &MemoryHistory,
) {
    let ram_frac = MemoryHistory::ram_fraction(snapshot);
    let swap_frac = MemoryHistory::swap_fraction(snapshot);
    let ram_text = readout_text(snapshot);

    // Register the whole readout as one labeled node so headless semantic
    // assertions and assistive tech see it.
    ctx.accesskit_node_builder(egui::Id::unique("memory_readout"), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(ram_text.clone());
    });

    let pad = 12.0;
    let mut y = rect.min.y + pad;

    // RAM section: label + % line, segmented bar, then history bars.
    y = paint_section(
        ctx,
        painter,
        rect,
        y,
        "RAM",
        ram_frac,
        theme::PRIMARY,
        snapshot,
        &history.ram_samples(),
    );
    y += 6.0;
    paint_section(
        ctx,
        painter,
        rect,
        y,
        "SWAP",
        swap_frac,
        theme::GUIDE_PRIMARY,
        snapshot,
        &history.swap_samples(),
    );
}

/// Paint one RAM or SWAP section starting at `y`; returns the y after it.
#[allow(clippy::too_many_arguments)]
fn paint_section(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    mut y: f32,
    label: &str,
    fraction: f32,
    accent: Color32,
    snapshot: &MemorySnapshot,
    samples: &[f32],
) -> f32 {
    let pad = 12.0;
    let row_width = (rect.width() - 2.0 * pad).max(1.0);

    let (used_text, total_text) = section_bytes(label, snapshot);
    let pct = format::format_percent(fraction);

    // Label (left) + used/total GiB and % (right).
    let label_color = if label == "SWAP" && snapshot.swap_total == 0 {
        Color32::from_rgb(0x66, 0x66, 0x66)
    } else {
        theme::PRIMARY
    };
    painter.text(
        egui::pos2(rect.min.x + pad, y),
        egui::Align2::LEFT_CENTER,
        label.to_string(),
        FontId::proportional(13.0),
        accent,
    );
    let right = format!("{used_text} / {total_text}  {pct}");
    painter.text(
        egui::pos2(rect.max.x - pad, y),
        egui::Align2::RIGHT_CENTER,
        right,
        FontId::proportional(13.0),
        label_color,
    );

    y += 12.0;

    // Segmented usage bar: one cell per 1% (max 100 cells) with 2px gaps.
    const CELLS: usize = 100;
    let cell_w = (row_width - (CELLS as f32 - 1.0) * 2.0) / CELLS as f32;
    let filled = (fraction * CELLS as f32).round() as usize;
    let bar_color = usage_color(fraction, accent);
    for i in 0..CELLS {
        let x0 = rect.min.x + pad + i as f32 * (cell_w + 2.0);
        let cell = Rect::from_min_size(egui::pos2(x0, y), Vec2::new(cell_w.max(1.0), 10.0));
        painter.rect_filled(cell, 0.0, if i < filled { bar_color } else { TRACK });
    }

    y += 10.0 + 6.0;

    // History bars: newest on the right, height ∝ usage fraction.
    let hist_height = (rect.max.y - y - pad).max(4.0);
    let n = samples.len().max(HISTORY_SAMPLES);
    let bar_w = (row_width / n as f32).max(1.0);
    for (i, s) in samples.iter().enumerate() {
        // Anchor right so the newest sample ends at the right edge.
        let x0 = rect.max.x - pad - (samples.len() - i) as f32 * bar_w;
        let h = (*s * hist_height).max(1.0);
        let cell = Rect::from_min_size(
            egui::pos2(x0, y + hist_height - h),
            Vec2::new((bar_w - 1.0).max(1.0), h),
        );
        painter.rect_filled(cell, 0.0, usage_color(*s, accent).gamma_multiply(0.8));
    }

    // Per-section a11y label.
    let id = egui::Id::unique(("memory_section_readout", label, pct.clone()));
    ctx.accesskit_node_builder(id, |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(format!("{label} {used_text} / {total_text} {pct}"));
    });

    y + hist_height
}

/// `(used, total)` GiB strings for a section; `0.00 GiB` for absent swap.
fn section_bytes(label: &str, snapshot: &MemorySnapshot) -> (String, String) {
    match label {
        "RAM" => (
            format::format_bytes_gib(snapshot.used),
            format::format_bytes_gib(snapshot.total),
        ),
        _ if snapshot.swap_total == 0 => (format::format_bytes_gib(0), "No Swap".to_string()),
        _ => (
            format::format_bytes_gib(snapshot.swap_used),
            format::format_bytes_gib(snapshot.swap_total),
        ),
    }
}

/// The full human-readable RAM readout line (used for the a11y summary node).
fn readout_text(snapshot: &MemorySnapshot) -> String {
    let ram_frac = MemoryHistory::ram_fraction(snapshot);
    let swap_frac = MemoryHistory::swap_fraction(snapshot);
    let (ram_used, ram_total) = section_bytes("RAM", snapshot);
    let (swap_used, swap_total) = section_bytes("SWAP", snapshot);
    format!(
        "MEMORY RAM {ram_used} / {ram_total} {} SWAP {swap_used} / {swap_total} {}",
        format::format_percent(ram_frac),
        if snapshot.swap_total == 0 {
            "No Swap 0%".to_string()
        } else {
            format::format_percent(swap_frac)
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(used: u64, total: u64, swap_used: u64, swap_total: u64) -> MemorySnapshot {
        MemorySnapshot {
            total,
            used,
            available: total.saturating_sub(used),
            active: used / 2,
            buffcache: used / 4,
            swap_total,
            swap_used,
        }
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn fractions_and_history_order() {
        let mut h = MemoryHistory::new();
        h.push(&snap(8 * GIB, 16 * GIB, GIB, 4 * GIB));
        h.push(&snap(4 * GIB, 16 * GIB, 2 * GIB, 4 * GIB));
        assert_eq!(h.ram_samples(), vec![0.5, 0.25]);
        assert_eq!(h.swap_samples(), vec![0.25, 0.5]);
    }

    #[test]
    fn zero_swap_reads_as_zero() {
        let s = snap(GIB, 16 * GIB, 0, 0);
        assert_eq!(MemoryHistory::swap_fraction(&s), 0.0);
        let (used, total) = section_bytes("SWAP", &s);
        assert_eq!(used, "0.00 GiB");
        assert_eq!(total, "No Swap");
        assert!(readout_text(&s).contains("No Swap"));
    }

    #[test]
    fn history_caps_at_sixty_samples() {
        let mut h = MemoryHistory::new();
        for i in 0..100 {
            h.push(&snap((i % 16) * GIB, 16 * GIB, 0, 4 * GIB));
        }
        assert_eq!(h.ram_samples().len(), HISTORY_SAMPLES);
        assert_eq!(h.swap_samples().len(), HISTORY_SAMPLES);
    }

    #[test]
    fn usage_color_collapses_alert_to_white() {
        assert_eq!(usage_color(0.5, theme::PRIMARY), theme::PRIMARY);
        assert_eq!(usage_color(0.90, theme::PRIMARY), theme::PRIMARY);
        // Above the alert threshold the accent is overridden by PRIMARY.
        assert_eq!(usage_color(0.95, theme::GUIDE_PRIMARY), theme::PRIMARY);
    }
}
