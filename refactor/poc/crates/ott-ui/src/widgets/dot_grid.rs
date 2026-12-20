//! Dot-lattice background (`SPEC.md` §3.3 + §4.1): a `#242424` fill with the
//! centered 50px lattice of subtle 2px `#444444` dots (v1 `dotBackground.tsx`
//! + `points.ts`) — the same lattice the widget layout snaps to.

use eframe::egui::{self, Rect};

use crate::{layout, theme};

/// Spacing between lattice points in points (v1 `points.ts`: 50px).
pub const DOT_SPACING: f32 = layout::LATTICE;
/// Dot radius in points: 2px-diameter circles centered on lattice points.
pub const DOT_RADIUS: f32 = 1.0;

/// Paint the dot-lattice background over `rect`.
///
/// Fills the rect with the Over-the-Top background color, then stamps the
/// centered lattice: dots sit at `25 + margin + 50·p` per axis with
/// `margin = ((dim - 50) % 50) / 2`, which guarantees the 25px minimum
/// padding on every side for any rect size.
pub fn paint(ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::BG);

    let size = rect.size();
    let points_x = layout::num_points(size.x);
    let points_y = layout::num_points(size.y);
    let margin_x = layout::lattice_margin(size.x);
    let margin_y = layout::lattice_margin(size.y);

    for ix in 0..points_x {
        let x = rect.min.x + layout::point_to_pixel(ix as f32, margin_x);
        for iy in 0..points_y {
            let y = rect.min.y + layout::point_to_pixel(iy as f32, margin_y);
            painter.circle_filled(egui::pos2(x, y), DOT_RADIUS, theme::SECONDARY);
        }
    }
}
