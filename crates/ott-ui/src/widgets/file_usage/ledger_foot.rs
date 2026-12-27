//! QW8b line-budget split: the FU ledger's footnote stack (copy feedback /
//! hardlink story / `+N MORE ROWS` drop-guard / SUM line) and the pinned
//! read-only footer band. Moved out of [`super::ledger`] verbatim; the
//! ledger re-exports the public resolvers so its surface stays put.

use eframe::egui::{Align2, Pos2, Rect, Stroke};

use crate::{theme, widgets::processes};

use super::chrome::copy_note_line;
use super::ledger::{FOOTER, FOOTER_H, FOOTNOTE_LEAD, FOOTNOTE_PITCH, ROWS_DROPPED, ROW_PAD_X};
use super::{gb1, label_node, FileUsageState, ScanState};

/// Footnotes: the copy feedback (while fresh) or the hardlink story, then
/// the sum-check line (r2 grammar), plus the drop-guard note.
pub(super) fn paint_footnotes(
    ui: &mut egui::Ui,
    rect: Rect,
    rows: (f32, usize),
    state: &FileUsageState,
    now: f64,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let (rows_bottom, dropped) = rows;
    let mut y = rows_bottom + FOOTNOTE_LEAD;
    let first = match copy_note_line(state, now) {
        Some(fresh) => Some(fresh),
        None => linked_note(state),
    };
    let lines: Vec<String> = first
        .into_iter()
        .chain((dropped > 0).then(|| format!("+{dropped} {ROWS_DROPPED}")))
        .chain(std::iter::once(sum_line(state)))
        .collect();
    let font = theme::exo(theme::MICRO_SIZE);
    let max_w = rect.width() - 2.0 * ROW_PAD_X;
    for line in lines {
        let line = processes::truncate(ctx, &font, &line, max_w);
        label_node(ctx, &line);
        painter.text(
            Pos2::new(rect.min.x + ROW_PAD_X, y),
            Align2::LEFT_CENTER,
            &line,
            font.clone(),
            theme::INK_DIM,
        );
        y += FOOTNOTE_PITCH;
    }
}

/// The hardlink footnote (PA5 FU-4: tightened off the r2 copy, which
/// ellipsized mid-token — the per-path story stands in the stats-band note);
/// `None` when the ledger holds no twin pair.
pub fn linked_note(state: &FileUsageState) -> Option<String> {
    let files = state.top_files();
    for (i, f) in files.iter().enumerate() {
        let stem = file_stem(&f.path);
        let twins: Vec<&ott_core::TopFile> = files[i + 1..]
            .iter()
            .filter(|o| file_stem(&o.path) == stem)
            .collect();
        if twins.is_empty() {
            continue;
        }
        let dirs: Vec<String> = std::iter::once(parent_dir(&f.path))
            .chain(twins.iter().map(|o| parent_dir(&o.path)))
            .collect();
        return Some(format!(
            "LINKED · {} {} GB IN {} · DEDUP OFF",
            stem,
            gb1(f.size_bytes),
            dirs.join(" + ")
        ));
    }
    None
}

/// The path's final component, upper-cased (the r2 `UBUNTU.ISO` grammar).
fn file_stem(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_uppercase()
}

/// The path's parent component, upper-cased (`ROOT` at the top level).
fn parent_dir(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(parent, _)| parent.rsplit('/').next().unwrap_or(parent).to_uppercase())
        .unwrap_or_else(|| "ROOT".to_owned())
}

/// The sum-check footnote: `SUM · 52.3+31.0+… = 128.0 GB` over the current
/// directory's non-boundary children (r2 grammar).
pub fn sum_line(state: &FileUsageState) -> String {
    let scanning = matches!(state.state(), ScanState::Scanning);
    let tilde = if scanning { "~" } else { "" };
    let terms: Vec<String> = state
        .children()
        .iter()
        .filter_map(|&i| state.node(i))
        .filter(|n| !n.flags.contains(ott_core::NodeFlags::MOUNT_BOUNDARY))
        .map(|n| format!("{tilde}{}", gb1(n.size_bytes)))
        .collect();
    let total = state
        .node(state.current())
        .map(|n| n.size_bytes)
        .unwrap_or(0);
    // PA5 FU-1: the running total carries `~` while the walk is in flight.
    format!("SUM · {} = {tilde}{} GB", terms.join("+"), gb1(total))
}

/// The pinned read-only footer band (rule + dim micro line).
pub(super) fn paint_footer(ui: &mut egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let top = rect.max.y - FOOTER_H;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        top,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    label_node(ctx, FOOTER);
    painter.text(
        Pos2::new(rect.min.x + ROW_PAD_X, top + FOOTER_H / 2.0),
        Align2::LEFT_CENTER,
        FOOTER,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}
