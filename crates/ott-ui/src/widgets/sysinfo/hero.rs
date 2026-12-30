//! W3 SysInfo **Var 1** (locked Item B) hero card with the v0136 **OPT 1**
//! Fastfetch top banner — the clean uniform-border plaque (M6) per
//! `refactor/research/v0136_priors/sysinfo_badge_mocks/
//! opt1_fastfetch_top_banner`: the long-identity study locked the structure
//! after `joshua@joshuas-macbook-pro` proved too wide under the crest.
//!
//! The card is a content-fit plaque (`#2B2B2B` raised fill on the `#242424`
//! canvas) closed by a **uniform 1.0 px `#4D4D4D` border** (M6:
//! `StrokeKind::Inside` on a pixel-snapped rect — zero corner brackets,
//! crosshairs or internal dividers). The left column holds the monochrome OS
//! crest **alone, centered**; the right column leads with the Fastfetch-style
//! top banner — original-case `user@hostname` in Exo Medium with a dim `@`,
//! the bare hostname when the user name is unreadable — spanning the column
//! over a subtle 1 px `#333` hairline, and the locked **Var 1 bold ALL-CAPS
//! right-aligned keys + crisp white left-aligned values** sit directly below
//! at the crisp 18 px gutter. The width is measured around the real content
//! (symmetric outer padding, balanced crest↔column breathing room — zero
//! lopsided dead black space), clamped to ~500 px and to narrow viewports.
//! Pure painter code — no interactivity.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind};
use ott_core::SystemInfoSnapshot;

use crate::{theme, widgets::processes};

use super::label_node;
use super::os_icons::OsIcon;

/// The Var 1 raised fill `#2B2B2B` — the plaque's slightly-lighter
/// monochrome surface over the `#242424` canvas, closed by the uniform
/// [`HERO_BORDER`] perimeter (zero brackets/dividers).
const CARD_FILL: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);

/// The card's uniform perimeter border width (M6): 1.0 px of
/// `theme::GUIDE_PRIMARY` (`#4D4D4D`) stroked **inside** the pixel-snapped
/// card rect, so all four sides read exactly 1 px at any DPI — the old
/// `StrokeKind::Middle` straddle made the top look 1 px and the
/// sides/bottom 2 px at fractional DPI.
const HERO_BORDER: f32 = 1.0;

/// Hero card maximum width (the Var 1 plaque band: ~464–500px, clamped on
/// narrow viewports).
pub const HERO_CARD_MAX_W: f32 = 500.0;
/// Symmetric card inner padding — equal on all four sides (the Var 1
/// consistent-padding rule).
pub const HERO_PAD: f32 = 20.0;
/// OS crest size inside the card (the Var 1 88–92px band) — DF11/OPT 1: the
/// crest stands **alone**, centered in its column (the identity line moved
/// to the right column's top banner).
pub const HERO_CREST: f32 = 90.0;
/// Line box of the Fastfetch banner (15px Exo Medium).
pub const HERO_BANNER_LINE: f32 = 18.0;
/// Banner line bottom → the 1px hairline (the banner's crisp underline).
const HERO_HAIR_GAP: f32 = 7.0;
/// Hairline → the first spec row's top edge.
const HERO_HAIR_ROW_GAP: f32 = 11.0;
/// The band the right column's height carries above the rows: banner line +
/// hairline gap + row gap (DF11/OPT 1).
const HERO_BANNER_BAND: f32 = HERO_BANNER_LINE + HERO_HAIR_GAP + HERO_HAIR_ROW_GAP;
/// Breathing gutter between the crest block and the right column.
pub const HERO_COL_GAP: f32 = 28.0;
/// Vertical pitch of the spec rows.
pub const HERO_ROW_PITCH: f32 = 22.0;
/// The crisp gutter between the right-aligned keys and the left-aligned values.
pub const HERO_VALUE_GAP: f32 = 18.0;

/// One inked run of the Fastfetch top banner: the original-case text plus
/// whether it inks dim (the `@` separator) or primary (the identity halves).
#[derive(Debug, Clone, PartialEq)]
pub struct BannerSeg {
    /// The run's text, original case (trimmed upstream).
    pub text: String,
    /// `true` for the dim `@` separator; `false` for the identity halves.
    pub dim: bool,
}

