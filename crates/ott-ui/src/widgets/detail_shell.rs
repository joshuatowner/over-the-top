//! Shared detail-surface container shell (S1 / C3 §1–§2).
//!
//! One pure container for the System Info and Settings detail surfaces:
//! [`show_detail_shell`] owns the chrome (backdrop, panel, header with
//! title / right meta / ✕ / `ESC` hint, close handling) and delegates the
//! content to a pure `render_fn(&mut Ui, Rect)` closure. The surface kind
//! comes from [`ott_core::DetailWindowMode`] via [`resolve_mode`]:
//!
//! * [`ResolvedMode::InlineModal`] — centered monochrome panel reusing the
//!   Process Detail modal chrome (`#242424` fill, 1px `#444` border,
//!   black-alpha backdrop): the refined Alt 1 pattern (T35).
//! * [`ResolvedMode::InlineFull`] — full-viewport HUD view with a header
//!   hairline: the Alt 2 pattern for compact viewports.
//! * [`ResolvedMode::NativeWindow`] — best-effort opt-in real OS window.
//!   egui's deferred viewports need a `'static + Send + Sync` callback,
//!   which the borrowed inline closure cannot be, so the app layer drives
//!   native windows through [`show_native_detail_window`]; the shell
//!   degrades to the full-viewport surface whenever native viewports are
//!   unavailable (headless CI, softbuffer/web) and never panics.
//!
//! Platform caveats for the native path (ARCHITECTURE.md §3): one winit
//! window + swapchain per viewport (FPS scales with window count); Wayland
//! ignores programmatic geometry and reports stale AT-SPI extents after a
//! resize (egui #9332); web/wasm unsupported.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::DetailWindowMode;

use crate::{theme, widgets::processes};

// P0.1 sharp HUD style primitives (segmented toggle, annunciator chip,
// header-band slots) live in the focused `primitives` submodule and are
// re-exported here so callers keep one `detail_shell::*` surface.
mod primitives;
pub use primitives::{
    annunciator_chip, chip_rect, header_slots, paint_annunciator_chip, paint_expand_icon,
    segmented_toggle, ChipTone, HeaderSlots, ToggleResponse,
};

/// Smallest viewport (width × height) where `Auto` picks the inline modal;
/// below it — the binding short-side bound is ≥ [`AUTO_MODAL_MIN_HEIGHT`] —
/// `Auto` switches to the full-viewport HUD (S1/C3 §2).
pub const AUTO_MODAL_MIN_WIDTH: f32 = 1000.0;
pub const AUTO_MODAL_MIN_HEIGHT: f32 = 700.0;

// Chrome geometry mirrors the Process Detail modal (T35).
const PAD: f32 = 20.0;
/// 14px Exo line box (title band height).
const TEXT_H: f32 = 18.0;
const HEADER_PAD_BOTTOM: f32 = 10.0;
/// Header band: pad + text + pad — the ✕/title/ESC row.
const HEADER_H: f32 = PAD + TEXT_H + HEADER_PAD_BOTTOM;
/// Close (✕) hit area side.
const CLOSE: f32 = 24.0;
/// Gap kept between the close button and the ESC hint / meta run.
const CLOSE_GAP: f32 = 10.0;
/// F1: reserved width of the dim `ESC` hint zone in the header's right
/// cluster (10px Exo `ESC` ≈ 19px, rounded up) — shared with the P0.1
/// `header_slots` reservation so v3 surface chrome clears the expand button.
pub(super) const ESC_ZONE: f32 = 24.0;
/// F1/FUP4: side of the expand/restore button's clickable hit rect — matched
/// to the ✕ close's square (the unframed bracket glyph sits inside; the hover
/// wash is the affordance).
pub(super) const EXPAND: f32 = 24.0;
/// F1: clearance between the expand button and its header neighbours.
pub(super) const EXPAND_GAP: f32 = 10.0;
/// F1: the tiny outer margin the expanded modal keeps from the display
/// edge while filling it (the v0134 mocks' expanded-state grammar).
pub(super) const EXPANDED_MARGIN: f32 = 10.0;
/// Minimum screen margin around the modal panel.
const SCREEN_MARGIN: f32 = 50.0;
/// Gap between the header band and the content area.
const CONTENT_GAP: f32 = 20.0;
/// Modal chrome stacked above the content rect: header band + 1px rule +
/// content gap + bottom pad. A content-fitted modal is
/// `content_height + MODAL_CHROME_HEIGHT` tall; [`shell_geometry`] clamps
/// it to the screen minus margins.
pub const MODAL_CHROME_HEIGHT: f32 = HEADER_H + 1.0 + CONTENT_GAP + PAD;
/// 12px meta text and 10px `ESC` hint (secondary chrome ink).
const META_SIZE: f32 = theme::LABEL_SIZE;
const ESC_SIZE: f32 = theme::MICRO_SIZE;
/// The close hint painted next to the ✕ button.
const ESC_HINT: &str = "ESC";

