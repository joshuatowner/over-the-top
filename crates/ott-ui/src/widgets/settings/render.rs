//! S4: the settings form renderer — painter-drawn D3 control grammar over
//! the pure [`super::layout`] geometry.
//!
//! Controls follow the D3 README tokens: `#808080` labels, `[-] [value] [+]`
//! steppers with `#444` stroke boxes (red `#c40606` when invalid), caret
//! boxes for the interface / window-mode selectors, real `egui::TextEdit`
//! target fields and the v1 button band (`RESET DEFAULTS` stroke, `SAVE`
//! white-inverted, disabled while any field is invalid). The GPU strip has
//! no toggle — its visibility follows the runtime provider probe; only the
//! GPU poll cadence is editable here.
//!
//! DF10: the interface selector is a real dropdown — the caret box toggles
//! the [`super::popup`] menu (the window-mode selector keeps click-to-cycle).

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{theme, widgets::processes};

use super::{field_error, field_value, Field, SettingsState};

use super::layout::FieldRects;

/// Section rule under section titles `#AAAAAA` (the D2 / settings head rule).
const SECTION_RULE: Color32 = Color32::from_gray(170);
/// Field-label ink `#808080` (the ledger key tier).
pub(super) const KEY_INK: Color32 = theme::CPU_DIVIDER;
const VALUE_INK: Color32 = theme::PRIMARY;
/// Reserved error accent `#c40606` (v1 `$error`).
const ERROR: Color32 = theme::ERROR;
/// Disabled-ink `#5C5C5C`.
const DISABLED_INK: Color32 = theme::INK_DIM;
/// Stepper step sizes: 100ms for intervals, 10 for the sample ring, 1 for
/// the FU1 depth fields.
pub const STEP_MS: i64 = 100;
pub const STEP_SAMPLES: i64 = 10;
pub const STEP_DEPTH: i64 = 1;
/// Selector labels in [`ott_core::DetailWindowMode`] variant order.
pub const MODE_LABELS: [&str; 4] = ["Auto", "Inline Modal", "Inline Full", "Native Window"];

/// Renders the settings form inside `rect` (a detail-shell content rect).
/// Pure presentation + interaction; the app owns open/close and live apply.
/// PA10: the `geo_view` install state drives the `GEOIP DATABASE` row; its
/// DOWNLOAD/UPDATE trigger is reported through `geo_action`.
pub fn render_settings(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut SettingsState,
    geo_view: &crate::widgets::geo_install::GeoDbView,
    geo_action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let geo = super::layout::layout(rect);
    // QW8b/M2: the banner band owns the content's top row; the four section
    // titles start below it (DISPLAY rides the left column, FILE the right).
    section(ui, Pos2::new(rect.min.x, geo.top), geo.col_w, "POLLING");
    section(ui, Pos2::new(geo.rx, geo.top), geo.col_w, "NETWORK");
    section(ui, geo.display_title, geo.col_w, "DISPLAY");
    section(ui, geo.file_title, geo.col_w, "FILE");
    paint_steppers(ui, state, &geo);
    // DF10: the selector toggles the dropdown (the raw `"default"` reads as
    // `Auto (default)`); the popup itself rides the very end of the flow.
    paint_select(
        ui,
        &geo.interface,
        "INTERFACE",
        super::popup::interface_label(&state.draft.network_interface),
    );
    if clicked(ui, geo.interface, true) {
        state.interface_popup_open = !state.interface_popup_open;
    }
    paint_select(
        ui,
        &geo.mode,
        "WINDOW MODE",
        MODE_LABELS[state.draft.detail_window_mode as usize],
    );
    if clicked(ui, geo.mode, true) {
        state.cycle_mode();
    }
    // W1a: the CLOCK FORMAT toggle — click flips 12H ⇄ 24H (the same
    // selector grammar as WINDOW MODE).
    paint_select(
        ui,
        &geo.clock_format,
        "CLOCK FORMAT",
        if state.draft.clock_24h { "24H" } else { "12H" },
    );
    if clicked(ui, geo.clock_format, true) {
        state.cycle_clock_format();
    }
    paint_text_row(ui, &geo.ping, "PING TARGET", &mut state.draft.ping_target);
    paint_text_row(ui, &geo.web, "WEB URL TARGET", &mut state.draft.web_target);
    paint_path_row(ui, &geo.config_path, state);
    paint_geoip_row(ui, &geo, geo_view, geo_action);
    paint_band(ui, state, &geo);
    // DF10: the dropdown rides last — its click-away catcher is allocated
    // after every form control (it wins the hit tie) and its rows after the
    // catcher (they win theirs).
    if state.interface_popup_open {
        super::popup::paint_interface_popup(ui, state, &geo, rect);
    }
}

