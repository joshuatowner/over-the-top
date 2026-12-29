//! T9 (Option 1 — Right Chip Rail): the unified top title bar — the
//! `steered_3` "Atmospheric Minimal" rail folded around the alerts story
//! (`refactor/research/v0132_polish/titlebar_alerts_mocks/opt1_*`).
//!
//! One 36px chrome band replaces the old separate alerts bar: the computer's
//! hostname left (the clickable title — it opens the SysInfo detail view;
//! the `OVER·THE·TOP` brand wordmark is the fallback when the host identity
//! carries no hostname), the quiet right rail carrying the host / session
//! strip, the state-colored alerts chip and the `i` / gear / `×` cluster
//! (SysInfo / Settings / hide). The alerts story lives in the chip + the
//! floating dropdown drawer ([`crate::widgets::alerts_drawer`]) — the
//! ticker-pill band is gone, its details one click away.
//!
//! The chip grammar (opt1): a 24×18 sharp count box whose frame steps with
//! the honest state — **calm** (0) a dim `#4D4D4D` frame + dim digit,
//! **warn** (1–2, nothing crit) a crisp `#9A9A9A` frame + white digit,
//! **critical** a `#c40606` frame + a 5px red status dot + a red `CRIT`
//! token (E19 §12: `#c40606` fires strictly on the active-firing
//! indicator). The session strip degrades honestly (`LINK ——` without a
//! detected link speed) and drops first when the canvas is too tight.
//!
//! The band fills with the exact [`theme::BG`] (merged into the canvas) and
//! is delimited solely by a 1px [`theme::GUIDE_PRIMARY`] bottom hairline;
//! the P0.2 [`layout::TOP_BAR_HEIGHT`] reservation keeps every panel below
//! it (exactly 0px when the chrome gate is OFF — the OFF state leaves only
//! the dim corner reopen chip, `ALERTS <n> · ALT+A`).

mod paint;

#[cfg(test)]
mod tests;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use crate::{layout, theme, widgets::processes};

pub use paint::{paint_reopen_chip, paint_title_bar};

/// The bar band height — the P0.2 `TopBarReservation` itself (the band and
/// the reservation are the same number by construction, so the chrome can
/// never overlap the panels).
pub const BAR_HEIGHT: f32 = layout::TOP_BAR_HEIGHT;

/// The brand fallback title: the left title-bar text when the host identity
/// carries no (non-empty) hostname — the honest degradation, never a blank
/// title.
pub const BRAND_FALLBACK: &str = "OVER·THE·TOP";

/// The title-bar title text for `hostname`: the hostname (trimmed) when
/// present, else [`BRAND_FALLBACK`] — the single resolution seam shared by
/// the layout, the painter and the tests.
pub fn title_text(hostname: &str) -> &str {
    let trimmed = hostname.trim();
    if trimmed.is_empty() {
        BRAND_FALLBACK
    } else {
        trimmed
    }
}

/// Chip height (the refined grammar: 18px, centred in the band).
const CHIP_H: f32 = 18.0;
/// Chip vertical offset inside the band: `(BAR_HEIGHT − CHIP_H) / 2` — the
/// chips stay centred at any band height.
const CHIP_Y: f32 = (BAR_HEIGHT - CHIP_H) / 2.0;
/// The OFF-state reopen chip's vertical anchor: centred inside the lattice's
/// guaranteed 25px top margin — the chip floats over the bar-free layout, so
/// it clears the panels at any band height.
const REOPEN_Y: f32 = (layout::LATTICE_PADDING - CHIP_H) / 2.0;
/// Uniform gap between chips and groups (the refined 8px rhythm).
const CHIP_GAP: f32 = 8.0;
/// Count chip width (the 24px sharp chip).
const COUNT_W: f32 = 24.0;
/// Right-cluster chip side (18×18 sharp frames).
const CLUSTER_CHIP: f32 = 18.0;
/// The critical status dot's side (the opt1 5px square).
const DOT: f32 = 5.0;
/// Gap between the `ALERTS` tag and the crit group.
const TAG_GAP: f32 = 10.0;
/// Gap between the session strip and the `ALERTS` tag.
const SESSION_GAP: f32 = 12.0;
/// Minimum clearance between the wordmark and the session strip (the
/// strip drops when the canvas cannot carry both).
const MIN_CLEARANCE: f32 = 12.0;

// ── Model ──────────────────────────────────────────────────────────────────

/// The alerts chip's honest state — derived from the visible (non-snoozed)
/// firing stack: calm reads a dim `0`, warn stays white/grey (never red),
/// critical owns the only red on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipState {
    /// Zero visible alerts — the dim `0` box, no dot.
    Calm,
    /// Alerts firing, none crit — crisp white/grey count, no dot.
    Warn,
    /// A crit instance fires — `#c40606` frame + dot + `CRIT` token.
    Critical,
}

