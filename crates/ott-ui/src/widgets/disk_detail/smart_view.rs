//! DD4 dedicated `SMART ↗` sub-view — the surface the S2 micro-link opens
//! (`opt_a1_smart_triggers.png` row `S2`). The sub-view takes the
//! `disk_detail::render` content rect in place of the overview body: a
//! crisp `← BACK TO OVERVIEW` chip + a quiet `<VERDICT> · <TEMP> ·
//! <LIFETIME>` summary on a `44 px` top bar, the full SMART ledger
//! ([`super::ledger::paint_ledger`] — NVMe health log / ATA attribute
//! table / honest `SMART UNAVAILABLE` story) in one full-width vertical
//! scroll (no cramped narrow-column clipping), and the surface's pinned
//! single-line provenance footer (painted by [`super::render`]).
//!
//! Strictly monochrome: red discipline holds — the ledger never fires
//! `#c40606`; the hero chip carries the only red SMART story
//! ([`SmartHealth::Failing`]). Every missing field degrades per-field to a
//! dim `—` (E10 §5 rule 1), never per-view.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{format, theme, widgets::processes};

use super::{hero, label_node, ledger, DiskDetailUiState, DiskDetailView};

/// Top-bar strip height (the DD4 contract's 44 px).
pub(super) const TOP_BAR_H: f32 = 44.0;
/// The back-button label (DD4 verbatim; `←` rides the Hack fallback chain).
const BACK_LABEL: &str = "← BACK TO OVERVIEW";
/// Inner side pads (the inspector card's pad — one surface grammar).
const PAD_X: f32 = 12.0;
/// The back chip (height + inner x pads — the `FILE USAGE ↗` chip grammar).
const BTN_H: f32 = 22.0;
const BTN_PAD_X: f32 = 10.0;

/// The top bar's quiet summary: `<VERDICT> · <TEMP> · <LIFETIME>` — the
/// health story the hero band carries on the overview, restated once for
/// the sub-view. Each field degrades per-field to `—` (E10 §5 rule 1).
pub fn subview_summary(view: &DiskDetailView<'_>) -> String {
    let (verdict, _) = hero::health_verdict(&view.smart.status);
    let temp = match view.smart.temp_c {
        Some(t) => format!("{t} °C"),
        None => format::em_dashes().to_owned(),
    };
    let lifetime = match view.smart.percentage_used {
        Some(p) => format!("{}%", 100u8.saturating_sub(p)),
        None => format::em_dashes().to_owned(),
    };
    format!("{verdict} · {temp} · {lifetime}")
}

/// Paints the sub-view body into `rect` (the whole content rect — the
/// hero band yields to it): 44 px top bar (back chip + quiet summary +
/// rule), then the full-width scrollable ledger. The back chip's click
/// clears [`DiskDetailUiState::smart_subview`]; the footer is
/// [`super::render`]'s pinned band, painted after this returns.
pub(super) fn paint_smart_subview(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
    state: &mut DiskDetailUiState,
) {
    paint_top_bar(ui, rect, view, state);
    // The scroll viewport between the top bar's rule and the footer band
    // (the overview body's scroll idiom: child `Ui` + `max_rect`, zero
    // spacing, one allocate, content-anchored rects).
    let body_top = rect.min.y + TOP_BAR_H + 1.0;
    let viewport = Rect::from_min_max(
        Pos2::new(rect.min.x, body_top),
        Pos2::new(
            rect.max.x,
            (rect.max.y - super::FOOTER_BAND_H).max(body_top),
        ),
    );
    let mut scroll_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("disk_smart_scroll"),
        egui::UiBuilder::new().max_rect(viewport),
    );
    scroll_ui.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("disk_smart_scroll")
        .content_margin(egui::Margin::ZERO)
        .show(&mut scroll_ui, |ui| {
            let height = ledger::content_height(view);
            ui.allocate_rect(
                Rect::from_min_size(ui.max_rect().min, Vec2::new(viewport.width(), height)),
                Sense::hover(),
            );
            let left = ui.max_rect().min.x;
            let top = ui.max_rect().min.y;
            let ledger_rect = Rect::from_min_size(
                Pos2::new(left + PAD_X, top),
                Vec2::new((viewport.width() - 2.0 * PAD_X).max(0.0), height),
            );
            ledger::paint_ledger(ui, ledger_rect, view);
        });
}

/// The `← BACK TO OVERVIEW` chip's rect (pure geometry — the top-bar
/// painter and the DD5 interaction pin share this one math so the click
/// target can never drift from the painted chip).
pub(super) fn back_chip_rect(ctx: &egui::Context, rect: Rect) -> Rect {
    let w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), BACK_LABEL) + 2.0 * BTN_PAD_X;
    Rect::from_min_size(
        Pos2::new(
            rect.min.x + PAD_X,
            rect.min.y + TOP_BAR_H / 2.0 - BTN_H / 2.0,
        ),
        Vec2::new(w, BTN_H),
    )
}

/// The 44 px top bar: the crisp clickable `← BACK TO OVERVIEW` chip left
/// (border brightens on hover; click clears the sub-view flag), the quiet
/// `<VERDICT> · <TEMP> · <LIFETIME>` summary right, and the bar's hairline
/// rule at its bottom edge.
fn paint_top_bar(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
    state: &mut DiskDetailUiState,
) {
    let cy = rect.min.y + TOP_BAR_H / 2.0;
    let font = theme::exo(theme::MICRO_SIZE);
    let ctx = ui.ctx();
    let chip = back_chip_rect(ctx, rect);
    // Click sense first (house borrow-clean idiom: allocate, then paint).
    let resp = ui
        .allocate_rect(chip, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let ctx = ui.ctx();
    let painter = ui.painter();
    let border = if resp.hovered() {
        theme::PRIMARY
    } else {
        theme::GUIDE_PRIMARY
    };
    painter.rect_stroke(
        chip,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, border),
        StrokeKind::Middle,
    );
    label_node(ctx, BACK_LABEL);
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        BACK_LABEL,
        font,
        theme::PRIMARY,
    );
    // The quiet summary right (per-field `—` degrade inside the resolver).
    let summary = subview_summary(view);
    label_node(ctx, &summary);
    painter.text(
        Pos2::new(rect.max.x - PAD_X, cy),
        Align2::RIGHT_CENTER,
        &summary,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    // The bar's bottom rule (the same guide as the hero/body seam).
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + TOP_BAR_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    if resp.clicked() {
        state.smart_subview = false;
    }
}
