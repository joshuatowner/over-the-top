//! S2: the ledger's row painters — one painter per [`RowKind`] (the numeric
//! text boxes, the interface dropdown, the ping/web targets, the two
//! segmented toggles, the config-path readout and the GeoIP trigger), plus
//! the per-row dirty probe behind the 4×4 white square.
//!
//! Strict OTT monochrome discipline: `#2B2B2B` input fill, `#4D4D4D` idle /
//! `#FFFFFF` focused / `#c40606` invalid border, sharp 0px corners, Exo
//! faces. The callers ([`super::render`]'s row loop) hand over the control
//! rect already shifted by the live scroll offset.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use crate::{
    theme,
    widgets::{detail_shell::segmented_toggle, processes},
};

use super::{
    controls::{mode_segment, paint_input_fill, paint_text_box_border, CLOCK_OPTS, MODE_OPTS},
    layout::RowKind,
    popup, Field, SettingsState,
};

/// PA10: the geo trigger box width (`DOWNLOAD` / `UPDATE` + padding).
/// `pub(super)`: the click test aims at its center.
pub(super) const GEO_BTN_W: f32 = 96.0;

/// S2: the per-row dirty probe — the 4×4 white square rides every row
/// whose draft value differs from the loaded base.
pub(super) fn row_dirty(state: &SettingsState, kind: RowKind) -> bool {
    let (d, b) = (&state.draft, state.base());
    match kind {
        RowKind::Numeric(field) => field.get(d) != field.get(b),
        RowKind::Interface => d.network_interface != b.network_interface,
        RowKind::Ping => d.ping_target != b.ping_target,
        RowKind::Web => d.web_target != b.web_target,
        RowKind::Mode => d.detail_window_mode != b.detail_window_mode,
        RowKind::Clock => d.clock_24h != b.clock_24h,
        RowKind::ConfigPath | RowKind::GeoIp => false,
    }
}

/// The numeric rows: the `#2B2B2B` bed + the frameless `TextEdit` bound to
/// the typed buffer + the focus/invalid border + the dim `MS` suffix. A
/// valid typed value mirrors into the draft on the change frame; a bad
/// buffer keeps the last-good value and raises the inline error.
pub(super) fn paint_numeric_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    control: Rect,
    field: Field,
    state: &mut SettingsState,
) {
    {
        let painter = ui.painter();
        paint_input_fill(painter, control);
    }
    let invalid = super::buffer_error(field, &state.numeric).is_some()
        || super::field_error(field, &state.draft).is_some();
    let resp =
        super::controls::add_text_box(ui, field.key(), control, state.numeric.get_mut(field));
    let focused = resp.has_focus();
    if resp.changed() {
        state.commit_numeric(field);
    }
    let painter = ui.painter();
    paint_text_box_border(painter, control, focused, invalid);
    if field.is_ms() {
        super::render::label_node(ctx, "MS");
        painter.text(
            Pos2::new(control.max.x - 8.0, control.center().y),
            Align2::RIGHT_CENTER,
            "MS",
            theme::exo(theme::MICRO_SIZE),
            super::controls::UNIT_INK,
        );
    }
}

