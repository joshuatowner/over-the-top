//! QW8b line-budget split: the ledger's only surviving footnote — the
//! fresh `COPIED · <path>` row-action feedback. FU2 stripped the r2 cruft
//! (sum-check line, hardlink `LINKED … DEDUP OFF` note, `+N MORE ROWS —
//! WIDEN VIEWPORT` drop guard) and the pinned read-only footer band; the
//! action feedback stays.

use eframe::egui::{Align2, Pos2, Rect};

use crate::{theme, widgets::processes};

use super::chrome::copy_note_line;
use super::ledger::{FOOTNOTE_LEAD, ROW_PAD_X};
use super::{label_node, FileUsageState};

/// The copy-feedback line (`COPIED · <path>`) while fresh, in the dim micro
/// grammar one lead below the last row; nothing paints when no copy is
/// recent (the reserve band below the rows stays plain gutter).
pub(super) fn paint_footnotes(
    ui: &mut egui::Ui,
    rect: Rect,
    rows_bottom: f32,
    state: &FileUsageState,
    now: f64,
) {
    let Some(line) = copy_note_line(state, now) else {
        return;
    };
    let font = theme::exo(theme::MICRO_SIZE);
    let max_w = rect.width() - 2.0 * ROW_PAD_X;
    let line = processes::truncate(ui.ctx(), &font, &line, max_w);
    label_node(ui.ctx(), &line);
    ui.painter().text(
        Pos2::new(rect.min.x + ROW_PAD_X, rows_bottom + FOOTNOTE_LEAD),
        Align2::LEFT_CENTER,
        &line,
        font,
        theme::INK_DIM,
    );
}
