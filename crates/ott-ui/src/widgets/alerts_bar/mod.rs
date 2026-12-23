//! AL4: the toggleable global alerts bar — the refined 30px top band
//! (`refactor/research/impl_refs/ALERTS_BAR_REFINED.md`, the AL3 spec).
//!
//! The bar merges into the charcoal canvas (exact [`theme::BG`] fill — the
//! r2 `#2D2D2D` strip is gone) and is delimited solely by a 1px
//! [`theme::GUIDE_PRIMARY`] bottom hairline; the P0.2
//! [`layout::TOP_BAR_HEIGHT`] reservation keeps every panel below the band
//! (exactly 0px when OFF). Ticker pills speak the P0.1 annunciator grammar
//! (sharp frame + 4px LED square + label) at the bar-local 12px
//! [`theme::LABEL_SIZE`] — P0.1's `ChipTone` carries 10px micro text and
//! does not match the refined bar tones, so the pill tones live here:
//!
//! - **Firing crit** — `#c40606` frame + **filled** LED, white ink: the only
//!   red on the bar (E19 §12: `#c40606` fires only on the active-firing
//!   indicator).
//! - **Firing warn** — `#4D4D4D` frame, **filled** `#9A9A9A` LED, white ink
//!   (warn is never red).
//! - **Cooldown** — `#4D4D4D` frame, **hollow** `#9A9A9A` LED + ink.
//! - **Dormant** — `#4D4D4D` frame, **hollow** `#5C5C5C` LED + ink.
//!
//! The LED grammar unifies with the drawer's (AD-3): a **filled** square
//! means firing/fired, a **hollow** one means suppressed/idle — and every
//! pill keeps its 1px container, dormant included (AB-2: the quietest state
//! still speaks the pill grammar, the state living in the ink).
//!
//! The right cluster (14px right margin) carries the `i` / gear / `×`
//! chips; the count chip doubles as the AL5 alerts-drawer trigger (its
//! click dispatches [`BarHit::Drawer`]); the OFF state reserves exactly 0px
//! and leaves only the dim corner reopen chip (`ALERTS <n> · ALT+A`)
//! floating in the lattice margin (panels never start above
//! [`layout::LATTICE_PADDING`]). The app owns the E19 §12 pill text
//! grammar; this module lays out and paints the model it is handed and
//! reports the chip hits.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::{layout, theme, widgets::processes};

/// The bar band height — the P0.2 `TopBarReservation` itself (the 28–32px
/// refined band; the bar and the reservation are the same number by
/// construction, so the chrome can never overlap the panels).
pub const BAR_HEIGHT: f32 = layout::TOP_BAR_HEIGHT;

/// Chip/pill height (the refined grammar: 18px, centred in the band).
const CHIP_H: f32 = 18.0;
/// Chip vertical offset inside the band: `(30 − 18) / 2`.
const CHIP_Y: f32 = (BAR_HEIGHT - CHIP_H) / 2.0;
/// `ALERTS` tag left margin (the refined spec pins x=14).
const TAG_X: f32 = 14.0;
/// Gap between the `ALERTS` tag and the count chip.
const TAG_GAP: f32 = 12.0;
/// Right margin of the right cluster and the OFF-state reopen chip.
const RIGHT_MARGIN: f32 = 14.0;
/// Uniform gap between chips and pills (the refined 8px rhythm).
const CHIP_GAP: f32 = 8.0;
/// Pill side padding.
const PAD_X: f32 = 8.0;
/// Sharp 4px LED square side (P0.1 grammar — status glyphs are vectors,
/// never font glyphs; Exo lacks `●○▲`).
const LED: f32 = 4.0;
/// Gap between the LED and the label.
const LED_GAP: f32 = 6.0;
/// Count chip width (the 24px sharp chip replacing the r2 red disc).
const COUNT_W: f32 = 24.0;
/// Right-cluster chip side (18×18 sharp frames).
const CLUSTER_CHIP: f32 = 18.0;

// ── Model ──────────────────────────────────────────────────────────────────

/// One ticker pill's ink treatment — the refined bar grammar's four tones
/// (bar-local: the 12px [`theme::LABEL_SIZE`] text does not match P0.1's
/// `ChipTone` micro-caps chip).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    /// Firing crit: `#c40606` frame + filled LED, white ink — the only red
    /// on the bar (the active-firing status indicator).
    FiringCrit,
    /// Firing warn: `#4D4D4D` frame, filled `#9A9A9A` LED, white ink — warn
    /// is never red (E19 §12 red discipline).
    FiringWarn,
    /// Cooldown: `#4D4D4D` frame, hollow `#9A9A9A` LED + ink.
    Cooldown,
    /// Dormant: `#4D4D4D` frame, hollow `#5C5C5C` LED + ink — the container
    /// survives the dimmest state so the pill grammar never breaks (AB-2).
    Dormant,
}

