//! Charcoal background (`SPEC.md` §3.3 + §4.1): a pure `#242424`
//! [`theme::BG`] fill over the whole viewport.
//!
//! The v1 dot-lattice (the centered 50px grid of subtle 2px `#444444` dots
//! from `dotBackground.tsx` + `points.ts`) was removed upstream in v1, and
//! the painting code is retired with it — kept clean of dead code so the
//! `clippy -D warnings` gate stays green. The **lattice layout math** is
//! untouched: the widget layout still snaps to the 50px grid via
//! `crate::layout::{num_points, lattice_margin, point_to_pixel}`; only the
//! dot stamps are gone.

use eframe::egui::{self, Rect};

use crate::theme;

/// Paint the plain charcoal background over `rect`.
pub fn paint(ui: &egui::Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 0.0, theme::BG);
}
