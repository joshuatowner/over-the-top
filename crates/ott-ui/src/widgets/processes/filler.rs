//! QW8b line-budget split: the tray's scroll/filler seams — the dim filler
//! hairline grammar (with the N2 cap + `…` end-cap), the N1 scroll-edge row
//! fade and the O2 virtualization window. Moved out of [`super`] verbatim;
//! re-exported there so every call site stays put.

use eframe::egui::{Color32, Pos2, Rect};

use super::ROW_HEIGHT;

/// QW8b/N2: cap on the dim filler hairlines below a ledger list. A short
/// list ruled end-to-end (8+ empty slots in the tray) read as missing
/// content, so the filler stops after this many slots and the
/// [`ledger_filler_end_cap`] `…` announces the ledger's end instead.
pub const FILLER_MAX_RULES: usize = 4;

/// V-6/V-7: y positions of the dim filler hairlines below a ledger list —
/// one per row pitch from the first hypothetical empty row down to the panel
/// bottom (capped at [`FILLER_MAX_RULES`], QW8b/N2), empty once the real
/// rows fill or overflow the tray. The dim `HAIRLINE` tone keeps them
/// clearly below the real `#444` separators: ruled empty slots, never ghost
/// data.
pub fn ledger_filler_rule_ys(rect: Rect, legend_height: f32, rows: usize) -> Vec<f32> {
    let mut ys = Vec::new();
    let mut row = rows as f32 + 1.0;
    loop {
        let y = rect.min.y + legend_height + row * ROW_HEIGHT - 0.5;
        if y > rect.max.y - 0.5 || ys.len() == FILLER_MAX_RULES {
            return ys;
        }
        ys.push(y);
        row += 1.0;
    }
}

/// QW8b/N2: y of the dim `…` end-cap slot — `Some` only when the capped
/// filler actually dropped slots (the tray still has room below the last
/// rule). The cap + end-cap pair keeps a short list reading as a finished
/// ledger instead of a field of phantom rows.
pub fn ledger_filler_end_cap(rect: Rect, legend_height: f32, rows: usize) -> Option<f32> {
    let rules = ledger_filler_rule_ys(rect, legend_height, rows);
    if rules.len() < FILLER_MAX_RULES {
        return None;
    }
    // The cap dropped a slot only when one more rule would have fit below
    // the last capped one; the first dropped slot's center carries the `…`.
    let last = *rules.last()?;
    (last + ROW_HEIGHT - 0.5 <= rect.max.y - 0.5).then_some(last + ROW_HEIGHT / 2.0)
}

/// QW8b/N1: visible fraction of a scroll row at the viewport's bottom edge —
/// 1.0 for a fully visible row, fading toward the clip edge for the partial
/// row the virtualization window includes. Fading the partial row's glyphs
/// (instead of slicing them mid-glyph at the clip edge) reads as a scroll
/// affordance rather than a clip defect.
pub fn row_fade(clip_max_y: f32, row_min_y: f32) -> f32 {
    ((clip_max_y - row_min_y) / ROW_HEIGHT).clamp(0.0, 1.0)
}

/// QW8b/N1: `color` with its alpha scaled by the scroll-row fade (1.0 =
/// opaque, untouched). Shared by the row text runs so a partial row fades
/// as one glyph field.
pub(super) fn faded_ink(color: Color32, fade: f32) -> Color32 {
    if fade >= 1.0 {
        color
    } else {
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (color.a() as f32 * fade) as u8,
        )
    }
}

/// O2 virtualization window (REDRAW_AUDIT §3.1): the row indices whose
/// [y, y + ROW_HEIGHT) band intersects the scroll viewport. The clip rect
/// is the viewport (screen space) and `origin` (the scroll content origin,
/// `ui.max_rect().min`) shifts with the scroll offset; floor/ceil include
/// partially visible edge rows. Shared by the painter and the unit tests.
pub(super) fn visible_row_window(
    clip: Rect,
    origin: Pos2,
    row_count: usize,
) -> std::ops::Range<usize> {
    let first = (((clip.min.y - origin.y) / ROW_HEIGHT).floor().max(0.0)) as usize;
    let last = ((((clip.max.y - origin.y) / ROW_HEIGHT).ceil()).max(0.0)) as usize;
    let first = first.min(row_count);
    first..last.clamp(first, row_count)
}