impl PillKind {
    /// Frame stroke color.
    fn frame(self) -> Color32 {
        match self {
            PillKind::FiringCrit => theme::ERROR,
            PillKind::FiringWarn | PillKind::Cooldown | PillKind::Dormant => theme::GUIDE_PRIMARY,
        }
    }
    /// LED square ink.
    fn led(self) -> Color32 {
        match self {
            PillKind::FiringCrit => theme::ERROR,
            PillKind::FiringWarn | PillKind::Cooldown => theme::INK_SUB,
            PillKind::Dormant => theme::INK_DIM,
        }
    }
    /// Label ink.
    fn ink(self) -> Color32 {
        match self {
            PillKind::FiringCrit | PillKind::FiringWarn => theme::INK_PRIMARY,
            PillKind::Cooldown => theme::INK_SUB,
            PillKind::Dormant => theme::INK_DIM,
        }
    }
    /// AD-3 state-glyph unification: `true` for the firing states (filled
    /// LED), `false` for cooldown/dormant (hollow LED — the drawer's quiet
    /// rows and the history's resolved glyph speak the same hollow).
    fn led_filled(self) -> bool {
        matches!(self, PillKind::FiringCrit | PillKind::FiringWarn)
    }
}

/// One ticker pill: kind + the pre-formatted label (the app owns the
/// E19 §12 text grammar — `CRIT SDB2 94% · 04:12`, `COOLDOWN PING · 4:59`,
/// `DORMANT CPU_TEMP`; the widget only lays out and paints).
#[derive(Debug, Clone, PartialEq)]
pub struct BarPill {
    /// The pill's ink treatment.
    pub kind: PillKind,
    /// The pre-formatted upper-case micro-caps label.
    pub label: String,
}

/// One frame of bar data: the firing count + the ticker pills.
#[derive(Debug, Clone, Default)]
pub struct BarFrame<'a> {
    /// The firing-alert count (the count chip's live readout).
    pub count: usize,
    /// The ticker pills, importance-ordered (firing first).
    pub pills: &'a [BarPill],
}

/// A bar chip hit — the app dispatches these (the shells, the toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarHit {
    /// The `i` chip — open the System Info shell.
    Info,
    /// The gear chip — open the Settings shell.
    Gear,
    /// The `×` chip — close (hide) the bar.
    Close,
    /// The OFF-state reopen chip — show the bar.
    Reopen,
    /// The count chip — toggle the AL5 alerts drawer (the right-anchored
    /// dropdown under the bar).
    Drawer,
}

// ── Pure layout (shared by the painter and the tests) ─────────────────────

/// Pure pill layout: the rect [`paint_pill`] occupies for `pill` anchored
/// at `top_left` (measure-then-paint; the P0.1 chip grammar at 12px).
pub fn pill_rect(ctx: &egui::Context, top_left: Pos2, pill: &BarPill) -> Rect {
    let text_w = processes::measure(ctx, theme::exo(theme::LABEL_SIZE), &pill.label);
    let w = PAD_X * 2.0 + LED + LED_GAP + text_w;
    Rect::from_min_size(top_left, Vec2::new(w, CHIP_H))
}

/// Pure pill-row layout: the rects + pills starting at `x`, **skipping**
/// any pill that would overrun `right_limit` (the measure-and-skip
/// overflow contract — the count chip keeps the total honest).
pub fn pill_row_layout<'a>(
    ctx: &egui::Context,
    x: f32,
    y: f32,
    pills: &'a [BarPill],
    right_limit: f32,
) -> Vec<(Rect, &'a BarPill)> {
    let mut out = Vec::new();
    let mut cursor = x;
    for pill in pills {
        let rect = pill_rect(ctx, Pos2::new(cursor, y), pill);
        if rect.max.x > right_limit {
            // Does not fit before the right cluster: skip it, try the next
            // (possibly shorter) pill from the same cursor.
            continue;
        }
        out.push((rect, pill));
        cursor = rect.max.x + CHIP_GAP;
    }
    out
}

/// Pure count-chip layout: the 24×18 sharp chip right of the `ALERTS` tag
/// (AL5: the drawer trigger — its click dispatches [`BarHit::Drawer`]).
pub fn count_chip_rect(ctx: &egui::Context, screen: Rect) -> Rect {
    let tag_font = theme::exo_medium(theme::TAG_SIZE);
    let tag_w = processes::measure(ctx, tag_font, "ALERTS");
    let x = TAG_X + tag_w + TAG_GAP;
    Rect::from_min_size(
        Pos2::new(x, screen.min.y + CHIP_Y),
        Vec2::new(COUNT_W, CHIP_H),
    )
}