/// The ink of one banner segment: the `@` separator inks [`theme::INK_DIM`],
/// the identity halves the primary white (the OPT 1 banner grammar).
fn seg_ink(dim: bool) -> Color32 {
    if dim {
        theme::INK_DIM
    } else {
        theme::PRIMARY
    }
}

/// The font of one banner segment: Exo Medium for the identity halves,
/// regular Exo for the `@` (the mock's 500/400 weight pair).
fn seg_font(dim: bool) -> FontId {
    if dim {
        theme::exo(theme::VALUE_SIZE)
    } else {
        theme::exo_medium(theme::VALUE_SIZE)
    }
}

/// The Fastfetch-style top-banner identity run (DF11/OPT 1): original-case
/// `user@host` in three inked segments when both reads exist; the bare user
/// or the bare **hostname** (the task's fallback) when one is missing; the
/// honest [`super::identity_title`] (`UNAVAILABLE`) when neither is — every
/// branch an honest read of the snapshot, never a fabricated half.
pub fn hero_banner(snap: &SystemInfoSnapshot) -> Vec<BannerSeg> {
    let seg = |text: &str, dim: bool| BannerSeg {
        text: text.to_owned(),
        dim,
    };
    let user = snap
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let host = snap
        .hostname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (user, host) {
        (Some(user), Some(host)) => vec![seg(user, false), seg("@", true), seg(host, false)],
        (Some(user), None) => vec![seg(user, false)],
        (None, Some(host)) => vec![seg(host, false)],
        (None, None) => vec![seg(&super::identity_title(snap), false)],
    }
}

/// The banner as one plain run (`user@host`) — the semantic-tree label for
/// the whole top banner.
pub fn hero_banner_text(banner: &[BannerSeg]) -> String {
    banner.iter().map(|s| s.text.as_str()).collect()
}

/// The Var 1 columns measured from the real rows + the banner run (fonts
/// included) — the content-fit width source. DF11/OPT 1: the crest column is
/// the crest alone; the banner widens the **right** column when it is wider
/// than keys + gutter + values.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroColumns {
    /// Crest column: the crest alone (the identity line left the column).
    pub crest_col: f32,
    /// Key column: the widest bold key.
    pub key_col: f32,
    /// Value column: the widest value.
    pub value_col: f32,
    /// Banner column: the measured `user@host` run (per-segment fonts).
    pub banner_col: f32,
}

/// Measure the hero columns from the actual rows + the banner segments with
/// `ctx`'s fonts — the content-fit width source.
pub fn hero_columns(
    ctx: &egui::Context,
    rows: &[(String, String)],
    banner: &[BannerSeg],
) -> HeroColumns {
    let key_font = theme::exo_bold(theme::LABEL_SIZE);
    let value_font = theme::exo(theme::LABEL_SIZE);
    let key_col = rows
        .iter()
        .map(|(key, _)| processes::measure(ctx, key_font.clone(), key))
        .fold(0.0, f32::max);
    let value_col = rows
        .iter()
        .map(|(_, value)| processes::measure(ctx, value_font.clone(), value))
        .fold(0.0, f32::max);
    let banner_col = banner
        .iter()
        .map(|s| processes::measure(ctx, seg_font(s.dim), &s.text))
        .sum();
    HeroColumns {
        crest_col: HERO_CREST,
        key_col,
        value_col,
        banner_col,
    }
}

/// The pixel-snapped card rect (M6): every edge rounded to a whole point so
/// the uniform 1.0 px inside border lands on exact pixel rows/columns at any
/// DPI — the symmetric-anchor fix for the old fractional-DPI 1 px/2 px
/// asymmetry. The fill and the border both ride this one rect, so the
/// perimeter never floats off the card's edge.
fn hero_card_rect(card: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(card.min.x.round(), card.min.y.round()),
        Pos2::new(card.max.x.round(), card.max.y.round()),
    )
}

/// The content-fit card width for `available` px: symmetric [`HERO_PAD`]
/// around the crest column + gutter + the wider of the banner run and the
/// key↔value pair, clamped to [`HERO_CARD_MAX_W`] so narrow viewports shrink
/// the card cleanly while wide ones keep the sleek plaque's limited width
/// around its actual content.
pub fn hero_card_width(cols: &HeroColumns, available: f32) -> f32 {
    let right_col = cols.key_col + HERO_VALUE_GAP + cols.value_col;
    let ideal = 2.0 * HERO_PAD + cols.crest_col + HERO_COL_GAP + right_col.max(cols.banner_col);
    ideal.min(available).clamp(0.0, HERO_CARD_MAX_W)
}

