//! S2: the settings shell renderer — the v4 blueprint grammar: the 150px
//! category rail, the single-column scrollable ledger (one 32px-pitch row
//! stack carrying every section) and the pinned footer band.
//!
//! Strict OTT monochrome discipline: `#242424` bg, `#2B2B2B` input fill,
//! `#4D4D4D` idle border, `#FFFFFF` focus border, `#c40606` ONLY for
//! validation errors, SHARP 0px corners ([`theme::RADIUS_SHARP`]), Exo
//! faces. Controls: plain frameless `TextEdit`s in our own sharp boxes
//! (no steppers, no scrub bars), real segmented toggles, the real interface
//! dropdown ([`super::popup`]).
//!
//! Split for the file-size gate: [`super::rows`] owns the row painters,
//! [`super::controls`] the control painters, [`super::layout`] the pure
//! geometry, [`super::popup`] the dropdown and [`super::rules`] the rule
//! editor.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};

use crate::{theme, widgets::processes};

use super::{
    controls::{paint_sharp_button, ButtonStyle},
    layout::{self, LedgerRects, RowKind},
    rows, SettingsCategory, SettingsState,
};

/// Stepper step sizes for [`SettingsState::step`] (the state-level nudge
/// API; the v4 form itself types directly — no steppers).
pub const STEP_MS: i64 = 100;
pub const STEP_SAMPLES: i64 = 10;
pub const STEP_DEPTH: i64 = 1;
/// Selector labels in [`ott_core::DetailWindowMode`] variant order (the
/// [`SettingsState::cycle_mode`] cycle).
pub const MODE_LABELS: [&str; 4] = ["Auto", "Inline Modal", "Inline Full", "Native Window"];

/// The ledger's section order — the rail's four form categories (the
/// `ALERT RULES` category swaps the whole view, it carries no section).
const SECTION_ORDER: [SettingsCategory; 4] = [
    SettingsCategory::Polling,
    SettingsCategory::Network,
    SettingsCategory::Display,
    SettingsCategory::File,
];

/// Renders the settings form (ledger + footer) inside `rect` (a
/// detail-shell content rect). The rail rides [`paint_rail`] (the shell
/// paints it for both views). Pure presentation + interaction; the app
/// owns open/close and live apply.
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
    let geo = layout::layout(rect);
    // A rail click's scroll request rides the next frame's offset override.
    let offset = state.take_scroll_target(&geo);
    paint_ledger(ui, &geo, state, offset, geo_view, geo_action);
    paint_footer(ui, &geo, state);
}

/// S2: the 150px left rail — the `CATEGORIES` caption, the five category
/// items (2px white accent bar on the active one, white hover feedback) and
/// the `#333333` rail/content divider. Clicking an item switches the view
/// (and requests the scroll-to-section for the form categories).
pub(super) fn paint_rail(ui: &mut egui::Ui, geo: &LedgerRects, state: &mut SettingsState) {
    // Hit pass: one click target per category (hover feeds the paint).
    let mut hovered = [false; 5];
    let mut picked = None;
    for (i, rect) in geo.rail_items.iter().enumerate() {
        let resp = ui
            .allocate_rect(*rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        hovered[i] = resp.hovered();
        if resp.clicked() {
            picked = Some(i);
        }
    }
    if let Some(i) = picked {
        state.pick_category(SettingsCategory::ALL[i]);
    }
    // Paint pass.
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    painter.vline(
        geo.rail_divider_x,
        geo.body.min.y..=geo.footer_line_y,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    label_node(&ctx, "CATEGORIES");
    painter.text(
        geo.rail_caption,
        Align2::LEFT_CENTER,
        "CATEGORIES",
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    for (i, cat) in SettingsCategory::ALL.iter().enumerate() {
        let rect = geo.rail_items[i];
        let active = state.category == *cat;
        if active {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.min.x, rect.center().y - layout::RAIL_ACCENT_H / 2.0),
                    Vec2::new(layout::RAIL_ACCENT_W, layout::RAIL_ACCENT_H),
                ),
                theme::RADIUS_SHARP,
                theme::PRIMARY,
            );
        }
        let ink = if active || hovered[i] {
            theme::PRIMARY
        } else {
            theme::INK_SUB
        };
        label_node(&ctx, cat.label());
        painter.text(
            Pos2::new(rect.min.x + 20.0, rect.center().y),
            Align2::LEFT_CENTER,
            cat.label(),
            theme::exo(theme::TAG_SIZE),
            ink,
        );
    }
}

