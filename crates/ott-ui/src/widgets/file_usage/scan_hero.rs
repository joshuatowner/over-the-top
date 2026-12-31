//! DF9: the unified top strip's scanning hero — the live `<bytes_seen>
//! GB SCANNED` run plus the honest approximate completion bar. The bar
//! only fires when the mount-root scan knows its statvfs denominator
//! (`PartitionInfo::used_bytes`, joined at open from the last good
//! deep-dive frame): the walked byte count and statvfs used diverge
//! (hardlinks, mid-walk deletes, reserved blocks), so the fill clamps to
//! 0.99 and the label carries `∼` — the walk never claims 100% before it
//! ends (E14 §3). No denominator → no bar, no percentage: the right-zone
//! sweep stays the indeterminate marker (E09 §5 rule 1 — never a guessed
//! zero). The terminal states never paint this hero (the strip settles
//! into the volume readout — [`super::partition::paint_inline`]).

use eframe::egui::{self, Align2, Pos2, Rect, Vec2};

use crate::{theme, widgets::processes};

use super::{gb1, label_node, partition, FileUsageState};

/// DF9: the honest approximate scan-completion percent — `bytes_seen`
/// over the mount-root scan's statvfs `used_bytes`, clamped to 0..=99
/// (the walk never claims completion before it ends, and walked bytes
/// diverge from statvfs used). `None` when the denominator is unknown or
/// zero — the bar hides rather than guessing (E09 §5 rule 1).
pub fn scan_progress_pct(bytes_seen: u64, used_bytes: u64) -> Option<u8> {
    if used_bytes == 0 {
        return None;
    }
    let frac = (bytes_seen as f64 / used_bytes as f64).clamp(0.0, 0.99);
    Some((frac * 100.0).round() as u8)
}

/// DF9: paints the scanning hero run from `x0` on the strip centerline
/// `cy` — `<bytes_seen> GB SCANNED` bold white, then (denominator known)
/// the completion bar in the volume bar's seat geometry with a `∼<pct>%`
/// label. Returns the x after the run (+ [`partition::PART_GAP`], so the
/// counters land clear of it).
pub fn paint_scanning_hero(
    ctx: &egui::Context,
    painter: &egui::Painter,
    x0: f32,
    cy: f32,
    state: &FileUsageState,
) -> f32 {
    let seen = state.progress().map(|p| p.bytes_seen).unwrap_or(0);
    let hero = format!("{} GB SCANNED", gb1(seen));
    label_node(ctx, &hero);
    let font = theme::exo_bold(theme::TITLE_SIZE);
    painter.text(
        Pos2::new(x0, cy),
        Align2::LEFT_CENTER,
        &hero,
        font.clone(),
        theme::PRIMARY,
    );
    let x = x0 + processes::measure(ctx, font, &hero) + partition::PART_GAP;
    let Some(info) = state.partition() else {
        return x;
    };
    let Some(pct) = scan_progress_pct(seen, info.used_bytes) else {
        return x;
    };
    // The volume bar's seat geometry; white fill — a scan estimate has no
    // critical tier (the red discipline belongs to the volume story).
    let track = Rect::from_min_size(
        Pos2::new(x, cy - partition::PART_BAR_H / 2.0),
        Vec2::new(partition::PART_BAR_W, partition::PART_BAR_H),
    );
    painter.rect_filled(track, theme::RADIUS_SHARP, theme::GUIDE_SECONDARY);
    let fill = Rect::from_min_size(
        track.min,
        Vec2::new(track.width() * (pct as f32 / 100.0), track.height()),
    );
    painter.rect_filled(fill, theme::RADIUS_SHARP, theme::PRIMARY);
    let pct_s = format!("∼{pct}%");
    label_node(ctx, &pct_s);
    let pct_font = theme::exo(theme::LABEL_SIZE);
    painter.text(
        Pos2::new(x + partition::PART_BAR_W + partition::PART_GAP, cy),
        Align2::LEFT_CENTER,
        &pct_s,
        pct_font.clone(),
        theme::INK_SUB,
    );
    x + partition::PART_BAR_W
        + 2.0 * partition::PART_GAP
        + processes::measure(ctx, pct_font, &pct_s)
}