/// The card height for `row_count` spec rows — width-independent (the two
/// columns sit side by side; narrow viewports truncate, never wrap), so the
/// modal's content fit never needs the measured width. DF11/OPT 1: the right
/// column carries the banner band on top of its rows.
pub fn hero_card_height(row_count: usize) -> f32 {
    let right_h = HERO_BANNER_BAND + row_count as f32 * HERO_ROW_PITCH;
    right_h.max(HERO_CREST) + 2.0 * HERO_PAD
}

/// Pure side-by-side geometry of the hero card at `card_w` for the measured
/// `cols` and `row_count` rows, relative to the card's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroLayout {
    /// Card width / height.
    pub card_w: f32,
    pub card_h: f32,
    /// Crest center (the crest alone, centered in the card) + the crest size.
    pub crest_center: Pos2,
    pub crest_size: f32,
    /// Left edge of the right column (banner + hairline + rows).
    pub col_x: f32,
    /// Center y of the Fastfetch banner line.
    pub banner_cy: f32,
    /// y of the 1px hairline under the banner.
    pub hair_y: f32,
    /// Right edge of the banner/hairline run (the inner right pad).
    pub col_right_x: f32,
    /// x the bold keys RIGHT-align to (the crisp gutter edge).
    pub key_right_x: f32,
    /// `LEFT_CENTER` x of the value column (one hard left edge).
    pub value_x: f32,
    /// Row centers y: the first row, then [`HERO_ROW_PITCH`] apart.
    pub first_row_cy: f32,
}

/// The layout math of [`paint_hero`] (pure, unit-tested): the crest centers
/// in the card, the right column's banner→hairline→rows block centers in the
/// card (top-aligned whenever the rows out-tall the crest, the real case),
/// and the value column starts one hard left edge right of the 18px gutter —
/// every pad symmetric.
pub fn hero_layout(card_w: f32, cols: &HeroColumns, row_count: usize) -> HeroLayout {
    let card_h = hero_card_height(row_count);
    let rows_h = row_count as f32 * HERO_ROW_PITCH;
    let right_h = HERO_BANNER_BAND + rows_h;
    let inner_h = card_h - 2.0 * HERO_PAD;
    // The right column's block top: centered in the inner box (the crest
    // block is always shorter in the real row counts, so this is the pad).
    let block_top = HERO_PAD + (inner_h - right_h).max(0.0) / 2.0;
    let col_x = HERO_PAD + cols.crest_col + HERO_COL_GAP;
    // The value column's hard left edge; on a clamped narrow card it stops
    // at the right pad and the painter truncates the values into what's left.
    let value_x = (col_x + cols.key_col + HERO_VALUE_GAP).min(card_w - HERO_PAD);
    HeroLayout {
        card_w,
        card_h,
        crest_center: Pos2::new(HERO_PAD + cols.crest_col / 2.0, card_h / 2.0),
        crest_size: HERO_CREST,
        col_x,
        banner_cy: block_top + HERO_BANNER_LINE / 2.0,
        hair_y: block_top + HERO_BANNER_LINE + HERO_HAIR_GAP,
        col_right_x: card_w - HERO_PAD,
        key_right_x: value_x - HERO_VALUE_GAP,
        value_x,
        first_row_cy: block_top + HERO_BANNER_BAND + HERO_ROW_PITCH / 2.0,
    }
}

/// Paints `text` in one inked run left-anchored at `pos`, returning the
/// run's measured width (the banner's segment walk).
fn paint_seg(painter: &egui::Painter, pos: Pos2, text: &str, font: &FontId, ink: Color32) -> f32 {
    let ctx = painter.ctx();
    let w = processes::measure(ctx, font.clone(), text);
    painter.text(pos, Align2::LEFT_CENTER, text, font.clone(), ink);
    w
}