/// The scrollable ledger: the body viewport hosts one `ScrollArea` carrying
/// the full row stack (the global-network ledger's pattern — the content
/// origin shifts with the scroll, hit rects and paint ride it). The open
/// interface dropdown owns the wheel (its row stack scrolls); the ledger
/// freezes behind it.
#[allow(clippy::too_many_arguments)]
fn paint_ledger(
    ui: &mut egui::Ui,
    geo: &LedgerRects,
    state: &mut SettingsState,
    offset: Option<f32>,
    geo_view: &crate::widgets::geo_install::GeoDbView,
    geo_action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    let mut body_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("settings_ledger"),
        // F4a: inherit the host's layer — a bare `Ui::new` drops under the
        // modal's active layer (the global-network ledger's lesson).
        egui::UiBuilder::new()
            .layer_id(ui.layer_id())
            .max_rect(geo.body),
    );
    body_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut area = egui::ScrollArea::vertical()
        .id_salt("settings_ledger")
        .content_margin(egui::Margin::ZERO)
        .animated(false);
    if state.interface_popup_open {
        area = area.scroll_source(egui::scroll_area::ScrollSource::NONE);
    }
    if let Some(offset) = offset {
        area = area.vertical_scroll_offset(offset);
    }
    area.show(&mut body_ui, |ui| {
        let origin = ui.max_rect().min;
        // Reserve the full row extent — painter-only rows never advance the
        // cursor, so without the anchor the viewport would size to zero and
        // never scroll (the sysinfo T25 anchor contract).
        ui.allocate_rect(
            Rect::from_min_size(origin, Vec2::new(geo.body.width(), geo.content_height)),
            Sense::empty(),
        );
        let dy = origin.y - geo.body.min.y;
        for (idx, section) in geo.sections.iter().enumerate() {
            paint_section(
                ui,
                geo,
                SECTION_ORDER[idx],
                section,
                dy,
                state,
                geo_view,
                geo_action,
            );
        }
        // DF10/S2: the dropdown rides last — its click-away catcher wins the
        // hit tie over the frozen ledger behind it.
        if state.interface_popup_open {
            super::popup::paint_interface_popup(ui, state, geo, dy);
        }
    });
}

/// One ledger section: the bold `#E8E8E8` title over the 1px `#4D4D4D`
/// hairline, then the row stack (32px pitch).
#[allow(clippy::too_many_arguments)] // the `paint_row` precedent
fn paint_section(
    ui: &mut egui::Ui,
    geo: &LedgerRects,
    cat: SettingsCategory,
    section: &layout::SectionRects,
    dy: f32,
    state: &mut SettingsState,
    geo_view: &crate::widgets::geo_install::GeoDbView,
    geo_action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    let title = cat.label();
    {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        label_node(&ctx, title);
        painter.text(
            Pos2::new(section.title.x, section.title.y + dy),
            Align2::LEFT_CENTER,
            title,
            theme::exo_bold(theme::TAG_SIZE),
            super::controls::TITLE_INK,
        );
        painter.hline(
            geo.ledger_x..=geo.ledger_right,
            section.rule_y + dy,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
        );
    }
    for row in &section.rows {
        paint_row(ui, geo, row, dy, state, geo_view, geo_action);
    }
}

