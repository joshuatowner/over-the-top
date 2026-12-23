//! GN4 lens lower bands (split out of [`super`] for the line budget): the
//! `REMOTE COUNTRIES` tally chip band and the ledger-only legend band that
//! stack under the map body inside the lens column.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::{
    theme,
    widgets::{
        global_network::{chrome, label_node, LOCAL, UNRESOLVED},
        processes,
    },
};

use super::{CHIP_GAP, CHIP_PAD_X, CHIP_STEP, REMOTE_COUNTRIES, TALLY_H};

/// The tally band: `REMOTE COUNTRIES` caption + sharp `CC n` chips (cc in
/// `#9A9A9A`, count bold white, 1px `#4D4D4D` frame); overflow chips drop.
/// Shared with the GN5 globe lens (same tally band under both lenses).
/// PA5 GN-4: while a filter dims rows the tally still counts the whole
/// sample, so the caption tags itself `· GLOBAL` — the chip row never
/// claims a filtered truth it does not carry.
pub(crate) fn paint_tally_band(
    ui: &mut egui::Ui,
    band: Rect,
    tally: &[(String, usize)],
    filters_active: bool,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = band.min.y + TALLY_H / 2.0;
    let caption = if filters_active {
        format!("{REMOTE_COUNTRIES} · GLOBAL")
    } else {
        REMOTE_COUNTRIES.to_owned()
    };
    label_node(ctx, &caption);
    painter.text(
        Pos2::new(band.min.x, cy),
        Align2::LEFT_CENTER,
        &caption,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    let cap_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &caption);
    let mut x = band.min.x + cap_w + 12.0;
    for (cc, n) in tally {
        let count = n.to_string();
        let w = CHIP_PAD_X
            + processes::measure(ctx, theme::exo(theme::TAG_SIZE), cc)
            + CHIP_GAP
            + processes::measure(ctx, theme::exo_bold(theme::TAG_SIZE), &count)
            + CHIP_PAD_X;
        let chip = Rect::from_min_size(
            Pos2::new(x, cy - chrome::CELL_H / 2.0),
            Vec2::new(w, chrome::CELL_H),
        );
        if chip.max.x > band.max.x {
            break;
        }
        painter.rect_stroke(
            chip,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
            StrokeKind::Middle,
        );
        label_node(ctx, cc);
        painter.text(
            Pos2::new(chip.min.x + CHIP_PAD_X, cy),
            Align2::LEFT_CENTER,
            cc,
            theme::exo(theme::TAG_SIZE),
            theme::INK_SUB,
        );
        label_node(ctx, &count);
        painter.text(
            Pos2::new(chip.max.x - CHIP_PAD_X, cy),
            Align2::RIGHT_CENTER,
            &count,
            theme::exo_bold(theme::TAG_SIZE),
            theme::PRIMARY,
        );
        x = chip.max.x + CHIP_STEP;
    }
}

/// The legend band: ring / dot / arc glyph swatches + the ledger-only note
/// with the live unresolved / LOCAL EST counts (the r2 legend grammar).
pub(super) fn paint_legend(ui: &mut egui::Ui, band: Rect, tally: &[(String, usize)]) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = band.center().y;
    let mut x = band.min.x;
    let glyph = Stroke::new(1.0, theme::INK_DIM);
    painter.circle_stroke(Pos2::new(x + 3.0, cy), 3.0, glyph);
    x += 10.0;
    x += legend_text(ctx, painter, &mut x, cy, "home") + 12.0;
    painter.circle_filled(Pos2::new(x + 2.0, cy), 1.5, theme::INK_DIM);
    x += 8.0;
    x += legend_text(ctx, painter, &mut x, cy, "remote endpoint") + 12.0;
    painter.line_segment(
        [Pos2::new(x, cy), Pos2::new(x + 12.0, cy)],
        Stroke::new(1.5, theme::INK_SUB),
    );
    x += 16.0;
    x += legend_text(ctx, painter, &mut x, cy, "arc = ESTABLISHED flow") + 8.0;
    let unresolved = tally
        .iter()
        .find(|(c, _)| c == UNRESOLVED)
        .map(|(_, n)| *n)
        .unwrap_or(0);
    let local = tally
        .iter()
        .find(|(c, _)| c == LOCAL)
        .map(|(_, n)| *n)
        .unwrap_or(0);
    legend_text(
        ctx,
        painter,
        &mut x,
        cy,
        &format!("· ledger-only: {unresolved} unresolved (pid —), {local} LOCAL"),
    );
}

/// Paint one legend text run at `x`, advancing it; returns the run width.
fn legend_text(
    ctx: &egui::Context,
    painter: &egui::Painter,
    x: &mut f32,
    cy: f32,
    text: &str,
) -> f32 {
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