/// Pure right-cluster layout: the `i` / gear / `×` chip rects (left →
/// right), right-anchored at the 14px margin. Shared by the painter and
/// the hit tests.
pub fn cluster_rects(screen: Rect) -> [Rect; 3] {
    let y = screen.min.y + CHIP_Y;
    let x_close = screen.max.x - RIGHT_MARGIN - CLUSTER_CHIP;
    let x_gear = x_close - CHIP_GAP - CLUSTER_CHIP;
    let x_info = x_gear - CHIP_GAP - CLUSTER_CHIP;
    [
        Rect::from_min_size(Pos2::new(x_info, y), Vec2::splat(CLUSTER_CHIP)),
        Rect::from_min_size(Pos2::new(x_gear, y), Vec2::splat(CLUSTER_CHIP)),
        Rect::from_min_size(Pos2::new(x_close, y), Vec2::splat(CLUSTER_CHIP)),
    ]
}

/// The OFF-state reopen chip's label (E19: the corner toggle doubles as
/// the count hint).
fn reopen_label(count: usize) -> String {
    format!("ALERTS {count} · ALT+A")
}

/// Pure reopen-chip layout: the rect for the OFF-state corner chip
/// showing `count` active alerts, right-anchored in the lattice margin at
/// the **same inset as the ON-state chip column** (AB-3: the toggle must
/// not visibly shift between the two bar states).
pub fn reopen_chip_rect(ctx: &egui::Context, screen: Rect, count: usize) -> Rect {
    let label = reopen_label(count);
    let text_w = processes::measure(ctx, theme::exo(theme::LABEL_SIZE), &label);
    let w = PAD_X * 2.0 + text_w;
    Rect::from_min_size(
        Pos2::new(screen.max.x - RIGHT_MARGIN - w, screen.min.y + CHIP_Y),
        Vec2::new(w, CHIP_H),
    )
}

// ── Painting ───────────────────────────────────────────────────────────────

/// Paints one pill body (1px sharp frame + 4px LED square + 12px label)
/// into an already-resolved `rect` — no interactivity (the pills are
/// painter-only in AL4; AL5's drawer owns their clicks). The LED is
/// **filled** for the firing states and **hollow** for cooldown/dormant
/// (AD-3: filled = firing/fired, hollow = suppressed/idle, the one state
/// vocabulary shared with the drawer's rows and history glyphs).
pub fn paint_pill(painter: &egui::Painter, rect: Rect, pill: &BarPill) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, pill.kind.frame()),
        StrokeKind::Middle,
    );
    let cy = rect.center().y;
    let led = Rect::from_min_size(
        Pos2::new(rect.min.x + PAD_X, cy - LED / 2.0),
        Vec2::splat(LED),
    );
    if pill.kind.led_filled() {
        painter.rect_filled(led, theme::RADIUS_SHARP, pill.kind.led());
    } else {
        painter.rect_stroke(
            led,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, pill.kind.led()),
            StrokeKind::Middle,
        );
    }
    painter.text(
        Pos2::new(rect.min.x + PAD_X + LED + LED_GAP, cy),
        Align2::LEFT_CENTER,
        &pill.label,
        theme::exo(theme::LABEL_SIZE),
        pill.kind.ink(),
    );
}

/// The shared 18×18 cluster chip frame (1px `#4D4D4D`, dead sharp).
fn paint_chip_frame(painter: &egui::Painter, rect: Rect) {
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
}

/// The gear vector (AB-1): a thick rim ring with four blunt diagonal teeth
/// — at the 18px chip size a thin 6-spoke cog resolves as a spiky sun, so
/// the silhouette carries a heavy rim and short square teeth instead
/// (vectors only: Exo lacks the glyph).
fn paint_gear(painter: &egui::Painter, center: Pos2) {
    let stroke = Stroke::new(1.5, theme::INK_SUB);
    painter.circle_stroke(center, 3.25, stroke);
    for i in 0..4 {
        let angle = std::f32::consts::FRAC_PI_4 + i as f32 * std::f32::consts::FRAC_PI_2;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment([center + dir * 3.25, center + dir * 5.75], stroke);
    }
}

/// The `×` close vector: two crossing 1px lines (the Exo `✕` glyph
/// coverage is uncertain — the close chrome is drawn, never typed).
fn paint_close_x(painter: &egui::Painter, center: Pos2) {
    let r = 4.0;
    let stroke = Stroke::new(1.0, theme::INK_SUB);
    painter.line_segment(
        [center + Vec2::new(-r, -r), center + Vec2::new(r, r)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-r, r), center + Vec2::new(r, -r)],
        stroke,
    );
}

