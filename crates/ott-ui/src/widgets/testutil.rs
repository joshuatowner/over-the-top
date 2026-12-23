//! Shared test helpers for the widget modules (same split-out pattern as
//! [`crate::widgets::cpu::testutil`], kept out of the painters to keep the
//! widget sources lean).

use eframe::egui::{self, Pos2, Rect};

use crate::theme;

/// Q5: the cursor icon egui reports for a hover frame with the pointer
/// parked at `pos` while `paint` draws the widget into a child ui filling
/// `rect`.
///
/// Headless (no wgpu): egui resolves hover against the *previous* pass's
/// widget rects (one-frame lag), so the widget is registered on pass 1 and
/// pass 2 reports the hovered widget's cursor. `FullOutput::
/// platform_output.cursor_icon` starts fresh at [`CursorIcon::Default`]
/// every frame (`end_pass` takes the output), so the icon read back is
/// exactly what the hovered widget asked for — `Default` meaning no
/// clickable widget claimed the pointer.
pub fn cursor_icon_at(
    rect: Rect,
    pos: Pos2,
    mut paint: impl FnMut(&mut egui::Ui),
) -> egui::CursorIcon {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let input = || egui::RawInput {
        screen_rect: Some(rect),
        events: vec![egui::Event::PointerMoved(pos)],
        ..Default::default()
    };
    let mut run = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("cursor_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            paint(&mut child);
        });
        // Headless: no backend applies the font-atlas delta — drop it
        // intentionally (the debug-asserted contract) before `output` drops.
        output.textures_delta.clear();
        output
    };
    // Pass 1 registers the widget rects; pass 2 hit-tests them and reports
    // the cursor.
    run(&ctx);
    run(&ctx).platform_output.cursor_icon
}

/// DD5: a two-pass click frame — pass 1 registers the widget rects, pass
/// 2 delivers `PointerMoved` + a primary press + release at `pos` to
/// `paint`. egui resolves hits against the *previous* pass's widget rects
/// (the same one-frame lag as [`cursor_icon_at`]), so a `Sense::click()`
/// widget's `clicked()` fires on pass 2; results travel back through
/// `paint`'s captured state.
pub fn click_at(rect: Rect, pos: Pos2, mut paint: impl FnMut(&mut egui::Ui)) {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let input = || egui::RawInput {
        screen_rect: Some(rect),
        events: vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ],
        ..Default::default()
    };
    let mut run = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("click_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            paint(&mut child);
        });
        // Headless: no backend applies the font-atlas delta — drop it
        // intentionally (the debug-asserted contract) before `output` drops.
        output.textures_delta.clear();
    };
    // Pass 1 registers the widget rects; pass 2 hit-tests them and
    // delivers the click (a press + release in the same frame is a click
    // as long as the pointer never moved too much).
    run(&ctx);
    run(&ctx);
}
