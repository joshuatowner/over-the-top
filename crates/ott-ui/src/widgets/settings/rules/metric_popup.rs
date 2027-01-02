//! AL5/S3: the metric selector's dropdown — the draft band's metric box
//! opens it; the panel clamps into the editor rect (flipping above the
//! selector when it cannot fit below) and an overflowing row stack scrolls
//! inside the panel (the wheel over the panel owns the rows while the table
//! freezes behind it) — all 21 metrics never escape off-screen.
//!
//! Grammar (the interface dropdown's discipline — [`super::super::popup`]):
//! the click-away catcher is allocated after every other control (it wins
//! the hit tie), the rows after the catcher (they win theirs); the panel
//! seats under the selector box carrying the sharp +4/+4 shadow over the
//! `#242424` body, closed by the crisp 1px `#2B2B2B` inside border. The
//! selected row carries the primary ink over the selected-surface fill.
//! `Esc` closes the popup (the app layer routes the key here first — the
//! [`popup_esc_priority`](super::super::popup_esc_priority) seam — so the
//! shell's own `Esc` handling never fires while the dropdown owns it).

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use super::super::layout;
use super::super::render::label_node;
use super::super::SettingsState;
use super::render::EditorGeo;
use super::METRICS;
use crate::{theme, widgets::processes};

/// S3: paints the open metric dropdown over the frozen editor: the `Esc`
/// close, the wheel-driven row scroll, the click-away catcher, the row hit
/// tests (pick + close) and the clamped panel. Two passes — hit-tests
/// first, painting second (the house discipline).
pub(super) fn paint_metric_popup(
    ui: &mut egui::Ui,
    rect: Rect,
    geo: &EditorGeo,
    state: &mut SettingsState,
) {
    // Esc closes the dropdown (the app routes the key here first so the
    // shell stays open; this guard also keeps the widget self-contained).
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.rules_editor.metric_popup_open = false;
        return;
    }
    let Some(draft_geo) = geo.draft.as_ref() else {
        return;
    };
    // The wheel over the panel scrolls the row stack (the table's own
    // scroll freezes while the dropdown owns the input). The clamp
    // boundary is the WHOLE editor rect (not the table viewport): the
    // selector box rides the draft band below the viewport, so the floating
    // panel may cover the table + band — it seats above/below the box and
    // never escapes the editor.
    let anchor = draft_geo.metric_box;
    let panel = layout::dropdown_panel(
        anchor,
        METRICS.len(),
        rect,
        state.rules_editor.metric_popup_scroll,
    );
    if ui.rect_contains_pointer(panel.panel) {
        let delta = ui.input(|i| i.smooth_scroll_delta().y);
        if delta != 0.0 {
            state.rules_editor.metric_popup_scroll -= delta;
        }
    }
    // Re-derive with the clamped scroll so the rows ride it this frame.
    let panel = layout::dropdown_panel(
        anchor,
        METRICS.len(),
        rect,
        state.rules_editor.metric_popup_scroll,
    );
    // The click-away catcher: the whole editor rect swallows clicks while
    // the dropdown is open (the rows, allocated after it, win the hit tie).
    // No hover cursor: the catcher is invisible chrome, not a control.
    let outside = ui.allocate_rect(rect, Sense::click());
    // Hit tests first: one click target at a time (egui arbitrates a single
    // `clicked` widget per frame), so the row pick and the catcher close
    // never both fire.
    let selected = state
        .rules_editor
        .draft
        .as_ref()
        .map(|d| d.metric)
        .unwrap_or(METRICS[0]);
    let mut rows = Vec::with_capacity(panel.items.len());
    let mut clicked_row = None;
    for &(index, item) in &panel.items {
        let resp = ui
            .allocate_rect(item, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        rows.push((resp.hovered(), METRICS[index] == selected));
        if resp.clicked() {
            clicked_row = Some(index);
        }
    }
    if let Some(index) = clicked_row {
        state.rules_editor.pick_metric(METRICS[index]);
        state.rules_editor.metric_popup_open = false;
        state.rules_editor.metric_popup_scroll = 0.0;
    } else if outside.clicked() {
        state.rules_editor.metric_popup_open = false;
    }
    paint_panel(ui, &panel, &rows);
}

/// The paint pass: the panel (shadow + body + inside border) and the rows
/// (hover wash / selected fill, primary-vs-dim ink).
fn paint_panel(ui: &egui::Ui, panel: &layout::DropdownPanel, rows: &[(bool, bool)]) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    // The panel: the sharp drop shadow (+4/+4, black 28%), the exact-BG
    // body and the crisp 1px `#2B2B2B` inside border.
    painter.rect_filled(
        Rect::from_min_size(panel.panel.min + Vec2::new(4.0, 4.0), panel.panel.size()),
        theme::RADIUS_SHARP,
        Color32::from_black_alpha(71),
    );
    painter.rect_filled(panel.panel, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        panel.panel,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_TERTIARY),
        StrokeKind::Inside,
    );
    // The rows: hover wash over the selected-surface fill, primary ink on
    // hover/selected, dim ink at rest.
    let font = theme::exo(theme::LABEL_SIZE);
    for ((index, item), &(hovered, is_selected)) in panel.items.iter().zip(rows) {
        let name = METRICS[*index].display_name();
        let fill = if hovered {
            Some(processes::over(theme::BG, 0.1))
        } else if is_selected {
            Some(theme::CARD_SELECTED)
        } else {
            None
        };
        if let Some(fill) = fill {
            painter.rect_filled(*item, theme::RADIUS_SHARP, fill);
        }
        let ink = if hovered || is_selected {
            theme::PRIMARY
        } else {
            theme::INK_SUB
        };
        let shown = processes::truncate(&ctx, &font, name, item.width() - 16.0);
        label_node(&ctx, &shown);
        painter.text(
            Pos2::new(item.min.x + 8.0, item.center().y),
            Align2::LEFT_CENTER,
            &shown,
            font.clone(),
            ink,
        );
    }
}