/// Paints the right cluster (`i` / gear / `×`) with click senses and
/// returns the hit (if one chip was clicked).
fn paint_cluster(ui: &mut egui::Ui, screen: Rect) -> Option<BarHit> {
    let [info, gear, close] = cluster_rects(screen);
    let mut hit = None;
    // `i` — the System Info shell trigger (the refined spec's sharp
    // 18×18 `#4D4D4D` frame with `#9A9A9A` ink).
    let resp = ui
        .allocate_rect(info, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    paint_chip_frame(ui.painter(), info);
    ui.painter().text(
        info.center(),
        Align2::CENTER_CENTER,
        "i",
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    if resp.clicked() {
        hit = Some(BarHit::Info);
    }
    // Gear — the Settings shell trigger (the r2 vector, chip-framed).
    let resp = ui
        .allocate_rect(gear, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    paint_chip_frame(ui.painter(), gear);
    paint_gear(ui.painter(), gear.center());
    if resp.clicked() {
        hit = Some(BarHit::Gear);
    }
    // `×` — close (hide) the bar.
    let resp = ui
        .allocate_rect(close, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    paint_chip_frame(ui.painter(), close);
    paint_close_x(ui.painter(), close.center());
    if resp.clicked() {
        hit = Some(BarHit::Close);
    }
    hit
}

/// Paints the ON-state bar band into `ui`'s full rect: the BG fill +
/// 1px bottom hairline, the `ALERTS` tag, the count chip, the ticker
/// pills (measure-and-skip overflow before the right cluster) and the
/// `i`/gear/`×` cluster. Returns the clicked chip (if any).
pub fn paint_bar(ui: &mut egui::Ui, frame: &BarFrame<'_>) -> Option<BarHit> {
    let screen = ui.max_rect();
    let ctx = ui.ctx().clone();
    // Band chrome: the exact-BG fill (the bar merges into the canvas) +
    // the 1px `#4D4D4D` bottom hairline at the band's lower edge.
    let band = Rect::from_min_max(
        screen.min,
        Pos2::new(screen.max.x, screen.min.y + BAR_HEIGHT),
    );
    // Count chip: 24×18 sharp `#4D4D4D` frame, white live count — and the
    // AL5 drawer trigger. Its click sense is allocated **before** the
    // painter handle (the two-pass pattern: the painter's immutable borrow
    // of `ui` must never outlive a mutable `allocate_rect`).
    let count_rect = count_chip_rect(&ctx, screen);
    let count_resp = ui
        .allocate_rect(count_rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.rect_filled(band, theme::RADIUS_SHARP, theme::BG);
    painter.hline(
        screen.min.x..=screen.max.x,
        band.max.y - 0.5,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    let cy = band.center().y;
    // `ALERTS` tag: 11px medium `#9A9A9A` at x=14 (the refined spec).
    let tag_font = theme::exo_medium(theme::TAG_SIZE);
    painter.text(
        Pos2::new(TAG_X, cy),
        Align2::LEFT_CENTER,
        "ALERTS",
        tag_font,
        theme::INK_SUB,
    );
    painter.rect_stroke(
        count_rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    painter.text(
        count_rect.center(),
        Align2::CENTER_CENTER,
        frame.count.to_string(),
        theme::exo(theme::LABEL_SIZE),
        theme::INK_PRIMARY,
    );
    // Ticker pills: 8px gaps, measure-and-skip before the cluster.
    let [info, _, _] = cluster_rects(screen);
    let pills_right = info.min.x - CHIP_GAP;
    let laid = pill_row_layout(
        &ctx,
        count_rect.max.x + CHIP_GAP,
        band.min.y + CHIP_Y,
        frame.pills,
        pills_right,
    );
    for (rect, pill) in laid {
        paint_pill(painter, rect, pill);
    }
    // Right cluster last (its click senses sit above the pill band). The
    // count chip (AL5 drawer trigger) never overlaps the cluster or the
    // pill band, so the dispatch order is immaterial.
    let hit = paint_cluster(ui, screen);
    if hit.is_none() && count_resp.clicked() {
        Some(BarHit::Drawer)
    } else {
        hit
    }
}

/// Paints the OFF-state dim reopen chip (`ALERTS <n> · ALT+A`) floating
/// top-right in the lattice margin — the subtle corner toggle for the
/// hidden bar (0px reserved gap, the bar-free layout untouched). Returns
/// [`BarHit::Reopen`] when the chip is clicked.
pub fn paint_reopen_chip(ui: &mut egui::Ui, count: usize) -> Option<BarHit> {
    let screen = ui.max_rect();
    let rect = reopen_chip_rect(ui.ctx(), screen, count);
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
        StrokeKind::Middle,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        reopen_label(count),
        theme::exo(theme::LABEL_SIZE),
        theme::INK_DIM,
    );
    if resp.clicked() {
        Some(BarHit::Reopen)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
