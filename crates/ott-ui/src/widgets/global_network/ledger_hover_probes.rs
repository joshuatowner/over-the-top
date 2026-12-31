//! The shared headless probe harness for the ledger-hover seam pins (F4b
//! line-budget split): the fixture-free witnesses both [`super::ledger_hover_tests`]
//! (the seam-level pins) and [`super::ledger_hover_pipeline_tests`] (the
//! end-to-end `render_body` drive) ride — the HUD context, the lens / ledger
//! / full-pipeline passes, the column geometry and the shape-stream probes.

use eframe::egui::{self, pos2, Color32, Pos2, Rect, Vec2};

use crate::{
    theme,
    widgets::global_network::{chrome, globe_3d, ledger, map_2d, GlobalNetworkState},
};

/// A fresh headless context with the HUD fonts loaded.
pub(super) fn hud_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

/// One headless pass of one lens into a child ui filling `rect` (the
/// `view_tests` probe grammar — the full `FullOutput::shapes` stream is the
/// witness of what got painted). `globe` rides the 3D lens, else the 2D.
pub(super) fn lens_pass(
    ctx: &egui::Context,
    rect: Rect,
    events: Vec<egui::Event>,
    globe: bool,
    state: &mut GlobalNetworkState,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("nc9_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            if globe {
                globe_3d::paint_lens(&mut child, rect, state);
            } else {
                map_2d::paint_lens(
                    &mut child,
                    rect,
                    state,
                    &crate::widgets::geo_install::GeoDbView::default(),
                );
            }
        },
    );
    output.textures_delta.clear();
    output
}

/// NC9: one headless pass of the ledger into a child ui filling `rect` —
/// the multi-pass grammar: pass 1 registers the row-band allocations, later
/// passes ride the pointer and write [`GlobalNetworkState::ledger_hover`].
pub(super) fn ledger_pass(
    ctx: &egui::Context,
    rect: Rect,
    events: Vec<egui::Event>,
    state: &mut GlobalNetworkState,
) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        },
        |ui| {
            let child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("nc9_ledger_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            ledger::paint_ledger(&child, rect, state);
        },
    );
    output.textures_delta.clear();
}

/// Replicate [`render_body`]'s column split (the chrome constants, verbatim):
/// the toolbar / footer bands, the body between them, and the left lens /
/// right ledger columns. The tests aim their lens probes through the SAME
/// geometry the painter uses — a layout drift fails these pins.
pub(super) fn columns(rect: Rect) -> (Rect, Rect) {
    let toolbar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), chrome::TOOLBAR_H));
    let footer = Rect::from_min_size(
        pos2(rect.min.x, rect.max.y - chrome::FOOTER_H),
        Vec2::new(rect.width(), chrome::FOOTER_H),
    );
    let body_top = toolbar.max.y + 6.0;
    let body = Rect::from_min_max(
        pos2(rect.min.x, body_top),
        pos2(rect.max.x, (footer.min.y - 8.0).max(body_top)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = Rect::from_min_size(body.min, Vec2::new(split, body.height()));
    let right = Rect::from_min_size(
        pos2(body.min.x + split + chrome::COL_GAP, body.min.y),
        Vec2::new(
            (body.width() - split - chrome::COL_GAP).max(0.0),
            body.height(),
        ),
    );
    (left, right)
}

/// A ledger row band's centre for drawn position `drawn`, over the ledger
/// panel `panel` (the `paint_ledger` row rhythm: the pinned header above,
/// [`ROW_PITCH`](ledger::ROW_PITCH) bands). `panel` is the right column in
/// the full-pipeline tests and the whole rect in the ledger-only pin.
pub(super) fn band_cy(panel: Rect, drawn: usize) -> f32 {
    let rows_top = panel.min.y + ledger::CAP_H + ledger::COLS_H + 2.0;
    rows_top + drawn as f32 * ledger::ROW_PITCH + ledger::ROW_PITCH / 2.0
}

/// One headless pass of the FULL `render_body` pipeline (ledger + lens) into
/// a child ui filling `rect`, returning the painted shapes AND the
/// `ledger_hover` the ledger's row pass wrote that frame. The two-pass
/// grammar (pass 1 registers the allocations, pass 2 rides the pointer) is
/// the `ledger_hover_tests` precedent.
fn pipeline_pass(
    ctx: &egui::Context,
    rect: Rect,
    events: Vec<egui::Event>,
    state: &mut GlobalNetworkState,
) -> (egui::FullOutput, Option<usize>) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("nc9_pipeline_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            crate::widgets::global_network::render_body(
                &mut child,
                rect,
                state,
                &crate::widgets::geo_install::GeoDbView::default(),
            );
        },
    );
    output.textures_delta.clear();
    (output, state.ledger_hover())
}

