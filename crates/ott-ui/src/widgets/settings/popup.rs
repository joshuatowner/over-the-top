//! DF10/S2: the Settings network-interface dropdown — the monochrome HUD
//! popup that replaces the click-to-cycle selector button.
//!
//! Grammar (the alerts drawer's T9 dropdown discipline): the click-away
//! catcher is allocated after every form control (it wins the hit tie), the
//! rows after the catcher (they win theirs); the panel seats under the
//! selector box carrying the drawer's sharp +4/+4 shadow over the `#242424`
//! body, closed by the crisp 1 px `#2B2B2B` inside border. The selected row
//! carries the primary ink over the selected-surface fill; hovering lifts an
//! idle row to primary over the v1 wash. `Esc` closes the popup — the app
//! layer routes the key here first ([`super::popup_esc_priority`]) so the
//! shell's own `Esc` handling never fires while the dropdown owns it.
//!
//! S2: the panel clamps into the ledger viewport (flipping above when it
//! cannot fit below), and an overflowing row stack scrolls inside the panel
//! (the wheel over the panel owns the rows while the ledger freezes behind
//! it) — a dozen interfaces never escape off-screen.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{theme, widgets::processes};

use super::layout::{self, DropdownPanel, LedgerRects, RowKind};
use super::render::label_node;
use super::SettingsState;

/// DF10: the selector's display label — the internal `"default"` reads as
/// `Auto (default)` in the closed box and in the dropdown rows alike.
pub(super) fn interface_label(name: &str) -> &str {
    if name == "default" {
        "Auto (default)"
    } else {
        name
    }
}

/// DF10/S2: paints the open dropdown over the frozen ledger: the `Esc`
/// close, the wheel-driven row scroll, the click-away catcher, the row hit
/// tests (select + close) and the clamped panel. Two passes — hit-tests
/// first, painting second (the house discipline: the painter's immutable
/// borrow of `ui` never outlives a mutable one).
pub(super) fn paint_interface_popup(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    geo: &LedgerRects,
    dy: f32,
) {
    // Esc closes the dropdown (the app routes the key here first so the
    // shell stays open — DF10's priority contract; this guard also keeps the
    // widget self-contained for any host that paints it directly).
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.interface_popup_open = false;
        return;
    }
    // The anchor: the interface row's control box at its scrolled position.
    let anchor = geo
        .sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .find(|row| row.kind == RowKind::Interface)
        .map(|row| row.control.translate(Vec2::new(0.0, dy)))
        .unwrap_or(geo.body);
    // The wheel over the panel scrolls the row stack (the ledger's own
    // ScrollArea is frozen while the dropdown owns the input).
    let popup =
        layout::dropdown_panel(anchor, state.interfaces.len(), geo.body, state.popup_scroll);
    if ui.rect_contains_pointer(popup.panel) {
        let delta = ui.input(|i| i.smooth_scroll_delta().y);
        if delta != 0.0 {
            state.popup_scroll -= delta;
        }
    }
    // Re-derive with the clamped scroll so the rows ride it this frame.
    let popup =
        layout::dropdown_panel(anchor, state.interfaces.len(), geo.body, state.popup_scroll);
    // The click-away catcher: the ledger viewport swallows clicks while the
    // dropdown is open (the rows, allocated after it, win the hit tie — the
    // alerts drawer's absorber pattern). No hover cursor: the catcher is
    // invisible chrome, not a control.
    let outside = ui.allocate_rect(geo.body, Sense::click());
    // Hit tests first: one click target at a time (egui arbitrates a single
    // `clicked` widget per frame), so the row select and the catcher close
    // never both fire.
    let mut rows = Vec::with_capacity(popup.items.len());
    let mut clicked_row = None;
    for &(index, item) in &popup.items {
        let resp = ui
            .allocate_rect(item, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let name = state
            .interfaces
            .get(index)
            .map(String::as_str)
            .unwrap_or("");
        rows.push((resp.hovered(), name == state.draft.network_interface));
        if resp.clicked() {
            clicked_row = Some(index);
        }
    }
    if let Some(name) = clicked_row.and_then(|i| state.interfaces.get(i).cloned()) {
        state.select_interface(&name);
    } else if outside.clicked() {
        state.interface_popup_open = false;
    }
    paint_panel(ui, state, &popup, &rows);
}

/// The paint pass: the panel (shadow + body + inside border) and the rows
/// (hover wash / selected fill, primary-vs-dim ink, ellipsized names).
fn paint_panel(ui: &egui::Ui, state: &SettingsState, popup: &DropdownPanel, rows: &[(bool, bool)]) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    // The panel: the drawer's sharp drop shadow (+4/+4, black 28%), the
    // exact-BG body and the crisp 1 px `#2B2B2B` inside border (the M6
    // pixel-snapped stroke discipline — all four sides read exactly 1 px).
    painter.rect_filled(
        Rect::from_min_size(popup.panel.min + Vec2::new(4.0, 4.0), popup.panel.size()),
        theme::RADIUS_SHARP,
        Color32::from_black_alpha(71),
    );
    painter.rect_filled(popup.panel, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        popup.panel,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_TERTIARY),
        StrokeKind::Inside,
    );
    // The rows: hover wash over the selected-surface fill, primary ink on
    // hover/selected, dim ink at rest; long names ellipsize into the row.
    let font = theme::exo(theme::LABEL_SIZE);
    for ((index, item), &(hovered, selected)) in popup.items.iter().zip(rows) {
        let Some(name) = state.interfaces.get(*index) else {
            continue;
        };
        let fill = if hovered {
            Some(processes::over(theme::BG, 0.1))
        } else if selected {
            Some(theme::CARD_SELECTED)
        } else {
            None
        };
        if let Some(fill) = fill {
            painter.rect_filled(*item, theme::RADIUS_SHARP, fill);
        }
        let ink = if hovered || selected {
            theme::PRIMARY
        } else {
            theme::INK_SUB
        };
        let shown = processes::truncate(&ctx, &font, interface_label(name), item.width() - 16.0);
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
