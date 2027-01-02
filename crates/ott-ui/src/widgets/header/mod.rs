//! W1b (Round 4 Option C): the unified top title bar — the 44px chrome band
//! locked by the approved `refactor/research/v0139_design/top_bar_mocks/
//! build_top_bar_r4.py` mock.
//!
//! One 44px band, one left title, one right rail:
//!
//! * **Left** — the Fastfetch-matched `user@hostname` title (dim `@`,
//!   clickable SysInfo trigger; honest degrade to the hostname alone when no
//!   username carries, and to the `OVER·THE·TOP` brand wordmark when the
//!   identity carries no hostname).
//! * **Right rail** (right → left, uniform 16px rhythm) — Tuck 4 (the
//!   machined hide glyph replacing the old `×`), Gear 4 (hex-bolt settings),
//!   the borderless alert group (triangle + count — the drawer trigger) and
//!   the local 12/24-hour clock (the W1a formatter). R6: the S4 sharp info
//!   square seats 8px right of the `user@hostname` title (the shared
//!   SysInfo trigger), every clickable icon flips crisp white on hover, and
//!   Battery/wattage, `LINK n%` and `SESSION h:mm` stay retired from the
//!   bar.
//!
//! The alert grammar is the harmonized Round 4 family — **one pen**: every
//! stroked edge (triangle sides, hex outline, bore ring, chevron, tuck bar)
//! shares the uniform [`ICON_STROKE`] width and the ~13px optical box, all
//! glyphs vertically centered on the rail centerline. **Quiet** (0 visible
//! alerts) reads a hollow dim triangle + a dim `0`; **firing** (≥1) flips
//! the whole group to `#c40606` — outline triangle + solid nested inner
//! micro-triangle + red count (E19 §12: the red fires strictly on the
//! active-firing indicator; zero outer box/border anywhere).
//!
//! The band fills with the exact [`theme::BG`] (merged into the canvas) and
//! is delimited solely by the D1 inset 1px [`theme::GUIDE_PRIMARY`] bottom
//! hairline (inset by [`layout::LATTICE_PADDING`] on both edges — flush
//! with the dashboard panel edges below); the P0.2
//! [`layout::TOP_BAR_HEIGHT`] reservation keeps every panel below it
//! (exactly 0px when the chrome gate is OFF — the OFF state leaves only
//! the borderless C1 Minimal Corner Un-Tuck: the quiet alert triangle +
//! count beside the inverted Tuck glyph, tucked inside the top-right
//! lattice margin).

mod paint;

#[cfg(test)]
mod tests;

use eframe::egui::{self, Pos2, Rect, Vec2};

use crate::{layout, theme, widgets::processes};

pub use paint::{paint_reopen_chip, paint_title_bar};

/// The bar band height — the P0.2 `TopBarReservation` itself (the band and
/// the reservation are the same number by construction, so the chrome can
/// never overlap the panels). W1b: Round 4 Option C steps it to 44px.
pub const BAR_HEIGHT: f32 = layout::TOP_BAR_HEIGHT;

/// The brand fallback title: the left title-bar text when the host identity
/// carries no (non-empty) hostname — the honest degradation, never a blank
/// title.
pub const BRAND_FALLBACK: &str = "OVER·THE·TOP";

// ── The one pen: harmonized Round 4 icon geometry (mock `build_top_bar_r4`) ──

/// The single stroke width every icon edge rasterizes with (triangle sides,
/// hex outline, bore ring, chevron, tuck bar — one pen weight).
pub const ICON_STROKE: f32 = 1.4;
/// Alert triangle: equilateral, half base width / apex→base edge offset
/// (stroke-inclusive box 13.4 × 11.8).
const TRI_HW: f32 = 6.0;
const TRI_DY: f32 = 5.2;
/// Stroke-inclusive alert-glyph box width (the rail's icon column).
const ICON_W: f32 = 13.4;
/// Gear 4: flat-top hex-bolt circumradius + the inner bore ring radius.
const HEX_R: f32 = 6.0;
const BORE_R: f32 = 2.3;
/// Tuck 4: top-bar half span + centerline offset from the icon center.
const TUCK_SPAN: f32 = 6.0;
const TUCK_BAR_DY: f32 = -4.3;
/// Tuck 4 chevron: apex edge offset, half width, apex→base edge height.
const TUCK_APEX_DY: f32 = -0.9;
const TUCK_CH_W: f32 = 5.2;
const TUCK_CH_H: f32 = 5.2;
/// The firing micro-triangle's scale about the glyph centroid.
const MICRO_SCALE: f32 = 0.45;