impl ChipState {
    /// The state of a `(count, crit)` stack.
    pub fn of(count: usize, crit: bool) -> Self {
        match (count, crit) {
            (_, true) => ChipState::Critical,
            (0, _) => ChipState::Calm,
            _ => ChipState::Warn,
        }
    }
    /// The count box's frame stroke.
    pub fn frame(self) -> Color32 {
        match self {
            ChipState::Calm => theme::GUIDE_PRIMARY,
            ChipState::Warn => theme::INK_SUB,
            ChipState::Critical => theme::ERROR,
        }
    }
    /// The count digit's ink (calm stays dim — an honest zero never glows).
    pub fn digit(self) -> Color32 {
        match self {
            ChipState::Calm => theme::INK_DIM,
            ChipState::Warn | ChipState::Critical => theme::INK_PRIMARY,
        }
    }
}

/// One frame of title-bar data: the visible alert count + the crit flag +
/// the pre-formatted session strip + the host hostname (the app owns the
/// text grammar; the widget lays out and paints).
#[derive(Debug, Clone, Default)]
pub struct HeaderFrame<'a> {
    /// The visible (non-snoozed) firing-alert count.
    pub count: usize,
    /// Whether any visible instance is crit.
    pub crit: bool,
    /// The session strip (`HH:MM UTC · LINK n% · SESSION h:mm`).
    pub session: &'a str,
    /// The computer's hostname — the clickable left title; empty falls back
    /// to [`BRAND_FALLBACK`] via [`HeaderFrame::title`].
    pub hostname: &'a str,
}

impl HeaderFrame<'_> {
    /// The clickable title text: the hostname when present, else the
    /// [`BRAND_FALLBACK`] wordmark (the empty-identity degradation).
    pub fn title(&self) -> &str {
        title_text(self.hostname)
    }
}

/// A title-bar hit — the app dispatches these (the shells, the drawer, the
/// chrome toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderHit {
    /// The hostname title — open/toggle the System Info shell (the same
    /// seam as the `i` chip and the `i` key binding).
    Hostname,
    /// The `i` chip — open the System Info shell.
    Info,
    /// The gear chip — open the Settings shell.
    Gear,
    /// The `×` chip — hide the chrome.
    Close,
    /// The OFF-state reopen chip — show the chrome.
    Reopen,
    /// The alerts chip — toggle the dropdown alerts drawer.
    Drawer,
}

// ── Pure layout (shared by the painter and the tests) ─────────────────────

/// The title bar's horizontal inset — the dashboard's **outer lattice
/// margin** (`LATTICE_PADDING + lattice_margin(w)`): the left title aligns
/// with the left edge of the panels below and the right cluster with their
/// right edge, at every viewport width (the bar never hugs the window
/// edges). The single seam shared by the title, the right cluster and the
/// OFF-state reopen chip.
pub fn outer_inset(screen_width: f32) -> f32 {
    layout::LATTICE_PADDING + layout::lattice_margin(screen_width)
}

/// The resolved title-bar layout: every straddling element's box in one
/// flow (measure-then-paint, the chip grammar at the bar-local sizes), so
/// the painter and the zero-overlap tests share one geometry.
#[derive(Debug, Clone)]
pub struct TitleBarRects {
    /// The hostname title's box (left-anchored, vertically centred — the
    /// SysInfo-shell click trigger).
    pub title: Rect,
    /// The session strip's box — `None` when the canvas is too tight for it.
    pub session: Option<Rect>,
    /// The `ALERTS` tag's box.
    pub label: Rect,
    /// The red `CRIT` token's box — `Some` only in the critical state.
    pub crit_token: Option<Rect>,
    /// The 5px status dot's box — `Some` only in the critical state.
    pub dot: Option<Rect>,
    /// The 24×18 count chip (the drawer trigger).
    pub chip: Rect,
    /// The `i` / gear / `×` cluster (left → right).
    pub cluster: [Rect; 3],
}

/// Pure hostname-title layout: the clickable left title's rect — left-
/// anchored at the dashboard's outer lattice margin ([`outer_inset`]),
/// vertically centred in the band, sized to the resolved title text
/// ([`title_text`]). The shared geometry for the painter, the tests and the
/// snapshot harness's click anchor (the same pure-layout pattern as
/// [`count_chip_rect`]).
pub fn title_rect(ctx: &egui::Context, screen: Rect, hostname: &str) -> Rect {
    let cy = screen.min.y + BAR_HEIGHT / 2.0;
    let w = processes::measure(ctx, wordmark_font(), title_text(hostname));
    Rect::from_min_size(
        Pos2::new(outer_inset(screen.width()), cy - theme::LABEL_SIZE / 2.0),
        Vec2::new(w, theme::LABEL_SIZE),
    )
}

/// Pure right-cluster layout: the `i` / gear / `×` chip rects (left →
/// right), right-anchored at the dashboard's outer lattice margin
/// ([`outer_inset`]).
pub fn cluster_rects(screen: Rect) -> [Rect; 3] {
    let y = screen.min.y + CHIP_Y;
    let x_close = screen.max.x - outer_inset(screen.width()) - CLUSTER_CHIP;
    let x_gear = x_close - CHIP_GAP - CLUSTER_CHIP;
    let x_info = x_gear - CHIP_GAP - CLUSTER_CHIP;
    [
        Rect::from_min_size(Pos2::new(x_info, y), Vec2::splat(CLUSTER_CHIP)),
        Rect::from_min_size(Pos2::new(x_gear, y), Vec2::splat(CLUSTER_CHIP)),
        Rect::from_min_size(Pos2::new(x_close, y), Vec2::splat(CLUSTER_CHIP)),
    ]
}

