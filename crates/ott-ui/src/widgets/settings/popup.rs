//! DF10: the Settings network-interface dropdown — the monochrome HUD popup
//! that replaces the click-to-cycle selector button.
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

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{theme, widgets::processes};

use super::layout::{interface_popup, FieldRects};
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

/// DF10: paints the open dropdown over the form: the `Esc` close, the
/// click-away catcher, the row hit tests (select + close) and the panel.
/// Two passes — hit-tests first, painting second (the house discipline: the
/// painter's immutable borrow of `ui` never outlives a mutable one).
pub(super) fn paint_interface_popup(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    geo: &FieldRects,
    content: Rect,
) {
    // Esc closes the dropdown (the app routes the key here first so the
    // shell stays open — DF10's priority contract; this guard also keeps the
    // widget self-contained for any host that paints it directly).
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.interface_popup_open = false;
        return;
    }
    // The click-away catcher: the whole surface swallows clicks while the
    // dropdown is open (the rows, allocated after it, win the hit tie — the
    // alerts drawer's absorber pattern). No hover cursor: the catcher is
    // invisible chrome, not a control.
    let outside = ui.allocate_rect(ui.max_rect(), Sense::click());
    let popup = interface_popup(geo.interface, state.interfaces.len(), content);
    // Hit tests first: one click target at a time (egui arbitrates a single
    // `clicked` widget per frame), so the row select and the catcher close
    // never both fire.
    let mut rows = Vec::with_capacity(popup.items.len());
    let mut clicked_row = None;
    for (i, item) in popup.items.iter().enumerate() {
        let resp = ui
            .allocate_rect(*item, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let name = state.interfaces.get(i).map(String::as_str).unwrap_or("");
        rows.push((resp.hovered(), name == state.draft.network_interface));
        if resp.clicked() {
            clicked_row = Some(i);
        }
    }
    if let Some(name) = clicked_row.and_then(|i| state.interfaces.get(i).cloned()) {
        state.select_interface(&name);
    } else if outside.clicked() {
        state.interface_popup_open = false;
    }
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
    for (i, item) in popup.items.iter().enumerate() {
        let Some(name) = state.interfaces.get(i) else {
            continue;
        };
        let (hovered, selected) = rows[i];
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