// ── R6: the S4 info square + the C1 corner un-tuck ──

/// S4 info square: the sharp frame's side (the harmonized 12px box, one
/// pen).
pub const INFO_BOX: f32 = 12.0;
/// The info square's gap right of the `user@hostname` title.
pub const INFO_GAP: f32 = 8.0;
/// The `i` glyph inside the frame: the dot's centre offset + radius and
/// the stem's vertical span (dot above, stem below).
const INFO_DOT_DY: f32 = -2.8;
const INFO_DOT_R: f32 = 0.9;
const INFO_STEM_TOP_DY: f32 = -0.9;
const INFO_STEM_BOT_DY: f32 = 3.4;
/// C1 corner un-tuck: the gap between the alert group and the inverted
/// Tuck glyph.
pub const CORNER_GAP: f32 = 12.0;
/// The C1 corner group's vertical centre — the lattice's guaranteed 25px
/// top margin's midpoint (zero reserved top-bar strip: the corner floats
/// over the bar-free layout, so it clears the panels at any band height).
const CORNER_CY: f32 = layout::LATTICE_PADDING / 2.0;

/// The icon hit-box side (the 16px click target centered on each glyph).
const ICON_HIT: f32 = 16.0;
/// The uniform rail gap between groups (the Round 4 rhythm).
const RAIL_GAP: f32 = 16.0;
/// The gap between the alert glyph and its count.
const COUNT_GAP: f32 = 6.0;

/// The title-bar title text for `username`/`hostname`: the Fastfetch-matched
/// `user@host` when both carry, the hostname alone when no username does,
/// the [`BRAND_FALLBACK`] wordmark when the hostname is blank — the single
/// resolution seam shared by the layout, the painter and the tests.
pub fn title_text(username: &str, hostname: &str) -> String {
    let user = username.trim();
    let host = hostname.trim();
    if host.is_empty() {
        BRAND_FALLBACK.to_owned()
    } else if user.is_empty() {
        host.to_owned()
    } else {
        format!("{user}@{host}")
    }
}

// ── Model ──────────────────────────────────────────────────────────────────

/// The alert group's honest state — derived from the firing stack:
/// **quiet** reads the hollow dim triangle + dim `0`, **firing** (any
/// instance) owns the only red on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertState {
    /// Zero visible alerts — the hollow dim triangle, the dim `0`.
    Quiet,
    /// Alerts firing — the `#c40606` outline + nested micro-triangle +
    /// red count.
    Firing,
}

impl AlertState {
    /// The state of a visible firing count.
    pub fn of(count: usize) -> Self {
        if count == 0 {
            AlertState::Quiet
        } else {
            AlertState::Firing
        }
    }
    /// The glyph + count ink (quiet stays dim — an honest zero never glows;
    /// firing owns the bar's only `#c40606`, E19 §12).
    pub fn ink(self) -> eframe::egui::Color32 {
        match self {
            AlertState::Quiet => theme::INK_DIM,
            AlertState::Firing => theme::ERROR,
        }
    }
}

/// One frame of title-bar data: the visible alert count + the local clock
/// readout + the host identity's username/hostname (the app owns the text
/// grammar; the widget lays out and paints).
#[derive(Debug, Clone, Default)]
pub struct HeaderFrame<'a> {
    /// The firing-alert count.
    pub count: usize,
    /// The local wall-clock readout (the W1a 12/24-hour formatter).
    pub clock: &'a str,
    /// The host identity's username — the title's `user` half; empty drops
    /// the `@host` down to the hostname alone.
    pub username: &'a str,
    /// The host identity's hostname — the title's `host` half; empty falls
    /// back to [`BRAND_FALLBACK`] via [`HeaderFrame::title`].
    pub hostname: &'a str,
}

