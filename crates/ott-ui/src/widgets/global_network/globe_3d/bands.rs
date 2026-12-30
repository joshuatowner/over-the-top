//! GN5 lens side readout (split out of [`super`] for the line budget): the
//! far-side hidden-by-curvature readout. NC7 declutter retired the globe
//! legend band that used to stack below the body — the far-side readout's
//! `— see ledger` tail carries the honesty story on its own.

use eframe::egui::{Align2, Pos2};

use super::{FAR_SIDE_CAP, FAR_SIDE_LOW_FRAC};
use crate::{theme, widgets::global_network::label_node};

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
