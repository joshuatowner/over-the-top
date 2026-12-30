//! NM3: the globe lens's zoom seam — the smooth scroll-wheel zoom
//! (`1.0×`–`2.5×`) plus the lens's single egui interaction surface (the QW6c
//! drag-rotate extended with the wheel zoom and the double-click reset).
//!
//! Model: the zoom is a pure view factor on [`GlobeView::zoom`] —
//! [`super::Ortho::new`] scales the disc radius by it, so every seam
//! (graticule, land surface, great circles, markers, hover) magnifies
//! through the one projection. The near/far split stays angular
//! ([`super::Ortho::cos_c`]), so zooming never moves the horizon — it only
//! magnifies the visible cap around the view center (the globe's rotation,
//! not a pan, frames the focus; the task's `1.0×`–`2.5×` cap keeps the
//! magnification honest at pop-out scale).
//!
//! The wheel grammar is the 2D map's one source ([`map_2d::wheel_factor`]'s
//! scale-invariant exponential), and the double-click resets the whole view
//! to the design home — the NM2 reset contract, one grammar across both
//! lenses.

use eframe::egui::{self, Id, Pos2, Rect, Sense};

use crate::widgets::global_network::{map_2d, GlobalNetworkState};

use super::GlobeView;

/// Minimum zoom — the identity view: the lift-reserved disc fits the body.
pub const ZOOM_MIN: f32 = 1.0;
/// Maximum zoom — the NM3 task cap.
pub const ZOOM_MAX: f32 = 2.5;

/// The zoom a raw view value clamps to (the [`super::Ortho::new`] seam's
/// defensive gate — a hand-built view can never escape the task bounds).
pub fn clamp_zoom(zoom: f32) -> f32 {
    zoom.clamp(ZOOM_MIN, ZOOM_MAX)
}

impl GlobeView {
    /// Apply one wheel factor (the scale-invariant exponential
    /// [`map_2d::wheel_factor`] grammar), clamped to [`ZOOM_MIN`]..=[`ZOOM_MAX`].
    pub fn apply_wheel(&mut self, factor: f32) {
        self.zoom = clamp_zoom(self.zoom * factor);
    }
}

/// Drag-to-rotate + NM3 wheel zoom + double-click reset: while the body is
/// dragged the pointer delta feeds the view (the previous position lives in
/// egui memory; hover never rotates). QW6c: the same allocation carries the
/// hover probe — the pointer position drives the highlight + tooltip in
/// [`super::world::paint_globe`], suppressed mid-drag (the pointer is
/// committed to the view, not to a target). NM3: the wheel over the body
/// zooms around the view center while the pointer rides the body, and a
/// double-click resets the whole view (zoom + rotation) to the design home.
pub(super) fn apply_interactions(
    ui: &mut egui::Ui,
    state: &mut GlobalNetworkState,
    body: Rect,
) -> Option<Pos2> {
    // `click_and_drag` — the rotation needs the drag sense, the NM3
    // double-click reset the click sense (`Sense::drag` alone never sets the
    // CLICKED flag — the map's view.rs precedent).
    let resp = ui.allocate_rect(body, Sense::click_and_drag());
    // NM3: the wheel zoom — gated on the pointer riding the body (the NM2
    // grammar), the factor from the 2D map's one gesture source.
    if resp.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta().y);
        if delta != 0.0 {
            state.globe_mut().apply_wheel(map_2d::wheel_factor(delta));
        }
    }
    let id = Id::unique("globe_3d_drag_pos");
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let prev = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(id));
            ui.ctx().data_mut(|d| d.insert_temp(id, pos));
            if let Some(prev) = prev {
                state.globe_mut().apply_drag(pos - prev);
            }
        }
        return None;
    }
    ui.ctx().data_mut(|d| {
        d.remove::<Pos2>(id);
    });
    // NM3: the double-click resets the whole view to the home — the NM2
    // double-click grammar, one reset contract across both lenses. NC5: the
    // reset KEEPS the (possibly resolved) home, re-centering the rotation on
    // it instead of reverting to the design default.
    if resp.double_clicked() {
        let home = state.globe().home;
        *state.globe_mut() = GlobeView::default();
        state.globe_mut().home = home;
    }
    resp.hover_pos()
}