impl HeaderFrame<'_> {
    /// The clickable title text: the resolved `user@host` / host / brand
    /// label ([`title_text`]).
    pub fn title(&self) -> String {
        title_text(self.username, self.hostname)
    }
}

/// A title-bar hit — the app dispatches these (the shells, the drawer, the
/// chrome toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderHit {
    /// The `user@hostname` title — open/toggle the System Info shell.
    Hostname,
    /// The Gear 4 glyph — open the Settings shell.
    Gear,
    /// The Tuck 4 glyph — hide the chrome.
    Tuck,
    /// The OFF-state reopen chip — show the chrome.
    Reopen,
    /// The alert group (triangle + count) — toggle the dropdown drawer.
    Drawer,
}

// ── Pure layout (shared by the painter and the tests) ─────────────────────

/// The title bar's horizontal inset — the dashboard's **outer lattice
/// margin** (`LATTICE_PADDING + lattice_margin(w)`): the left title aligns
/// with the left edge of the panels below and the right rail with their
/// right edge, at every viewport width (the bar never hugs the window
/// edges). The single seam shared by the title, the right rail and the
/// OFF-state reopen chip.
pub fn outer_inset(screen_width: f32) -> f32 {
    layout::LATTICE_PADDING + layout::lattice_margin(screen_width)
}

/// The resolved title-bar layout: every straddling element's box in one
/// flow (measure-then-paint), so the painter and the zero-overlap tests
/// share one geometry.
#[derive(Debug, Clone)]
pub struct TitleBarRects {
    /// The `user@hostname` title's box (left-anchored — the SysInfo-shell
    /// click trigger).
    pub title: Rect,
    /// The S4 info square's box (R6: 8px right of the title — it shares
    /// the SysInfo trigger + hover).
    pub info: Rect,
    /// The local clock readout's box.
    pub clock: Rect,
    /// The alert group's box (triangle glyph + count — the drawer trigger).
    pub alerts: Rect,
    /// The Gear 4 hit box.
    pub gear: Rect,
    /// The Tuck 4 hit box.
    pub tuck: Rect,
}

/// A 16px icon hit box right-anchored at `right_x`, vertically centred on
/// `cy` (the rail's uniform click target).
fn icon_box(right_x: f32, cy: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(right_x - ICON_HIT, cy - ICON_HIT / 2.0),
        Vec2::splat(ICON_HIT),
    )
}

/// The band's vertical centerline.
fn band_cy(screen: Rect) -> f32 {
    screen.min.y + BAR_HEIGHT / 2.0
}

/// Pure Tuck 4 layout: the rightmost rail hit box, right-anchored at the
/// dashboard's outer lattice margin ([`outer_inset`]).
pub fn tuck_rect(screen: Rect) -> Rect {
    icon_box(screen.max.x - outer_inset(screen.width()), band_cy(screen))
}

/// Pure Gear 4 layout: the hit box left of the Tuck at the uniform
/// [`RAIL_GAP`] rhythm.
pub fn gear_rect(screen: Rect) -> Rect {
    icon_box(tuck_rect(screen).min.x - RAIL_GAP, band_cy(screen))
}

/// The alert count's readout font.
fn count_font() -> egui::FontId {
    theme::exo_bold(theme::TAG_SIZE)
}

/// The title's font (the mock's medium-weight rail type).
fn title_font() -> egui::FontId {
    theme::exo_medium(theme::LABEL_SIZE)
}

/// The clock readout's font.
fn clock_font() -> egui::FontId {
    theme::exo_medium(theme::LABEL_SIZE)
}