/// The surface [`show_detail_shell`] paints after resolving the configured
/// [`DetailWindowMode`] against the root viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedMode {
    /// Centered inline modal panel over a dimmed backdrop.
    InlineModal,
    /// Full-viewport HUD view (also the `NativeWindow` fallback).
    InlineFull,
    /// Native OS window requested — app-driven, see
    /// [`show_native_detail_window`].
    NativeWindow,
}

/// Resolve the configured [`DetailWindowMode`] against the root viewport.
///
/// `Auto` picks [`ResolvedMode::InlineModal`] when the viewport is at
/// least 1000×700 (the binding short-side bound is ≥ 700), otherwise
/// [`ResolvedMode::InlineFull`]; explicit modes pass through untouched.
pub fn resolve_mode(mode: DetailWindowMode, screen: Rect) -> ResolvedMode {
    match mode {
        DetailWindowMode::Auto => {
            if screen.width() >= AUTO_MODAL_MIN_WIDTH && screen.height() >= AUTO_MODAL_MIN_HEIGHT {
                ResolvedMode::InlineModal
            } else {
                ResolvedMode::InlineFull
            }
        }
        DetailWindowMode::InlineModal => ResolvedMode::InlineModal,
        DetailWindowMode::InlineFull => ResolvedMode::InlineFull,
        DetailWindowMode::NativeWindow => ResolvedMode::NativeWindow,
    }
}

/// The header band rect sitting directly above a shell `content` rect (the
/// inverse of [`shell_geometry`]'s content inset, identical in both resolved
/// modes): v3 surfaces paint their own header-band chrome — the file-usage
/// `[SUNBURST │ TREEMAP]` mode toggle (P0.1 `header_slots` grammar) — aligned
/// with the shell's title/meta/✕ row without the shell owning their widgets.
pub fn header_band_above(content: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            content.min.x - PAD,
            content.min.y - HEADER_H - 1.0 - CONTENT_GAP,
        ),
        Pos2::new(content.max.x + PAD, content.min.y - 1.0 - CONTENT_GAP),
    )
}

/// Pure layout of the shell chrome for one frame (unit-testable).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellGeometry {
    /// The painted surface: centered panel (modal) or the whole viewport.
    pub panel: Rect,
    /// Y of the 1px `#444` header rule (bottom of the header band). The
    /// modal keeps the T35 chrome without a visible rule; the full view
    /// paints its header hairline here.
    pub header_rule_y: f32,
    /// Content rect handed to the render closure: PAD side insets, below
    /// the header band; flush with the surface bottom in the full view.
    pub content: Rect,
    /// Close (✕) hit area, top-right of the surface.
    pub close: Rect,
    /// F1: expand/restore hit area — the unframed bracket button (FUP4:
    /// matched to the ✕ close) left of the `ESC` hint in the header band
    /// (painted only on the modal surface; the full-viewport HUD is already
    /// display-filling).
    pub expand: Rect,
}

