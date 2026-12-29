//! FUP2 unified top strip's volume half: the mounted volume's real used/
//! total capacity painted INLINE (`182.4 GB / 256.0 GB · [bar] · 71%`), fed
//! by the app layer from the last good deep-dive frame's statvfs join. The
//! story hides entirely when the volume stats are unknown (the strip falls
//! back to the scanned-GB hero — never a guessed zero), and `#c40606` fires
//! on the pct readout + bar fill only at the ≥90% critical tier (the house
//! red discipline).

use eframe::egui::{self, Align2, Pos2, Rect, Vec2};

use crate::{theme, widgets::processes};

use super::{gb1, label_node, FileUsageState};

/// Usage bar track width (px).
pub const PART_BAR_W: f32 = 240.0;
/// Usage bar track height (px).
pub const PART_BAR_H: f32 = 6.0;
/// Gap between the strip's text elements and around the bar.
pub const PART_GAP: f32 = 12.0;
/// Critical tier: ≥90% used arms the red pct + bar fill.
pub const PART_CRIT_PCT: u8 = 90;

/// The mounted volume's real capacity story (FU2): used/total bytes off the
/// statvfs join the app samples from the last good deep-dive frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PartitionInfo {
    /// Used bytes (df-style, reserved blocks excluded).
    pub used_bytes: u64,
    /// Capacity bytes.
    pub total_bytes: u64,
}

/// Rounded used-percent (`0..=100`); `None` when the capacity is unknown —
/// the story hides rather than guessing (E09 §5 rule 1).
pub fn partition_pct(info: &PartitionInfo) -> Option<u8> {
    if info.total_bytes == 0 {
        return None;
    }
    let pct = (info.used_bytes as f64 / info.total_bytes as f64) * 100.0;
    Some(pct.round().clamp(0.0, 100.0) as u8)
}

/// FUP2: paints the volume story inline into the unified top strip —
/// `182.4 GB / 256.0 GB · [bar] · 71%` left-to-right from `x` on the strip
/// centerline `cy` — and returns the x after the pct readout (plus
/// [`PART_GAP`], so the counters land clear of it). `None` when the volume
/// stats are unknown or degenerate: the caller falls back to the scanned-GB
/// hero (never a guessed zero, E09 §5 rule 1).
pub fn paint_inline(
    ctx: &egui::Context,
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    state: &FileUsageState,
) -> Option<f32> {
    let info = state.partition()?;
    let pct = partition_pct(&info)?;
    let used = format!("{} GB", gb1(info.used_bytes));
    let total = format!("/ {} GB", gb1(info.total_bytes));
    let pct_s = format!("{pct}%");
    let crit = pct >= PART_CRIT_PCT;
    let mut x = x;
    for (text, font, ink) in [
        (used, theme::exo_bold(theme::TITLE_SIZE), theme::PRIMARY),
        (total, theme::exo(theme::LABEL_SIZE), theme::INK_DIM),
    ] {
        let w = processes::measure(ctx, font.clone(), &text);
        label_node(ctx, &text);
        painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &text, font, ink);
        x += w + PART_GAP;
    }
    // Track + used fill: white below the critical tier, `#c40606` at ≥90%.
    let track = Rect::from_min_size(
        Pos2::new(x, cy - PART_BAR_H / 2.0),
        Vec2::new(PART_BAR_W, PART_BAR_H),
    );
    painter.rect_filled(track, theme::RADIUS_SHARP, theme::GUIDE_SECONDARY);
    let fill = if crit { theme::ERROR } else { theme::PRIMARY };
    let filled = Rect::from_min_size(
        track.min,
        Vec2::new(track.width() * (pct as f32 / 100.0), track.height()),
    );
    painter.rect_filled(filled, theme::RADIUS_SHARP, fill);
    let pct_font = theme::exo(theme::LABEL_SIZE);
    let pct_w = processes::measure(ctx, pct_font.clone(), &pct_s);
    label_node(ctx, &pct_s);
    painter.text(
        Pos2::new(x + PART_BAR_W + PART_GAP, cy),
        Align2::LEFT_CENTER,
        &pct_s,
        pct_font,
        if crit { theme::ERROR } else { theme::PRIMARY },
    );
    Some(x + PART_BAR_W + 2.0 * PART_GAP + pct_w)
}