/// Pure alert-group layout: the triangle glyph column + the count,
/// right-anchored left of the Gear at the [`RAIL_GAP`] rhythm (the drawer
/// trigger — its click dispatches [`HeaderHit::Drawer`]). Shared by the
/// resolved layout and the snapshot harness's click anchor.
pub fn alerts_rect(ctx: &egui::Context, screen: Rect, count: usize) -> Rect {
    let cy = band_cy(screen);
    let right = gear_rect(screen).min.x - RAIL_GAP;
    let w = ICON_W + COUNT_GAP + processes::measure(ctx, count_font(), &count.to_string());
    Rect::from_min_size(
        Pos2::new(right - w, cy - ICON_HIT / 2.0),
        Vec2::new(w, ICON_HIT),
    )
}

/// Pure hostname-title layout: the clickable left title's rect — left-
/// anchored at the dashboard's outer lattice margin ([`outer_inset`]),
/// vertically centred in the band, sized to the resolved `user@host` label
/// ([`title_text`]). The shared geometry for the painter, the tests and the
/// snapshot harness's click anchor.
pub fn title_rect(ctx: &egui::Context, screen: Rect, username: &str, hostname: &str) -> Rect {
    let cy = band_cy(screen);
    let w = processes::measure(ctx, title_font(), &title_text(username, hostname));
    Rect::from_min_size(
        Pos2::new(outer_inset(screen.width()), cy - theme::LABEL_SIZE / 2.0),
        Vec2::new(w, theme::LABEL_SIZE),
    )
}

/// Pure S4 info-square layout: the 12px sharp frame [`INFO_GAP`] right of
/// the resolved title box, vertically centred on the band — the square
/// shares the title's SysInfo trigger (the click dispatches
/// [`HeaderHit::Hostname`], the hover flips it crisp white).
pub fn info_rect(ctx: &egui::Context, screen: Rect, frame: &HeaderFrame<'_>) -> Rect {
    let title = title_rect(ctx, screen, frame.username, frame.hostname);
    Rect::from_min_size(
        Pos2::new(title.max.x + INFO_GAP, band_cy(screen) - INFO_BOX / 2.0),
        Vec2::splat(INFO_BOX),
    )
}

/// Pure C1 corner un-tuck layout: the borderless alert triangle + count +
/// [`CORNER_GAP`] + the inverted Tuck glyph, right-aligned at the lattice
/// margin (`screen.max.x - layout::LATTICE_PADDING` — zero reserved
/// top-bar strip) and vertically centred in the lattice's 25px top margin
/// ([`CORNER_CY`]). The click rect covers the whole quiet corner group.
pub fn reopen_chip_rect(ctx: &egui::Context, screen: Rect, count: usize) -> Rect {
    let text_w = processes::measure(ctx, count_font(), &count.to_string());
    let w = ICON_W + COUNT_GAP + text_w + CORNER_GAP + ICON_W;
    Rect::from_min_size(
        Pos2::new(
            screen.max.x - layout::LATTICE_PADDING - w,
            screen.min.y + CORNER_CY - ICON_HIT / 2.0,
        ),
        Vec2::new(w, ICON_HIT),
    )
}

/// Resolve the full title-bar layout for `frame` on `screen`: the right rail
/// anchors right-to-left (tuck → gear → alerts → clock) at the uniform
/// [`RAIL_GAP`] rhythm, the title anchors left at the outer inset, and the
/// S4 info square rides 8px right of the title.
pub fn title_bar_layout(
    ctx: &egui::Context,
    screen: Rect,
    frame: &HeaderFrame<'_>,
) -> TitleBarRects {
    let cy = band_cy(screen);
    let tuck = tuck_rect(screen);
    let gear = gear_rect(screen);
    let alerts = alerts_rect(ctx, screen, frame.count);
    let clock_w = processes::measure(ctx, clock_font(), frame.clock);
    let clock = Rect::from_min_size(
        Pos2::new(
            alerts.min.x - RAIL_GAP - clock_w,
            cy - theme::LABEL_SIZE / 2.0,
        ),
        Vec2::new(clock_w, theme::LABEL_SIZE),
    );
    let title = title_rect(ctx, screen, frame.username, frame.hostname);
    let info = info_rect(ctx, screen, frame);
    TitleBarRects {
        title,
        info,
        clock,
        alerts,
        gear,
        tuck,
    }
}