/// Derives [`ShellGeometry`] for `resolved` on `screen`; `panel_size` is
/// the desired modal panel size, clamped to the screen minus margins. With
/// `expanded` the modal ignores `panel_size` and fills the display area
/// with a tiny [`EXPANDED_MARGIN`] outer margin (F1).
pub fn shell_geometry(
    resolved: ResolvedMode,
    screen: Rect,
    panel_size: Vec2,
    expanded: bool,
) -> ShellGeometry {
    let panel = match resolved {
        // F1: expanded — the panel fills the display area (tiny margin).
        ResolvedMode::InlineModal if expanded => {
            let w = (screen.width() - 2.0 * EXPANDED_MARGIN).max(0.0);
            let h = (screen.height() - 2.0 * EXPANDED_MARGIN).max(0.0);
            Rect::from_min_size(
                screen.center() - Vec2::new(w / 2.0, h / 2.0),
                Vec2::new(w, h),
            )
        }
        ResolvedMode::InlineModal => {
            let w = (screen.width() - 2.0 * SCREEN_MARGIN)
                .min(panel_size.x)
                .max(0.0);
            let h = (screen.height() - 2.0 * SCREEN_MARGIN)
                .min(panel_size.y)
                .max(0.0);
            Rect::from_min_size(
                screen.center() - Vec2::new(w / 2.0, h / 2.0),
                Vec2::new(w, h),
            )
        }
        // Full-viewport HUD (and the NativeWindow fallback): whole screen.
        ResolvedMode::InlineFull | ResolvedMode::NativeWindow => screen,
    };
    let header_rule_y = panel.min.y + HEADER_H;
    // Full view runs the content flush to the bottom edge; the modal keeps
    // a PAD inset. Degenerate screens clamp instead of inverting the rect.
    let content_bottom = match resolved {
        ResolvedMode::InlineModal => panel.max.y - PAD,
        ResolvedMode::InlineFull | ResolvedMode::NativeWindow => panel.max.y,
    };
    let content_top = (header_rule_y + 1.0 + CONTENT_GAP).min(content_bottom);
    let content_left = (panel.min.x + PAD).min(panel.max.x - PAD);
    let content = Rect::from_min_max(
        Pos2::new(content_left, content_top),
        Pos2::new(panel.max.x - PAD, content_bottom),
    );
    let close = Rect::from_min_size(
        Pos2::new(panel.max.x - PAD - CLOSE, panel.min.y + PAD - 3.0),
        Vec2::new(CLOSE, CLOSE),
    );
    // F1: the expand/restore button — right-to-left cluster: ✕, CLOSE_GAP,
    // the reserved ESC zone, EXPAND_GAP, then the unframed button (FUP4).
    let expand = Rect::from_min_size(
        Pos2::new(
            panel.max.x - PAD - CLOSE - CLOSE_GAP - ESC_ZONE - EXPAND_GAP - EXPAND,
            panel.min.y + PAD + TEXT_H / 2.0 - EXPAND / 2.0,
        ),
        Vec2::splat(EXPAND),
    );
    ShellGeometry {
        panel,
        header_rule_y,
        content,
        close,
        expand,
    }
}

/// Per-frame chrome inputs for [`show_detail_shell`], bundled as a struct
/// to keep it under the workspace `too_many_arguments` lint (same pattern
/// as [`crate::widgets::cpu::CpuPaint`]).
pub struct ShellSpec<'a> {
    /// Configured presentation mode, resolved against the viewport by
    /// [`resolve_mode`].
    pub mode: DetailWindowMode,
    /// Bold header title (left side of the header band).
    pub title: &'a str,
    /// Right-aligned secondary header meta (an empty string hides it).
    pub meta: &'a str,
    /// Desired modal panel size; clamped to the screen minus margins.
    pub panel_size: Vec2,
    /// F1: stable identity of this shell for the persisted expand toggle
    /// (egui memory; `"sysinfo"`, `"settings"`, `"disk"`, `"global_net"`,
    /// `"file_usage"`, …). Each surface keeps its own expand state.
    pub id: &'a str,
}

/// F1: egui-memory key of a shell's persisted expand toggle.
fn expand_id(id: &str) -> egui::Id {
    egui::Id::unique(("ott_detail_shell_expanded", id))
}

/// F1: the persisted expand state for shell `id` (`false` until first
/// toggled). Lives in egui memory so every detail modal gets the toggle
/// without app-layer state plumbing.
pub(super) fn expanded_state(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(expand_id(id)))
        .unwrap_or(false)
}