/// PA10: the `GEOIP DATABASE` row — label + the honest status line + the
/// sharp `DOWNLOAD`/`UPDATE` trigger (D3 stroke-box grammar; busy dims and
/// routes nothing) + the `DB-IP Lite · CC BY 4.0` attribution footnote.
fn paint_geoip_row(
    ui: &mut egui::Ui,
    geo: &super::layout::FieldRects,
    view: &crate::widgets::geo_install::GeoDbView,
    action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    // Trigger box: the row's right edge, row height tall (the D3 control
    // rhythm); hit-test first so the painted state reflects the click.
    let btn = Rect::from_min_size(
        Pos2::new(geo.geoip.max.x - GEO_BTN_W, geo.geoip.min.y),
        Vec2::new(GEO_BTN_W, geo.geoip.height()),
    );
    let enabled = !view.busy();
    if clicked(ui, btn, enabled) {
        *action = Some(crate::widgets::geo_install::GeoAction::Download);
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    // Label + status (the status truncates between the label and trigger).
    const LABEL: &str = "GEOIP DATABASE";
    label_node(&ctx, LABEL);
    painter.text(
        Pos2::new(geo.geoip.min.x, geo.geoip.center().y),
        Align2::LEFT_CENTER,
        LABEL,
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    let label_w = processes::measure(&ctx, theme::exo(theme::LABEL_SIZE), LABEL);
    let status = view.status_line();
    let font = theme::exo(theme::LABEL_SIZE);
    let avail = (btn.min.x - (geo.geoip.min.x + label_w + 12.0) - 12.0).max(40.0);
    let shown = processes::truncate(&ctx, &font, &status, avail);
    label_node(&ctx, &shown);
    painter.text(
        Pos2::new(geo.geoip.min.x + label_w + 12.0, geo.geoip.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        theme::INK_SUB,
    );
    // Trigger: RESET-DEFAULTS-style stroke box; the busy state dims the
    // frame + ink and never routes (the disabled-control contract).
    let (stroke, ink) = if enabled {
        (theme::SECONDARY, VALUE_INK)
    } else {
        (theme::GUIDE_SECONDARY, DISABLED_INK)
    };
    painter.rect_stroke(btn, 0.0, Stroke::new(1.0, stroke), StrokeKind::Middle);
    let label = view.settings_button_label();
    label_node(&ctx, label);
    painter.text(
        btn.center(),
        Align2::CENTER_CENTER,
        label,
        theme::exo(theme::LABEL_SIZE),
        ink,
    );
    // Attribution footnote (CC BY credit — pinned under the row).
    label_node(&ctx, ott_core::DB_IP_ATTRIBUTION);
    painter.text(
        geo.geoip_note,
        Align2::LEFT_CENTER,
        ott_core::DB_IP_ATTRIBUTION,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// PA10: the geo trigger box width (`DOWNLOAD` / `UPDATE` + padding).
/// `pub(super)`: the click test aims at its center.
pub(super) const GEO_BTN_W: f32 = 96.0;

/// One section title: bold white text over the `#AAA` rule.
fn section(ui: &egui::Ui, at: Pos2, width: f32, title: &str) {
    label_node(ui.ctx(), title);
    let painter = ui.painter();
    painter.text(
        at,
        Align2::LEFT_TOP,
        title,
        theme::exo_bold(theme::TITLE_SIZE),
        theme::PRIMARY,
    );
    painter.hline(
        (at.x)..=(at.x + width),
        at.y + 20.0,
        Stroke::new(1.0, SECTION_RULE),
    );
}

/// The seven stepper rows: label, clickable `[-]`/`[+]`, value box. Two
/// passes — hit-tests first, painting second — so the painter's immutable
/// borrow of `ui` never outlives a mutable `allocate_rect`. The GPU poll
/// interval stays editable regardless of GPU presence (the strip's
/// visibility is probe-driven, but the cadence is always configurable). The
/// FU1 File Usage depth steppers ride the FILE section (right column).
fn paint_steppers(ui: &mut egui::Ui, state: &mut SettingsState, geo: &FieldRects) {
    let rows = [
        (Field::Poll, "POLL INTERVAL", STEP_MS, geo.poll),
        (Field::History, "HISTORY SAMPLES", STEP_SAMPLES, geo.history),
        (Field::Memory, "MEMORY POLL INTERVAL", STEP_MS, geo.memory),
        (
            Field::Process,
            "PROCESS POLL INTERVAL",
            STEP_MS,
            geo.process,
        ),
        (Field::GpuPoll, "GPU POLL INTERVAL", STEP_MS, geo.gpu_poll),
        (
            Field::SunburstDepth,
            "SUNBURST DEPTH",
            STEP_DEPTH,
            geo.sunburst,
        ),
        (
            Field::TreemapDepth,
            "TREEMAP DEPTH",
            STEP_DEPTH,
            geo.treemap,
        ),
    ];
    for (field, _, step, row) in rows {
        if clicked(ui, row.minus, true) {
            state.step(field, -step);
        }
        if clicked(ui, row.plus, true) {
            state.step(field, step);
        }
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    for (field, label, _, row) in rows {
        let invalid = field_error(field, &state.draft).is_some();
        label_node(&ctx, label);
        painter.text(
            Pos2::new(row.label.min.x, row.label.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::exo(theme::LABEL_SIZE),
            KEY_INK,
        );
        paint_box(
            painter,
            row.value,
            &field_value(field, &state.draft),
            invalid,
            true,
        );
        paint_glyph(painter, row.minus, true, true);
        paint_glyph(painter, row.plus, false, true);
    }
}

/// Selector row: label + `#444` caret box (the caller wires the click).
fn paint_select(ui: &egui::Ui, box_rect: &Rect, label: &str, value: &str) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    label_node(&ctx, label);
    painter.text(
        Pos2::new(box_rect.min.x - 12.0, box_rect.center().y),
        Align2::RIGHT_CENTER,
        label,
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    paint_box(painter, *box_rect, value, false, true);
    // Caret pinned to the box's right edge (the centered value can reach
    // the middle: the VLM self-check caught the overlap there).
    let c = Pos2::new(box_rect.max.x - 14.0, box_rect.center().y);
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

/// Text row: label + real `egui::TextEdit` (child ui, `#444` frame) over
/// the draft string. Q5: egui's `TextEdit` already reports `CursorIcon::Text`
/// on hover (pinned by `controls_report_expected_cursor_icons`), so no
/// manual cursor hook is needed here.
pub(super) fn paint_text_row(ui: &mut egui::Ui, rect: &Rect, label: &str, value: &mut String) {
    label_node(ui.ctx(), label);
    ui.painter().text(
        Pos2::new(rect.min.x - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        label,
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    let mut child = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique(("settings_text_row", label)),
        egui::UiBuilder::new().max_rect(*rect),
    );
    child.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, theme::SECONDARY);
    child.add(egui::TextEdit::singleline(value).font(theme::exo(theme::LABEL_SIZE)));
}

/// Config-path readout (dim, truncated to the column).
fn paint_path_row(ui: &egui::Ui, rect: &Rect, state: &SettingsState) {
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    label_node(&ctx, "CONFIG PATH");
    painter.text(
        Pos2::new(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        "CONFIG PATH",
        theme::exo(theme::LABEL_SIZE),
        KEY_INK,
    );
    let path = state
        .path
        .as_ref()
        .map_or_else(|| "unavailable".to_owned(), |p| p.display().to_string());
    let font = theme::exo(theme::LABEL_SIZE);
    let shown = processes::truncate(&ctx, &font, &path, rect.width() - 130.0);
    label_node(&ctx, &shown);
    painter.text(
        Pos2::new(rect.max.x, rect.center().y),
        Align2::RIGHT_CENTER,
        &shown,
        font,
        theme::INK_SUB,
    );
}

/// Bottom band: banner / status line + RESET DEFAULTS + SAVE buttons.
/// Hit-tests first so the painted state reflects the clicked frame.
fn paint_band(ui: &mut egui::Ui, state: &mut SettingsState, geo: &FieldRects) {
    if clicked(ui, geo.reset, true) {
        state.reset_defaults();
    }
    let valid = state.errors().is_empty();
    // Q5: SAVE stays on the default cursor while any field is invalid
    // (disabled controls never allocate a hit area).
    if clicked(ui, geo.save, valid) {
        state.save();
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    // QW8b/M2: the banner reads as the form's top status row — left-aligned
    // on the content edge, directly above the sections it validates.
    if let Some((text, is_error)) = state.banner() {
        label_node(&ctx, &text);
        painter.text(
            Pos2::new(geo.banner.min.x, geo.banner.center().y),
            Align2::LEFT_CENTER,
            &text,
            theme::exo(theme::LABEL_SIZE),
            if is_error { ERROR } else { theme::INK_SUB },
        );
    }
    label_node(&ctx, "RESET DEFAULTS");
    painter.text(
        Pos2::new(geo.reset.center().x, geo.reset.center().y),
        Align2::CENTER_CENTER,
        "RESET DEFAULTS",
        theme::exo(theme::LABEL_SIZE),
        VALUE_INK,
    );
    painter.rect_stroke(
        geo.reset,
        0.0,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    let (fill, ink) = if valid {
        (Some(VALUE_INK), theme::BG)
    } else {
        (None, DISABLED_INK)
    };
    if let Some(fill) = fill {
        painter.rect_filled(geo.save, 0.0, fill);
    } else {
        painter.rect_stroke(
            geo.save,
            0.0,
            Stroke::new(1.0, theme::GUIDE_SECONDARY),
            StrokeKind::Middle,
        );
    }
    label_node(&ctx, "SAVE");
    painter.text(
        Pos2::new(geo.save.center().x, geo.save.center().y),
        Align2::CENTER_CENTER,
        "SAVE",
        theme::exo(theme::LABEL_SIZE),
        ink,
    );
}

/// Stroke-drawn control box: value text centered, `#444` stroke — red when
/// invalid, dimmed `#333`/`#808080` when disabled (D3 stepper states).
pub(super) fn paint_box(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    invalid: bool,
    enabled: bool,
) {
    let stroke = if invalid {
        ERROR
    } else if enabled {
        theme::SECONDARY
    } else {
        theme::GUIDE_SECONDARY
    };
    let ink = if invalid {
        ERROR
    } else if enabled {
        VALUE_INK
    } else {
        KEY_INK
    };
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, stroke), StrokeKind::Middle);
    label_node(painter.ctx(), text);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::exo(theme::LABEL_SIZE),
        ink,
    );
}

/// Stroke-drawn `−` / `+` glyph inside a stepper square (font-independent,
/// like the shell's ✕).
pub(super) fn paint_glyph(painter: &egui::Painter, rect: Rect, minus: bool, enabled: bool) {
    let stroke = Stroke::new(
        1.5,
        if enabled {
            theme::SECONDARY
        } else {
            theme::GUIDE_SECONDARY
        },
    );
    let c = rect.center();
    let d = 6.0;
    painter.line_segment([c + Vec2::new(-d, 0.0), c + Vec2::new(d, 0.0)], stroke);
    if !minus {
        painter.line_segment([c + Vec2::new(0.0, -d), c + Vec2::new(0.0, d)], stroke);
    }
}

/// One primary-click hit area over an absolute rect: hover shows the
/// pointing-hand cursor (Q5). Disabled controls allocate no hit area and
/// keep the default cursor.
pub(super) fn clicked(ui: &mut egui::Ui, rect: Rect, enabled: bool) -> bool {
    if !enabled {
        return false;
    }
    ui.allocate_rect(rect, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Registers painter-only text as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (same pattern as the other widgets, T4).
pub(super) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("settings_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}