/// Paints the hero card filling `card`: the `#2B2B2B` raised fill closed by
/// the uniform 1.0 px `#4D4D4D` inside border (M6 — pixel-snapped rect, so
/// all four sides read exactly 1 px; zero brackets, zero dividers), the left
/// column's crest **alone centered**, and the right column's Fastfetch
/// `user@host` top banner (dim `@`) over its 1px hairline with the locked
/// Var 1 right-aligned bold keys / left-aligned white values beneath. Long
/// strings ellipsize into their column; every text reaches the semantic tree
/// as a `Role::Label` node.
pub fn paint_hero(
    ui: &mut egui::Ui,
    card: Rect,
    snap: &SystemInfoSnapshot,
    rows: &[(String, String)],
) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let banner = hero_banner(snap);
    let cols = hero_columns(ctx, rows, &banner);
    let layout = hero_layout(card.width(), &cols, rows.len());
    // Var 1 framing (M6): the raised `#2B2B2B` fill over the `#242424`
    // canvas on the pixel-snapped rect, closed by the uniform 1.0 px
    // `#4D4D4D` inside border — no corner brackets, no crosshairs, no
    // internal dividers. `StrokeKind::Inside` keeps the whole stroke within
    // the rect's edge, so the perimeter is 100% uniform on all four sides.
    let card = hero_card_rect(card);
    painter.rect_filled(card, theme::RADIUS_SHARP, CARD_FILL);
    painter.rect_stroke(
        card,
        theme::RADIUS_SHARP,
        Stroke::new(HERO_BORDER, theme::GUIDE_PRIMARY),
        StrokeKind::Inside,
    );
    // Left identity column (DF11/OPT 1): the authentic monochrome crest
    // **alone**, centered in the card.
    OsIcon::from_os_name(snap.os_name.as_deref().unwrap_or_default()).paint(
        painter,
        card.min + layout.crest_center.to_vec2(),
        layout.crest_size,
    );
    // Right column top banner: the original-case `user@host` run with the
    // dim `@`, left-anchored at the column edge, ellipsized into the
    // column's inner width; the semantic tree carries the whole run once.
    label_node(ctx, &hero_banner_text(&banner));
    let mut x = card.min.x + layout.col_x;
    let right_edge = card.min.x + layout.col_right_x;
    for seg in &banner {
        let font = seg_font(seg.dim);
        let w = processes::measure(ctx, font.clone(), &seg.text);
        let remain = right_edge - x;
        if w <= remain {
            x += paint_seg(
                painter,
                Pos2::new(x, card.min.y + layout.banner_cy),
                &seg.text,
                &font,
                seg_ink(seg.dim),
            );
        } else if remain > 0.0 {
            let shown = processes::truncate(ctx, &font, &seg.text, remain);
            paint_seg(
                painter,
                Pos2::new(x, card.min.y + layout.banner_cy),
                &shown,
                &font,
                seg_ink(seg.dim),
            );
            break;
        } else {
            break;
        }
    }
    // The banner's crisp 1px hairline spanning the right column.
    painter.hline(
        (card.min.x + layout.col_x)..=(card.min.x + layout.col_right_x),
        card.min.y + layout.hair_y - 0.5,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    // Right spec column below the hairline: bold ALL-CAPS keys right-aligned
    // to the crisp 18px gutter, crisp white values left-aligned on their hard
    // edge (the locked Var 1 grammar).
    let key_font = theme::exo_bold(theme::LABEL_SIZE);
    let value_font = theme::exo(theme::LABEL_SIZE);
    let key_w = (layout.key_right_x - HERO_PAD - cols.crest_col - HERO_COL_GAP).max(0.0);
    let value_w = (layout.card_w - HERO_PAD - layout.value_x).max(0.0);
    for (i, (key, value)) in rows.iter().enumerate() {
        let cy = card.min.y + layout.first_row_cy + i as f32 * HERO_ROW_PITCH;
        let key_shown = processes::truncate(ctx, &key_font, key, key_w);
        label_node(ctx, &key_shown);
        painter.text(
            Pos2::new(card.min.x + layout.key_right_x, cy),
            Align2::RIGHT_CENTER,
            &key_shown,
            key_font.clone(),
            theme::PRIMARY,
        );
        let value_shown = processes::truncate(ctx, &value_font, value, value_w);
        label_node(ctx, &value_shown);
        painter.text(
            Pos2::new(card.min.x + layout.value_x, cy),
            Align2::LEFT_CENTER,
            &value_shown,
            value_font.clone(),
            theme::PRIMARY,
        );
    }
}

#[cfg(test)]
#[path = "hero/tests.rs"]
mod tests;