/// F1: flips and returns the persisted expand state for shell `id`; the
/// next frame's [`shell_geometry`] fills the display area when `true`.
pub(super) fn toggle_expanded(ctx: &egui::Context, id: &str) -> bool {
    let now = !expanded_state(ctx, id);
    ctx.data_mut(|d| d.insert_temp(expand_id(id), now));
    now
}

/// Shows the detail surface per `spec.mode`: paints the shared chrome and
/// hands the content rect to `render_fn`. Returns `true` when the user
/// asked to close it (✕ button or `Esc`).
///
/// F1: on the modal surface the header carries the expand/restore button
/// (`spec.id` keys the persisted toggle); clicking it fills the display
/// area from the next frame. The full-viewport HUD is already display-
/// filling and paints no expand button.
pub fn show_detail_shell(
    ui: &mut egui::Ui,
    screen: Rect,
    spec: &ShellSpec<'_>,
    render_fn: &mut dyn FnMut(&mut egui::Ui, Rect),
) -> bool {
    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        return true;
    }
    match resolve_mode(spec.mode, screen) {
        ResolvedMode::InlineModal => paint_modal(ui, screen, spec, render_fn),
        // NativeWindow: best-effort opt-in (ARCHITECTURE.md §3). Real OS
        // windows need a `'static + Send + Sync` viewport callback, which
        // the borrowed inline closure cannot be — the app layer drives
        // them via `show_native_detail_window`. The shell degrades to the
        // full-viewport surface (never panics, headless included).
        ResolvedMode::InlineFull | ResolvedMode::NativeWindow => {
            paint_full(ui, screen, spec, render_fn)
        }
    }
}

/// Centered modal surface: dimmed backdrop + panel + T35 chrome (S1).
fn paint_modal(
    ui: &mut egui::Ui,
    screen: Rect,
    spec: &ShellSpec<'_>,
    render_fn: &mut dyn FnMut(&mut egui::Ui, Rect),
) -> bool {
    let expanded = expanded_state(ui.ctx(), spec.id);
    let geo = shell_geometry(ResolvedMode::InlineModal, screen, spec.panel_size, expanded);
    // Backdrop: dims the dashboard and absorbs clicks meant for widgets
    // behind the shell (allocated first, so hit-tests resolve to it).
    ui.allocate_rect(screen, Sense::click());
    {
        ui.painter()
            .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
        ui.painter().rect_filled(geo.panel, 0.0, theme::BG);
        ui.painter().rect_stroke(
            geo.panel,
            0.0,
            Stroke::new(1.0, theme::SECONDARY),
            StrokeKind::Middle,
        );
        paint_header(ui, &geo, spec.title, spec.meta);
    }
    if paint_close(ui, &geo) {
        return true;
    }
    paint_expand_button(ui, &geo, spec.id);
    render_fn(ui, geo.content);
    false
}

/// Full-viewport HUD surface: BG fill + header hairline (S1). F1: no
/// expand button — the surface already fills the display.
fn paint_full(
    ui: &mut egui::Ui,
    screen: Rect,
    spec: &ShellSpec<'_>,
    render_fn: &mut dyn FnMut(&mut egui::Ui, Rect),
) -> bool {
    let geo = shell_geometry(ResolvedMode::InlineFull, screen, Vec2::ZERO, false);
    // Absorb clicks meant for the dashboard behind the full view.
    ui.allocate_rect(screen, Sense::click());
    {
        ui.painter().rect_filled(screen, 0.0, theme::BG);
        paint_header(ui, &geo, spec.title, spec.meta);
        ui.painter().hline(
            (screen.min.x)..=(screen.max.x),
            geo.header_rule_y,
            Stroke::new(1.0, theme::SECONDARY),
        );
    }
    if paint_close(ui, &geo) {
        return true;
    }
    render_fn(ui, geo.content);
    false
}

