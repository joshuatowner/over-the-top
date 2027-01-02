//! DF10 unit tests: the interface dropdown's interaction contract — the
//! selector click opens it, a row click selects + closes, the click-away
//! catcher closes it (the form behind stays inert) and `Esc` closes it both
//! through the widget's own guard and the app's Esc-priority seam. The row
//! rects come from the pure layout seam the painter rides, so the tests and
//! the paint can never drift apart.

use super::*;
use crate::theme;

fn state() -> SettingsState {
    SettingsState::new(None, None)
}

/// The three-choice fixture list (`"default"` first, the house contract).
fn three_interfaces(st: &mut SettingsState) {
    st.interfaces = vec!["default".into(), "eth0".into(), "wlan0".into()];
}

/// DF10: a two-pass headless frame delivering `events` to `paint` — the
/// [`crate::widgets::testutil::click_at`] shape with a caller-chosen event
/// list (the `Esc` key press rides the same one-frame-lag contract).
fn key_frames(rect: Rect, events: Vec<egui::Event>, mut paint: impl FnMut(&mut egui::Ui)) {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let input = || egui::RawInput {
        screen_rect: Some(rect),
        events: events.clone(),
        ..Default::default()
    };
    let mut run = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("settings_key_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            paint(&mut child);
        });
        output.textures_delta.clear();
    };
    run(&ctx);
    run(&ctx);
}

/// One `Esc` press event (the headless shape of the key the app routes).
fn esc_press() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: Some(egui::Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// DF10: the dropdown contract — the selector click opens the popup, a row
/// click selects that interface and closes, and a click far outside (the
/// catcher) closes without selecting: the form behind stays inert (a poll
/// field never changes while the catcher owns the screen).
#[test]
fn interface_dropdown_opens_selects_and_closes() {
    use crate::widgets::testutil;
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let interface = find_row(&geo, RowKind::Interface).expect("the interface row");
    let mut st = state();
    three_interfaces(&mut st);
    let geo_view = crate::widgets::geo_install::GeoDbView::default();

    // The selector click opens the popup.
    let mut action = None;
    testutil::click_at(content, interface.control.center(), |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut action);
    });
    assert!(
        st.interface_popup_open,
        "the selector click opens the dropdown"
    );

    // A row click selects that interface and closes the popup (the row rects
    // ride the pure layout seam — the panel clamps into the ledger body).
    let popup = layout::dropdown_panel(interface.control, st.interfaces.len(), geo.body, 0.0);
    assert_eq!(popup.items.len(), 3, "one row per interface");
    let mut action = None;
    testutil::click_at(content, popup.items[1].1.center(), |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut action);
    });
    assert_eq!(st.draft.network_interface, "eth0", "the row selects");
    assert!(
        !st.interface_popup_open,
        "the row click closes the dropdown"
    );

    // Re-open, then click far outside the popup (the ledger's left edge,
    // clear of the panel): the catcher swallows it — the selection stays and
    // the form behind stays inert.
    st.interface_popup_open = true;
    let poll_before = st.draft.poll_interval_ms;
    let interface_before = st.draft.network_interface.clone();
    let outside = Pos2::new(geo.body.min.x + 4.0, geo.sections[0].rows[0].cy);
    let mut action = None;
    testutil::click_at(content, outside, |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut action);
    });
    assert!(
        !st.interface_popup_open,
        "a click outside closes the dropdown"
    );
    assert_eq!(
        st.draft.network_interface, interface_before,
        "the selection is kept"
    );
    assert_eq!(
        st.draft.poll_interval_ms, poll_before,
        "the form behind stays inert while the dropdown is open"
    );
}

/// DF10: `Esc` closes the dropdown through the widget's own guard (the app
/// layer routes the key here first via [`popup_esc_priority`] so the shell
/// stays open; this pins the widget half of the contract).
#[test]
fn interface_dropdown_esc_closes_the_popup() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let mut st = state();
    three_interfaces(&mut st);
    st.interface_popup_open = true;
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut action = None;
    key_frames(content, vec![esc_press()], |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut action);
    });
    assert!(!st.interface_popup_open, "Esc closes the dropdown");
}

/// DF10: the app's Esc-priority seam — with the dropdown closed the key is
/// NOT consumed (the shell keeps it); with it open the key is consumed and
/// the popup closes (the shell stays put). The sticky `|=` reads both
/// passes: the key consumes on the first pass and the second sees it closed.
#[test]
fn popup_esc_priority_consumes_only_while_open() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let mut st = state();
    let mut consumed = false;
    key_frames(content, vec![esc_press()], |ui| {
        consumed |= popup_esc_priority(&mut st, ui);
    });
    assert!(!consumed, "a closed dropdown never eats the key");

    st.interface_popup_open = true;
    let mut consumed = false;
    key_frames(content, vec![esc_press()], |ui| {
        consumed |= popup_esc_priority(&mut st, ui);
    });
    assert!(consumed, "the open dropdown consumes the key");
    assert!(!st.interface_popup_open, "and closes the popup");
}

/// DF10: the dropdown rows report the pointing-hand cursor (the catcher —
/// invisible chrome — never claims one), and the pure geometry keeps the
/// panel clamped inside the ledger body with every row inside the panel.
#[test]
fn dropdown_rows_report_pointing_hand_and_stay_inside() {
    use crate::widgets::testutil;
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let interface = find_row(&geo, RowKind::Interface).expect("the interface row");
    let popup = layout::dropdown_panel(interface.control, 3, geo.body, 0.0);
    assert!(
        geo.body.contains_rect(popup.panel),
        "the panel stays inside the ledger body: {popup:?}"
    );
    for (i, (_, item)) in popup.items.iter().enumerate() {
        assert!(
            popup.panel.contains_rect(*item),
            "row {i} escapes the panel: {item:?}"
        );
    }
    let mut st = state();
    three_interfaces(&mut st);
    st.interface_popup_open = true;
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut action = None;
    let icon = testutil::cursor_icon_at(content, popup.items[1].1.center(), |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut action);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}
