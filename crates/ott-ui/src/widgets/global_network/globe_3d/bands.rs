//! GN5 lens lower/side bands (split out of [`super`] for the line budget):
//! the far-side hidden-by-curvature readout and the globe legend band.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke};

use crate::{
    theme,
    widgets::{
        global_network::{label_node, map_2d},
        processes,
    },
};

use super::{FAR_SIDE_CAP, FAR_SIDE_LOW_FRAC, LEGEND_TAIL};

/// The far-side readout (r2 grammar), right-anchored low in the body: the
/// caption + the per-country hidden tally. Empty tally → nothing painted.
/// The anchor sits well below the globe center (where the limb reaches its
/// rightmost extent) so the text never grazes the limb/graticule ink — the
/// r2 sheet parks the readout in the lower-right quadrant (GN7).
pub(super) fn paint_far_side(ui: &mut egui::Ui, ortho: &super::Ortho, far: &[(String, usize)]) {
    if far.is_empty() {
        return;
    }
    let items: Vec<String> = far.iter().map(|(c, n)| format!("{c} ×{n}")).collect();
    let line = format!("{} — see ledger", items.join(" · "));
    let x = ortho.body.max.x - 12.0;
    let cy = ortho.body.max.y - ortho.body.height() * FAR_SIDE_LOW_FRAC;
    let painter = ui.painter();
    label_node(ui.ctx(), FAR_SIDE_CAP);
    painter.text(
        Pos2::new(x, cy - 6.0),
        Align2::RIGHT_CENTER,
        FAR_SIDE_CAP,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    label_node(ui.ctx(), &line);
    painter.text(
        Pos2::new(x, cy + 8.0),
        Align2::RIGHT_CENTER,
        &line,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}

/// The globe legend band: glyph swatches + the ledger-only tail (the r2
/// legend grammar).
pub(super) fn paint_legend(ui: &mut egui::Ui, band: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = band.center().y;
    let mut x = band.min.x;
    let glyph = Stroke::new(1.0, theme::INK_DIM);
    painter.circle_stroke(Pos2::new(x + 3.0, cy), 3.0, glyph);
    x += 10.0;
    x += run(ctx, painter, &mut x, cy, "home (center)") + 12.0;
    painter.circle_filled(Pos2::new(x + 2.0, cy), 1.5, theme::INK_DIM);
    x += 8.0;
    x += run(ctx, painter, &mut x, cy, "visible endpoint") + 12.0;
    // PA5 GN-3: the swatch draws the bow itself (a 12px quadratic sweep) —
    // the straight stub promised an arc the legend then explained away.
    let bow = map_2d::bezier_points(
        Pos2::new(x, cy),
        Pos2::new(x + 6.0, cy - 5.0),
        Pos2::new(x + 6.0, cy - 5.0),
        Pos2::new(x + 12.0, cy),
    );
    painter.add(egui::epaint::PathShape::line(
        bow,
        Stroke::new(1.5, theme::INK_SUB),
    ));
    x += 16.0;
    x += run(ctx, painter, &mut x, cy, "great-circle arc") + 8.0;
    run(ctx, painter, &mut x, cy, LEGEND_TAIL);
}

/// Paint one legend text run at `x`, advancing it; returns the run width.
fn run(ctx: &egui::Context, painter: &egui::Painter, x: &mut f32, cy: f32, text: &str) -> f32 {
    let w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), text);
    label_node(ctx, text);
    painter.text(
        Pos2::new(*x, cy),
        Align2::LEFT_CENTER,
        text,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    *x += w;
    w
}