/// Pure count-chip layout: the 24×18 sharp chip, right-anchored left of the
/// `i` cluster (AL5/T9: the drawer trigger — its click dispatches
/// [`HeaderHit::Drawer`]).
pub fn count_chip_rect(_ctx: &egui::Context, screen: Rect) -> Rect {
    let [info, _, _] = cluster_rects(screen);
    Rect::from_min_size(
        Pos2::new(info.min.x - CHIP_GAP - COUNT_W, screen.min.y + CHIP_Y),
        Vec2::new(COUNT_W, CHIP_H),
    )
}

/// The OFF-state reopen chip's label (E19: the corner toggle doubles as the
/// count hint).
fn reopen_label(count: usize) -> String {
    format!("ALERTS {count} · ALT+A")
}

/// Pure reopen-chip layout: the rect for the OFF-state corner chip showing
/// `count` active alerts, right-anchored at the **same horizontal inset as
/// the ON-state chip column** ([`outer_inset`] — AB-3: the toggle must not
/// visibly shift between the two chrome states) and vertically centred in
/// the lattice's top margin ([`REOPEN_Y`]) so it clears the panels at any
/// band height.
pub fn reopen_chip_rect(ctx: &egui::Context, screen: Rect, count: usize) -> Rect {
    let label = reopen_label(count);
    let text_w = processes::measure(ctx, theme::exo(theme::LABEL_SIZE), &label);
    let w = 16.0 + text_w;
    Rect::from_min_size(
        Pos2::new(
            screen.max.x - outer_inset(screen.width()) - w,
            screen.min.y + REOPEN_Y,
        ),
        Vec2::new(w, CHIP_H),
    )
}

/// The hostname title's font (the mock's 12px mid-tone rail type).
fn wordmark_font() -> egui::FontId {
    theme::exo(theme::LABEL_SIZE)
}

/// The `ALERTS` tag's font.
fn tag_font() -> egui::FontId {
    theme::exo(theme::TAG_SIZE)
}

/// The session strip's font.
fn session_font() -> egui::FontId {
    theme::exo(theme::MICRO_SIZE)
}

/// The crit token's font.
fn crit_font() -> egui::FontId {
    theme::exo(theme::MICRO_SIZE)
}

/// Resolve the full title-bar layout for `frame` on `screen`: the right rail
/// anchors right-to-left (cluster → chip → crit group → tag → session), the
/// hostname title anchors left, and the session strip drops when the canvas
/// cannot carry both (honest degradation — the chip + tag always fit:
/// ~120px).
pub fn title_bar_layout(
    ctx: &egui::Context,
    screen: Rect,
    frame: &HeaderFrame<'_>,
) -> TitleBarRects {
    // Band-local vertical anchor: the chrome band is the top `BAR_HEIGHT`
    // of the screen (the painter fills exactly that band).
    let cy = screen.min.y + BAR_HEIGHT / 2.0;
    let cluster = cluster_rects(screen);
    let chip = count_chip_rect(ctx, screen);
    let state = ChipState::of(frame.count, frame.crit);
    let crit = state == ChipState::Critical;
    let mut right = chip.min.x - CHIP_GAP;
    let mut dot = None;
    let mut crit_token = None;
    if crit {
        let dot_w = DOT;
        dot = Some(Rect::from_min_size(
            Pos2::new(right - dot_w, cy - DOT / 2.0),
            Vec2::splat(DOT),
        ));
        right -= dot_w + 6.0;
        let w = processes::measure(ctx, crit_font(), "CRIT");
        crit_token = Some(Rect::from_min_size(
            Pos2::new(right - w, cy - theme::MICRO_SIZE / 2.0),
            Vec2::new(w, theme::MICRO_SIZE),
        ));
        right -= w + 6.0;
    }
    let label_w = processes::measure(ctx, tag_font(), "ALERTS");
    let label = Rect::from_min_size(
        Pos2::new(right - TAG_GAP - label_w, cy - theme::TAG_SIZE / 2.0),
        Vec2::new(label_w, theme::TAG_SIZE),
    );
    let session_w = processes::measure(ctx, session_font(), frame.session);
    let title = title_rect(ctx, screen, frame.hostname);
    let session = {
        let left = label.min.x - SESSION_GAP - session_w;
        if left >= title.max.x + MIN_CLEARANCE {
            Some(Rect::from_min_size(
                Pos2::new(left, cy - theme::MICRO_SIZE / 2.0),
                Vec2::new(session_w, theme::MICRO_SIZE),
            ))
        } else {
            None
        }
    };
    TitleBarRects {
        title,
        session,
        label,
        crit_token,
        dot,
        chip,
        cluster,
    }
}