/// The interface row: the sharp selector box (value + caret) — the click
/// toggles the dropdown ([`super::popup`]); the popup rides the scroll
/// closure's end.
pub(super) fn paint_interface_row(ui: &mut egui::Ui, control: Rect, state: &mut SettingsState) {
    if super::render::clicked(ui, control, true) {
        state.interface_popup_open = !state.interface_popup_open;
        if state.interface_popup_open {
            state.popup_scroll = 0.0;
        }
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    paint_input_fill(painter, control);
    paint_text_box_border(painter, control, state.interface_popup_open, false);
    let value = popup::interface_label(&state.draft.network_interface);
    super::render::label_node(&ctx, value);
    let value_font = theme::exo(super::controls::VALUE_SIZE);
    painter.text(
        Pos2::new(control.min.x + 8.0, control.center().y),
        Align2::LEFT_CENTER,
        processes::truncate(&ctx, &value_font, value, control.width() - 30.0),
        value_font,
        theme::INK_PRIMARY,
    );
    // The caret pinned to the box's right edge (the dropdown affordance —
    // the segmented toggles carry none).
    let c = Pos2::new(control.max.x - 14.0, control.center().y);
    let d = 4.0;
    let caret = Stroke::new(1.5, theme::SECONDARY);
    painter.line_segment(
        [c + Vec2::new(-d, -2.0), c + Vec2::new(d + 2.0, -2.0)],
        caret,
    );
    painter.line_segment(
        [c + Vec2::new(d + 2.0, -2.0), c + Vec2::new(d - 2.0, 3.0)],
        caret,
    );
}

/// The text-target rows (ping / web): the frameless `TextEdit` bound to the
/// draft string directly (the empty-target validation rides the footer).
pub(super) fn paint_target_row(
    ui: &mut egui::Ui,
    control: Rect,
    kind: RowKind,
    state: &mut SettingsState,
) {
    {
        let painter = ui.painter();
        paint_input_fill(painter, control);
    }
    let value = match kind {
        RowKind::Ping => &mut state.draft.ping_target,
        _ => &mut state.draft.web_target,
    };
    let invalid = value.trim().is_empty();
    let resp = super::controls::add_text_box(ui, kind.label(), control, value);
    let painter = ui.painter();
    paint_text_box_border(painter, control, resp.has_focus(), invalid);
}

/// The WINDOW MODE row: the real `AUTO | INLINE | WINDOW` segmented toggle.
pub(super) fn paint_mode_row(ui: &mut egui::Ui, control: Rect, state: &mut SettingsState) {
    let resp = segmented_toggle(
        ui,
        control,
        &MODE_OPTS,
        mode_segment(state.draft.detail_window_mode),
    );
    if let Some(index) = resp.clicked {
        state.pick_mode_segment(index);
    }
}

/// The CLOCK FORMAT row: the real `12H | 24H` segmented toggle.
pub(super) fn paint_clock_row(ui: &mut egui::Ui, control: Rect, state: &mut SettingsState) {
    let resp = segmented_toggle(ui, control, &CLOCK_OPTS, usize::from(state.draft.clock_24h));
    if let Some(index) = resp.clicked {
        state.set_clock_24h(index == 1);
    }
}

/// The config-path readout: label + the dim right-aligned truncated path
/// (not editable — the platform path).
pub(super) fn paint_path_readout(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    control: Rect,
    label_rect: Rect,
    state: &SettingsState,
) {
    let path = state
        .path_display()
        .unwrap_or_else(|| "unavailable".to_owned());
    let avail = (control.width() + (label_rect.max.x - control.min.x)).max(40.0);
    let font = theme::exo(theme::MICRO_SIZE);
    let shown = processes::truncate(ctx, &font, &path, avail);
    super::render::label_node(ctx, &shown);
    ui.painter().text(
        Pos2::new(control.max.x, control.center().y),
        Align2::RIGHT_CENTER,
        &shown,
        font,
        theme::INK_SUB,
    );
}

/// PA10: the `GEOIP DATABASE` row — the honest status line between the
/// label and the sharp `DOWNLOAD`/`UPDATE` trigger (busy dims and routes
/// nothing) + the `DB-IP Lite · CC BY 4.0` attribution footnote.
#[allow(clippy::too_many_arguments)] // the `paint_numeric_row` precedent
pub(super) fn paint_geoip_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    control: Rect,
    cy: f32,
    view: &crate::widgets::geo_install::GeoDbView,
    action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    let btn = Rect::from_min_size(
        Pos2::new(control.max.x - GEO_BTN_W, control.min.y),
        Vec2::new(GEO_BTN_W, control.height()),
    );
    let enabled = !view.busy();
    if super::render::clicked(ui, btn, enabled) {
        *action = Some(crate::widgets::geo_install::GeoAction::Download);
    }
    let painter = ui.painter();
    let status = view.status_line();
    let label_w = processes::measure(ctx, theme::exo(theme::TAG_SIZE), "GEOIP DATABASE");
    let avail = (btn.min.x - (control.min.x + label_w + 12.0) - 12.0).max(40.0);
    let font = theme::exo(theme::MICRO_SIZE);
    let shown = processes::truncate(ctx, &font, &status, avail);
    super::render::label_node(ctx, &shown);
    painter.text(
        Pos2::new(control.min.x + label_w + 12.0, cy),
        Align2::LEFT_CENTER,
        shown,
        font,
        theme::INK_SUB,
    );
    let (stroke, ink) = if enabled {
        (theme::SECONDARY, theme::INK_PRIMARY)
    } else {
        (theme::GUIDE_SECONDARY, theme::INK_DIM)
    };
    painter.rect_stroke(
        btn,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Middle,
    );
    let label = view.settings_button_label();
    super::render::label_node(ctx, label);
    painter.text(
        btn.center(),
        Align2::CENTER_CENTER,
        label,
        theme::exo(theme::MICRO_SIZE),
        ink,
    );
    // Attribution footnote (CC BY credit — pinned under the row).
    super::render::label_node(ctx, ott_core::DB_IP_ATTRIBUTION);
    painter.text(
        Pos2::new(control.min.x, cy + 13.0),
        Align2::LEFT_CENTER,
        ott_core::DB_IP_ATTRIBUTION,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}