/// One ledger row by kind: flush-left `#9A9A9A` label + the uniform 220px
/// right-aligned control + the 4×4 dirty square on modified rows.
#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut egui::Ui,
    geo: &LedgerRects,
    row: &layout::RowRects,
    dy: f32,
    state: &mut SettingsState,
    geo_view: &crate::widgets::geo_install::GeoDbView,
    geo_action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    let cy = row.cy + dy;
    // Rows fully outside the viewport skip both passes (the scroll-area
    // clip handles the partial ones).
    if cy + layout::ROW_PITCH < geo.body.min.y || cy - layout::ROW_PITCH > geo.body.max.y {
        return;
    }
    let control = row.control.translate(Vec2::new(0.0, dy));
    let label_rect = row.label.translate(Vec2::new(0.0, dy));
    let dirty = row.dirty.translate(Vec2::new(0.0, dy));
    let ctx = ui.ctx().clone();
    let label = row.kind.label();
    {
        let painter = ui.painter();
        label_node(&ctx, label);
        painter.text(
            Pos2::new(label_rect.min.x, cy),
            Align2::LEFT_CENTER,
            label,
            theme::exo(theme::TAG_SIZE),
            theme::INK_SUB,
        );
        if rows::row_dirty(state, row.kind) {
            super::controls::paint_dirty_square(painter, dirty);
        }
    }
    match row.kind {
        RowKind::Numeric(field) => rows::paint_numeric_row(ui, &ctx, control, field, state),
        RowKind::Interface => rows::paint_interface_row(ui, control, state),
        RowKind::Ping | RowKind::Web => rows::paint_target_row(ui, control, row.kind, state),
        RowKind::Mode => rows::paint_mode_row(ui, control, state),
        RowKind::Clock => rows::paint_clock_row(ui, control, state),
        RowKind::ConfigPath => rows::paint_path_readout(ui, &ctx, control, label_rect, state),
        RowKind::GeoIp => rows::paint_geoip_row(ui, &ctx, control, cy, geo_view, geo_action),
    }
}

/// The pinned footer: the `#4D4D4D` hairline + the inline status line
/// (validation error red / dim status / honest dirty count) + the
/// equal-weight RESET (stroke) and SAVE (white-filled) buttons.
fn paint_footer(ui: &mut egui::Ui, geo: &LedgerRects, state: &mut SettingsState) {
    // Hit pass first — the painted state reflects the clicked frame.
    if clicked(ui, geo.reset_btn, true) {
        state.reset_defaults();
    }
    let valid = state.errors().is_empty();
    // Q5: SAVE stays on the default cursor while any field is invalid.
    if clicked(ui, geo.save_btn, valid) {
        state.save();
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter();
    painter.hline(
        geo.footer.min.x..=geo.footer.max.x,
        geo.footer_line_y,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    // The status line: errors first (the only red), then the dim status,
    // then the honest dirty count.
    let dirty = state.unsaved_count();
    let line = match state.banner() {
        Some((text, true)) => Some((text, theme::ERROR)),
        Some((text, false)) => Some((text, theme::INK_SUB)),
        None if dirty > 0 => Some((format!("{dirty} UNSAVED CHANGES"), theme::INK_DIM)),
        None => None,
    };
    if let Some((text, ink)) = line {
        let font = theme::exo(theme::MICRO_SIZE);
        let avail = (geo.reset_btn.min.x - geo.ledger_x - 16.0).max(40.0);
        let shown = processes::truncate(&ctx, &font, &text, avail);
        label_node(&ctx, &shown);
        painter.text(
            Pos2::new(geo.ledger_x, geo.footer.center().y),
            Align2::LEFT_CENTER,
            shown,
            font,
            ink,
        );
    }
    paint_sharp_button(painter, geo.reset_btn, "RESET", ButtonStyle::Stroke, true);
    paint_sharp_button(painter, geo.save_btn, "SAVE", ButtonStyle::Filled, valid);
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
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(text);
    });
}