/// Run the full pipeline with the pointer riding drawn row `drawn`'s band;
/// returns `(shapes, ledger_hover)` after the pointer pass.
pub(super) fn hover_row(
    rect: Rect,
    right: Rect,
    drawn: usize,
    state: &mut GlobalNetworkState,
) -> (egui::FullOutput, Option<usize>) {
    let ctx = hud_ctx();
    pipeline_pass(&ctx, rect, vec![], state); // pass 1 registers the bands
    pipeline_pass(
        &ctx,
        rect,
        vec![egui::Event::PointerMoved(pos2(
            right.center().x,
            band_cy(right, drawn),
        ))],
        state,
    )
}

/// The stroked-`Path` count riding one ink + width (the hot trunk's 2.4pt
/// PRIMARY is unique to it — the graticule rides 1.0pt guide tiers, the home
/// crosshair ticks are `LineSegment`s).
pub(super) fn paths_with(output: &egui::FullOutput, ink: Color32, width: f32) -> usize {
    output
        .shapes
        .iter()
        .filter(|cs| match &cs.shape {
            // Path strokes ride a `ColorMode` (the battery-horizon probe's
            // grammar); the arc painter always emits the solid tier.
            egui::epaint::Shape::Path(p) => {
                matches!(&p.stroke.color, egui::epaint::ColorMode::Solid(c) if *c == ink)
                    && (p.stroke.width - width).abs() < 0.05
            }
            _ => false,
        })
        .count()
}

/// Whether a stroked circle rides one ink at one radius around `at`.
pub(super) fn has_circle(output: &egui::FullOutput, at: Pos2, radius: f32, ink: Color32) -> bool {
    output.shapes.iter().any(|cs| match &cs.shape {
        egui::epaint::Shape::Circle(c) => {
            (c.radius - radius).abs() < 0.05
                && c.stroke.color == ink
                && (c.center - at).length() < 0.75
        }
        _ => false,
    })
}

/// The marker-ring stroke ink at `at` (the r3.0 ring — the focus floor's
/// witness), if one rides there.
pub(super) fn ring_ink(output: &egui::FullOutput, at: Pos2) -> Option<Color32> {
    output.shapes.iter().find_map(|cs| match &cs.shape {
        egui::epaint::Shape::Circle(c)
            if (c.radius - 3.0).abs() < 0.05 && (c.center - at).length() < 0.75 =>
        {
            Some(c.stroke.color)
        }
        _ => None,
    })
}

/// F4b: the filled-dot ink at `at` within `radius` — the micro-pinpoint's
/// witness (a tight cluster's secondary cities ride a bare filled dot, no
/// ring, so [`ring_ink`] never sees them).
pub(super) fn dot_fill(output: &egui::FullOutput, at: Pos2, radius: f32) -> Option<Color32> {
    output.shapes.iter().find_map(|cs| match &cs.shape {
        egui::epaint::Shape::Circle(c)
            if (c.radius - radius).abs() < 0.05 && (c.center - at).length() < 0.75 =>
        {
            Some(c.fill)
        }
        _ => None,
    })
}
