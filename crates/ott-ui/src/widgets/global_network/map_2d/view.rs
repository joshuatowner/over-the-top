//! NM2: the 2D map lens's interactive view — cursor-centered wheel zoom
//! (`1.0×`–`8.0×`), drag-to-pan clamped to the map bounds, double-click /
//! pill-click reset, and the quiet monochrome `N.N× · RESET` pill.
//!
//! Model: the plate-carrée map is a fixed geographic surface; the view is a
//! uniform screen-space window over it. [`Map2DView`] carries the zoom factor
//! and the visible window's center as a **fraction of the map extent**
//! (`[0,1]²` — resolution-independent: a resize re-frames the same geographic
//! window, the view never goes stale). The pan clamp keeps the window inside
//! the extent — at `1.0×` the bounds collapse to the center, so panning is
//! inert at full extent.
//!
//! Every seam here is pure (no ui, no state) so the math stays unit-testable
//! (the [`super::hover`] precedent); [`apply_interactions`] is the single
//! egui surface, mirroring the QW6c globe drag grammar (the previous pointer
//! position rides egui memory; hover is suppressed mid-drag).
//!
//! Wheel sign: a positive `smooth_scroll_delta.y` (wheel away from the user)
//! zooms **in** — the standard map gesture — through [`wheel_factor`]'s
//! scale-invariant exponential.

use eframe::egui::{self, Align2, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

/// Minimum zoom — the full map extent fits the body (the identity view).
pub const ZOOM_MIN: f32 = 1.0;
/// Maximum zoom — the NM2 task cap.
pub const ZOOM_MAX: f32 = 8.0;
/// Wheel zoom rate: the factor multiplies the zoom by `exp(rate · Δpx)` per
/// scrolled point — scale-invariant (one 100px notch ≈ 1.28×), so a gesture
/// feels identical at 1× and 8×.
const ZOOM_WHEEL_RATE: f32 = 0.0025;
/// Pill height (the shared `CELL_H` grammar).
pub const PILL_H: f32 = 20.0;
/// Pill side padding.
const PILL_PAD_X: f32 = 8.0;
/// Pill inset from the body's top-right corner.
const PILL_MARGIN: f32 = 8.0;

/// The 2D map lens's view: the zoom factor + the visible window's center as
/// a fraction of the map extent. User-owned surface state (like the globe
/// view): it survives [`super::super::GlobalNetworkState::refresh_sample`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Map2DView {
    /// Zoom factor, clamped to [`ZOOM_MIN`]..=[`ZOOM_MAX`] by every seam.
    pub zoom: f32,
    /// Visible-window center, map-extent fraction (`[0,1]²`), clamped so the
    /// window stays inside the extent — at `1.0×` the bounds collapse to
    /// `(0.5, 0.5)`: no pan at full extent.
    pub center: Vec2,
}

impl Default for Map2DView {
    fn default() -> Self {
        Self {
            zoom: ZOOM_MIN,
            center: Vec2::splat(0.5),
        }
    }
}

impl Map2DView {
    /// The view at `zoom` centered on map-fraction `center` — both clamped
    /// (the preview/target seam for a known geographic focus).
    pub fn at(zoom: f32, center: Vec2) -> Self {
        let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        Self {
            zoom,
            center: Self::clamp_center(zoom, center),
        }
    }

    /// Whether the view is the identity: full extent, no pan. The frozen
    /// projection / containment / snapshot contracts key off this.
    pub fn is_identity(&self) -> bool {
        self.zoom == ZOOM_MIN && self.center == Vec2::splat(0.5)
    }

    /// The zoomed view keeping the map point under `cursor` pinned under it
    /// (the cursor-centered zoom math), clamped to the bounds + zoom range.
    pub fn zoomed_at(&self, cursor: Pos2, body: Rect, factor: f32) -> Self {
        let zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        // Keep `anchor` under `cursor` at the new zoom: the new center is the
        // anchor minus the cursor's offset from the body center at `zoom`.
        let anchor = screen_to_map(cursor, body, self);
        let cursor_off = (cursor - body.center()) / (body.size() * zoom);
        Self {
            zoom,
            center: Self::clamp_center(zoom, anchor - cursor_off),
        }
    }

    /// The view after a drag of `delta` screen px — the map follows the
    /// pointer, so the window center moves the other way (bounds-clamped;
    /// inert at `1.0×`).
    pub fn panned_by(&self, delta: Vec2, body: Rect) -> Self {
        let shift = delta / (body.size() * self.zoom);
        Self {
            zoom: self.zoom,
            center: Self::clamp_center(self.zoom, self.center - shift),
        }
    }

    /// The identity view (the double-click / pill-click / reset seam).
    pub fn reset() -> Self {
        Self::default()
    }

    /// The pan clamp for `zoom`: the window's half-extent is `0.5 / zoom` of
    /// the map, so the center rides `[half, 1 − half]` per axis. At `1.0×`
    /// the bounds collapse to `0.5` — panning is inert at full extent.
    fn clamp_center(zoom: f32, center: Vec2) -> Vec2 {
        let half = (0.5 / zoom.max(ZOOM_MIN)).min(0.5);
        center.clamp(Vec2::splat(half), Vec2::splat(1.0 - half))
    }
}