/// Header band (both surfaces): bold title left; right meta (anchored left
/// of the F1 expand button), dim `ESC` hint and the ✕ button (painted by the
/// caller) right-to-left.
fn paint_header(ui: &mut egui::Ui, geo: &ShellGeometry, title: &str, meta: &str) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = geo.panel.min.y + PAD + TEXT_H / 2.0;
    label_node(ctx, title);
    painter.text(
        Pos2::new(geo.panel.min.x + PAD, cy),
        Align2::LEFT_CENTER,
        title,
        theme::exo_bold(theme::TITLE_SIZE),
        theme::PRIMARY,
    );

    let esc_font = theme::exo(ESC_SIZE);
    let esc_right = geo.close.min.x - CLOSE_GAP;
    label_node(ctx, ESC_HINT);
    painter.text(
        Pos2::new(esc_right, cy),
        Align2::RIGHT_CENTER,
        ESC_HINT,
        esc_font,
        theme::INK_DIM,
    );

    let meta_right = geo.expand.min.x - CLOSE_GAP;
    if !meta.is_empty() {
        label_node(ctx, meta);
        painter.text(
            Pos2::new(meta_right, cy),
            Align2::RIGHT_CENTER,
            meta,
            theme::exo(META_SIZE),
            theme::INK_SUB,
        );
    }
}

/// F1: the expand/restore button — the unframed bracket glyph (FUP4: matched
/// to the ✕ close grammar) left of the `ESC` hint. Clicking flips the shell's
/// persisted expand state (egui memory, keyed by `id`); the next frame's
/// geometry fills the display area.
fn paint_expand_button(ui: &mut egui::Ui, geo: &ShellGeometry, id: &str) {
    let expanded = expanded_state(ui.ctx(), id);
    // Q5 grammar: clickable chrome — pointing-hand cursor on hover.
    let resp = ui
        .allocate_rect(geo.expand, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(geo.expand, 0.0, processes::over(theme::BG, 0.1));
    }
    paint_expand_icon(painter, geo.expand, expanded, resp.hovered());
    label_node(ui.ctx(), if expanded { "Restore" } else { "Expand" });
    if resp.clicked() {
        toggle_expanded(ui.ctx(), id);
    }
}

/// Top-right close (✕) drawn as two strokes (font-glyph independent),
/// same chrome as the Process Detail modal.
fn paint_close(ui: &mut egui::Ui, geo: &ShellGeometry) -> bool {
    // Q5: the ✕ is clickable — pointing-hand cursor on hover.
    let resp = ui
        .allocate_rect(geo.close, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(geo.close, 0.0, processes::over(theme::BG, 0.1));
    }
    let c = geo.close.center();
    let d = 7.0;
    let stroke = Stroke::new(1.5, theme::PRIMARY);
    painter.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    painter.line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
    label_node(ui.ctx(), "Close");
    resp.clicked()
}

/// Registers painter-only text as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (same pattern as the other widgets, T4).
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("detail_shell_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Whether this runtime can host real native OS viewports: gated on
/// `OTT_HEADLESS` (CI shrinks the root to 1×1 — ARCHITECTURE.md §3) and
/// egui's own `embed_viewports` flag (true on web/softbuffer backends, and
/// on fresh contexts used by headless tests).
pub fn native_viewports_available(ctx: &egui::Context) -> bool {
    std::env::var_os("OTT_HEADLESS").is_none() && !ctx.embed_viewports()
}

/// Best-effort native OS window for a detail surface (ARCHITECTURE.md §2–§3).
///
/// Wraps [`egui::Context::show_viewport_deferred`]: call it **every frame**
/// while the surface is open; egui repaints the viewport independently.
/// Returns `false` (and does nothing) when this runtime cannot host native
/// viewports — headless CI (`OTT_HEADLESS`), softbuffer/web fallbacks
/// (`Context::embed_viewports`) — so callers can degrade to an inline
/// surface. Never panics.
///
/// Caveats (ARCHITECTURE.md §3): one winit window + swapchain per viewport
/// (FPS scales with window count); Wayland ignores programmatic geometry
/// and reports stale AT-SPI extents after a resize (egui #9332);
/// web/wasm unsupported. Opt-in power-user feature only.
pub fn show_native_detail_window<F>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    inner_size: [f32; 2],
    render: F,
) -> bool
where
    F: Fn(&mut egui::Ui, egui::ViewportClass) + Send + Sync + 'static,
{
    if !native_viewports_available(ctx) {
        return false;
    }
    ctx.show_viewport_deferred(
        egui::ViewportId::from_hash_of(id),
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(inner_size),
        render,
    );
    true
}

#[cfg(test)]
mod tests;