/// Screen position → map-extent fraction under `view` (may leave `[0,1]²` —
/// the caller crops honestly). The exact inverse of [`map_to_screen`].
pub fn screen_to_map(screen: Pos2, body: Rect, view: &Map2DView) -> Vec2 {
    (screen - body.center()) / (body.size() * view.zoom) + view.center
}

/// Map-extent fraction → screen position under `view`. Identity-verbatim: at
/// the identity view the scale/keep terms collapse to the frozen plate-carrée
/// formula **bit-identically** (`size/2 − 0.5·size` is exactly `0.0`, and
/// `·1.0` / `+0.0` are exact), so every existing pin rides the same pixels.
pub fn map_to_screen(m: Vec2, body: Rect, view: &Map2DView) -> Pos2 {
    let scale = body.size() * view.zoom;
    let keep = body.size() / 2.0 - view.center * scale;
    Pos2::new(
        body.min.x + m.x * scale.x + keep.x,
        body.min.y + m.y * scale.y + keep.y,
    )
}

/// The wheel-zoom factor for one scroll delta (px): positive (wheel away from
/// the user) zooms in, the exponential keeps the gesture scale-invariant.
pub fn wheel_factor(delta_px: f32) -> f32 {
    (ZOOM_WHEEL_RATE * delta_px).exp()
}

/// The pill label (the task grammar: the live zoom + the reset affordance,
/// e.g. `2.4× · RESET`).
pub fn zoom_pill_label(zoom: f32) -> String {
    format!("{:.1}× · RESET", zoom)
}

/// The pill rect at the body's top-right corner, or `None` at the identity
/// view — the pill only exists while the view deviates from full extent.
pub fn zoom_pill_rect(ctx: &egui::Context, body: Rect, view: &Map2DView) -> Option<Rect> {
    if view.is_identity() {
        return None;
    }
    let label = zoom_pill_label(view.zoom);
    let w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), &label) + 2.0 * PILL_PAD_X;
    Some(Rect::from_min_size(
        Pos2::new(body.max.x - PILL_MARGIN - w, body.min.y + PILL_MARGIN),
        Vec2::new(w, PILL_H),
    ))
}

/// Paints the quiet monochrome pill (BG fill + 1px frame + dim text — the
/// lens-frame grammar; `#c40606` never fires). The caller owns the hit
/// region: [`apply_interactions`] resolves the click geometrically on the
/// body allocation (no overlapping widget).
pub fn paint_zoom_pill(ui: &egui::Ui, body: Rect, view: &Map2DView) {
    let Some(rect) = zoom_pill_rect(ui.ctx(), body, view) else {
        return;
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    let label = zoom_pill_label(view.zoom);
    label_node(ui.ctx(), &label);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &label,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
}

/// The interaction pass (the only egui surface in this module), mirroring
/// the QW6c globe drag grammar:
///
/// - **Wheel zoom** — cursor-centered while the pointer rides the body.
/// - **Drag pan** — bounds-clamped; the previous pointer position rides egui
///   memory, and hover is suppressed mid-drag (`None` — the pointer is
///   committed to the view, not to a target).
/// - **Reset** — double-click anywhere on the body, or a single click on the
///   pill (the pointing-hand cursor marks the affordance).
pub fn apply_interactions(ui: &mut egui::Ui, body: Rect, view: &mut Map2DView) -> Option<Pos2> {
    // `click_and_drag` — the pan needs the drag sense, the reset the click
    // sense (`Sense::drag` alone never sets the CLICKED flag, so the
    // double-click / pill reset would be dead).
    let resp = ui.allocate_rect(body, Sense::click_and_drag());
    // Wheel zoom — cursor-centered, gated on the pointer riding the body.
    if resp.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta().y);
        if delta != 0.0 {
            if let Some(cursor) = resp.hover_pos() {
                *view = view.zoomed_at(cursor, body, wheel_factor(delta));
            }
        }
    }
    let ctx = ui.ctx();
    // Drag pan — the globe seam: the previous position lives in egui memory.
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let prev = ctx.data_mut(|d| d.get_temp::<Pos2>(drag_id()));
            ctx.data_mut(|d| d.insert_temp(drag_id(), pos));
            if let Some(prev) = prev {
                *view = view.panned_by(pos - prev, body);
            }
        }
        return None;
    }
    ctx.data_mut(|d| {
        d.remove::<Pos2>(drag_id());
    });
    // Reset: double-click anywhere, or a single click on the pill.
    if resp.double_clicked() {
        *view = Map2DView::default();
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if zoom_pill_rect(ctx, body, view).is_some_and(|r| r.contains(pos)) {
                *view = Map2DView::default();
            }
        }
    }
    // The pointing hand over the pill (the clickable affordance).
    if !view.is_identity() {
        if let Some(pos) = resp.hover_pos() {
            if zoom_pill_rect(ctx, body, view).is_some_and(|r| r.contains(pos)) {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
        }
    }
    resp.hover_pos()
}

/// The egui-memory id of the in-flight drag's previous pointer position.
fn drag_id() -> Id {
    Id::unique("map_2d_pan_pos")
}
