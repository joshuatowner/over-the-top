//! S3/SI2/W3: pure System Info view — the Var C refined surface (U5
//! `u5_sysinfo_badge` var C + the user's refinement: *"the centered info as
//! a card, and a nicer side by side diagram a la neofetch; when i scroll,
//! the card can go away as i scroll down"*).
//!
//! A painter-only surface rendered inside the shared
//! [`crate::widgets::detail_shell`] content rect as **one unified vertical
//! scroll** ([`egui::ScrollArea`]): the top centered Var 1 hero card
//! ([`hero`]) — a content-fit plaque (measured around its real content,
//! clamped to ~500px and to narrow viewports): a `#2B2B2B` raised fill
//! closed by a uniform `1px #4D4D4D` inside border (M6: pixel-snapped rect,
//! zero brackets/dividers), the ~90px OS crest **alone centered** left, and
//! right the v0136 OPT 1 Fastfetch top banner (original-case `user@host`,
//! dim `@`, over a 1px hairline) above the locked bold right-aligned `KEY` /
//! left-aligned white `VALUE` rows — scrolling away naturally as the
//! grouped spec grid
//! ([`sections::grouped_sections`] + [`ledger::paint_grid`]) moves up
//! beneath it. The grid is two columns on wide content (HARDWARE + OS &
//! KERNEL left, GRAPHICS & DISPLAY + NETWORK & STORAGE right) and collapses
//! to one stacked column below 760px; every value degrades honestly
//! (`Unavailable` in the grid, the em-dash in the hero — never fabricated).
//! The centered footer key hint pins the bottom; it stays pinned while the
//! body scrolls.
//!
//! The grid ladder adapts to the surface it is handed: the compact modal
//! rhythm (23px pitch) on small content rects and the roomy full-viewport
//! rhythm (26px pitch) on tall ones. The modal is content-fitted
//! ([`needed_panel_height`]); the unified scroll absorbs any overflow.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Margin, Pos2, Rect, Sense};
use ott_core::SystemInfoSnapshot;

use crate::{format, theme};

// W3: the hero card, the grouped sections and the ledger body painters live
// in focused sibling modules (line-budget discipline); this file keeps the
// data model, the height math and the render orchestration.
mod hero;
mod identity;
mod ledger;
mod os_icons;
mod sections;
pub use hero::{
    hero_card_height, hero_card_width, hero_columns, hero_layout, HeroColumns, HeroLayout,
    HERO_CARD_MAX_W,
};
pub use identity::{
    identity_meta, identity_subtitle, identity_title, paint_identity, IDENTITY_BAND,
};
pub use sections::{grouped_sections, hero_rows};

/// Section rule under section titles `#4D4D4D` (Alt 3 spec-sheet grammar).
pub(super) const SECTION_RULE: Color32 = theme::GUIDE_PRIMARY;
/// Footer key-hint ink `#4D4D4D` (D2 README: dim footer, no actions).
const FOOTER_INK: Color32 = theme::GUIDE_PRIMARY;
/// Footer hint on the compact (modal) surface.
const FOOTER_COMPACT: &str = "ESC · CLOSE";
/// Footer hint on the roomy (full-viewport) surface.
const FOOTER_ROOMY: &str = "ESC · RETURN TO DASHBOARD";
/// Content-rect height at or above which the roomy rhythm wins.
const ROOMY_MIN_HEIGHT: f32 = 700.0;
/// Footer baseline offset above the content-rect bottom edge.
const FOOTER_PAD: f32 = 4.0;
/// 12px Exo line box (the footer hint).
const FOOTER_TEXT_H: f32 = 16.0;
/// Breathing gap between the last ledger row and the footer hint.
const FOOTER_GAP: f32 = 16.0;
/// Vertical band reserved for the footer hint (gap + line box + baseline
/// pad). The detail shell fits the modal to `columns_height + FOOTER_BAND`;
/// a starved rect scrolls the ledger body beneath this pinned footer.
const FOOTER_BAND: f32 = FOOTER_GAP + FOOTER_TEXT_H + FOOTER_PAD;
/// Gap between the hero card's bottom edge and the grouped grid's top.
const HERO_GRID_GAP: f32 = 16.0;
/// Nominal modal content width (960px panel − 2·20 shell pad) — the width
/// [`needed_panel_height`] assumes when deriving the two-column fit.
const MODAL_CONTENT_W: f32 = 920.0;

/// The two ledger ladders (D2 README: shared ledger language at two
/// surfaces), picked from the content-rect height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgerRhythm {
    /// Vertical pitch of one key/value row.
    pub row_pitch: f32,
    /// Gap between two sections of the same column.
    pub section_gap: f32,
    /// Bold section-title size.
    pub title_size: f32,
    /// Regular row (key + value) size.
    pub row_size: f32,
    /// Minimum width reserved for the right-aligned value column (Alt 3:
    /// values hug the column's right edge; keys take the rest minus a gap).
    pub value_zone: f32,
    /// Gutter between the two columns.
    pub col_gap: f32,
    /// Centered footer key hint.
    pub footer: &'static str,
}

impl LedgerRhythm {
    /// Compact ladder: the Alt 3 modal spec sheet, eased in v0.13.10 (W4):
    /// the 24.5px pitch restores legible breathing room below F5's compression
    /// while every 12px row stays fully legible.
    pub const COMPACT: Self = Self {
        row_pitch: 24.5,
        section_gap: 16.0,
        title_size: theme::TITLE_SIZE,
        row_size: theme::LABEL_SIZE,
        value_zone: 210.0,
        col_gap: 20.0,
        footer: FOOTER_COMPACT,
    };
    /// Roomy ladder: the full-viewport HUD layout (D2 alt 2), eased in
    /// v0.13.10 (W4) so tall/expanded surfaces regain comfortable vertical
    /// rhythm after F5's compression.
    pub const ROOMY: Self = Self {
        row_pitch: 28.0,
        section_gap: 22.0,
        title_size: theme::TITLE_SIZE,
        row_size: theme::LABEL_SIZE,
        value_zone: 280.0,
        col_gap: 32.0,
        footer: FOOTER_ROOMY,
    };

    /// The roomy ladder on tall content rects (≥ [`ROOMY_MIN_HEIGHT`]), the
    /// compact modal ladder otherwise.
    pub fn for_rect(rect: Rect) -> Self {
        if rect.height() >= ROOMY_MIN_HEIGHT {
            Self::ROOMY
        } else {
            Self::COMPACT
        }
    }

    /// Height of the section-title band: text + `#4D4D4D` rule + row
    /// breathing room.
    fn title_band(&self) -> f32 {
        self.title_size + 14.0
    }
}

/// One titled ledger section: a bold title over a `#4D4D4D` rule plus its
/// key/value rows.
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerSection {
    /// Bold section title (static, from the S3 grammar).
    pub title: &'static str,
    /// `(key, value)` rows; keys uppercase, values pre-formatted.
    pub rows: Vec<(String, String)>,
}

// ── Height math (W3: hero card + grid join the unified scroll) ───────────

/// QW8b/N3: ceiling of the extra row pitch the fitted sheet may stretch to
/// absorb body slack — the dead charcoal band between the last spec row and
/// the pinned footer band closes without distorting the rhythm.
const ROW_STRETCH_CAP: f32 = 6.0;

/// QW8b/N3: per-row pitch growth when `grid_h` of grid sits in a `body_h`-tall
/// body with `rows` key/value rows — absorbs the slack evenly, capped at
/// [`ROW_STRETCH_CAP`]; exact fit, overflow or no rows → 0.
pub(super) fn row_stretch(columns_h: f32, body_h: f32, rows: usize) -> f32 {
    if rows == 0 {
        return 0.0;
    }
    let slack = body_h - columns_h;
    if slack <= 0.0 {
        return 0.0;
    }
    (slack / rows as f32).min(ROW_STRETCH_CAP)
}

/// Height of the unified scroll's content for `snap` at `rhythm` on a
/// `width`-wide viewport: hero card + [`HERO_GRID_GAP`] + grouped grid.
pub fn scroll_content_height(snap: &SystemInfoSnapshot, rhythm: &LedgerRhythm, width: f32) -> f32 {
    let sections = grouped_sections(snap);
    let rows = hero_rows(snap);
    // The card height is width-independent (the columns sit side by side and
    // narrow viewports truncate, never wrap), so the fit needs no measurement.
    let card_h = hero::hero_card_height(rows.len());
    let grid_h = ledger::grid_height(&sections, rhythm, ledger::grid_columns(width));
    card_h + HERO_GRID_GAP + grid_h
}

/// Modal panel height that fits the W3 surface exactly:
/// [`scroll_content_height`] on the compact ladder at the nominal modal
/// content width + the pinned footer band + the
/// [`crate::widgets::detail_shell`] modal chrome. The shell clamps this to
/// `screen − 2·margin`; below that the unified scroll absorbs the overflow.
pub fn needed_panel_height(snap: &SystemInfoSnapshot) -> f32 {
    let content =
        scroll_content_height(snap, &LedgerRhythm::COMPACT, MODAL_CONTENT_W) + FOOTER_BAND;
    content + crate::widgets::detail_shell::MODAL_CHROME_HEIGHT
}

// ── Render orchestration ──────────────────────────────────────────────────

/// Renders the W3 Var C surface inside `rect` (a
/// [`crate::widgets::detail_shell`] content rect) as **one unified vertical
/// scroll**: the centered neofetch hero card over the grouped spec grid
/// (two columns on wide content, one stacked column on narrow), with the
/// centered footer hint pinned to the rect bottom — always visible while
/// the body scrolls beneath it, and the hero card scrolling away naturally
/// as the user scrolls down. Pure painter code — no interactivity.
pub fn render_sysinfo(ui: &mut egui::Ui, rect: Rect, snap: &SystemInfoSnapshot) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    // SI2: DISPLAY is a UI-layer viewport read (content spec §3.4) — fill it
    // from the active viewport when the provider left it `None`.
    let snap = with_display_res(snap, ui.ctx());
    let rhythm = LedgerRhythm::for_rect(rect);
    let sections = grouped_sections(&snap);
    let rows = hero_rows(&snap);
    // DF11/OPT 1: the hero's right column leads with the Fastfetch-style
    // `user@host` top banner (dim `@`, hostname-only fallback inside), so
    // the content-fit width measures the banner run too.
    let banner = hero::hero_banner(&snap);
    // Footer hint pinned to the content-rect bottom: always visible, both
    // when the body fits and while it scrolls beneath.
    let ctx = ui.ctx();
    label_node(ctx, rhythm.footer);
    ui.painter().text(
        Pos2::new(rect.center().x, rect.max.y - FOOTER_PAD),
        Align2::CENTER_BOTTOM,
        rhythm.footer,
        theme::exo(theme::LABEL_SIZE),
        FOOTER_INK,
    );
    // The unified scroll body: from the content top down to the pinned
    // footer band.
    let scroll_bottom = (rect.max.y - FOOTER_BAND).max(rect.min.y);
    let viewport = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, scroll_bottom));
    let mut scroll_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("sysinfo_scroll"),
        egui::UiBuilder::new().max_rect(viewport),
    );
    // Zero the layout spacing so the scroll viewport starts exactly at the
    // viewport edges (the disk-list / process-detail-table pattern).
    let prev_spacing = scroll_ui.spacing().item_spacing;
    scroll_ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("sysinfo_scroll")
        .content_margin(Margin::ZERO)
        .show(&mut scroll_ui, |ui| {
            let width = viewport.width();
            // Var 1: the card is sized around its measured content (crest
            // column + key column + value column + symmetric pads), clamped
            // to the plaque max and to the viewport.
            let cols = hero::hero_columns(ui.ctx(), &rows, &banner);
            let card_w = hero::hero_card_width(&cols, width);
            let layout = hero::hero_layout(card_w, &cols, rows.len());
            let columns = ledger::grid_columns(width);
            let grid_h = ledger::grid_height(&sections, &rhythm, columns);
            let grid_rows: usize = sections.iter().map(|s| s.rows.len()).sum();
            // QW8b/N3: on a slack-carrying surface the grid row pitch
            // stretches so the sheet fills the viewport down to the pinned
            // bands instead of stranding a dead charcoal band.
            let stretch = row_stretch(
                grid_h,
                viewport.height() - layout.card_h - HERO_GRID_GAP,
                grid_rows,
            );
            let rhythm = LedgerRhythm {
                row_pitch: rhythm.row_pitch + stretch,
                ..rhythm
            };
            let total = layout.card_h + HERO_GRID_GAP + grid_h + stretch * grid_rows as f32;
            // One allocation reserves the full scroll extent — painter-only
            // text never advances the cursor (T25 anchor contract: the rects
            // anchor at the scroll content origin).
            ui.allocate_rect(
                Rect::from_min_size(ui.max_rect().min, egui::Vec2::new(width, total)),
                Sense::hover(),
            );
            // The hero card: centered, first content — it scrolls away with
            // the body as the user scrolls down.
            let card = Rect::from_min_size(
                Pos2::new(ui.max_rect().center().x - card_w / 2.0, ui.max_rect().min.y),
                egui::Vec2::new(card_w, layout.card_h),
            );
            hero::paint_hero(ui, card, &snap, &rows);
            ledger::paint_grid(
                ui,
                Pos2::new(
                    ui.max_rect().min.x,
                    ui.max_rect().min.y + layout.card_h + HERO_GRID_GAP,
                ),
                width,
                &sections,
                &rhythm,
                columns,
            );
        });
    scroll_ui.spacing_mut().item_spacing = prev_spacing;
}

// ── Value helpers ─────────────────────────────────────────────────────────

/// Fills [`SystemInfoSnapshot::display_res`] from the active viewport when
/// the provider left it `None` (content spec §3.4: a UI-layer read — egui
/// viewport native pixel size; ott-core stays UI-free).
fn with_display_res(snap: &SystemInfoSnapshot, ctx: &egui::Context) -> SystemInfoSnapshot {
    if snap.display_res.is_some() {
        return snap.clone();
    }
    let mut filled = snap.clone();
    filled.display_res = viewport_display_res(ctx);
    filled
}

/// `W × H` (spaced `×`) of the active viewport in native pixels; `None`
/// when the runtime reports no usable viewport (headless contexts).
fn viewport_display_res(ctx: &egui::Context) -> Option<String> {
    let vp = ctx.input(|i| i.viewport().clone());
    let size = vp.inner_rect.map(|r| r.size()).or(vp.monitor_size)?;
    let size = size * vp.native_pixels_per_point.unwrap_or(1.0);
    if size.x >= 1.0 && size.y >= 1.0 {
        Some(format!(
            "{} × {}",
            size.x.round() as u32,
            size.y.round() as u32
        ))
    } else {
        None
    }
}

/// `Some(non-empty)` → owned, else the `Unavailable` placeholder.
fn or_unavailable(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| "Unavailable".to_owned())
}

/// Byte totals degrade to `Unavailable` at 0 (the snapshot's unreadable
/// sentinel), otherwise the v1 binary format.
fn bytes_or_unavailable(bytes: u64) -> String {
    if bytes == 0 {
        "Unavailable".to_owned()
    } else {
        format::format_binary_bytes(bytes)
    }
}

/// OS name + version joined (`Ubuntu 24.04.1 LTS`).
fn os_label(snap: &SystemInfoSnapshot) -> Option<String> {
    match (&snap.os_name, &snap.os_version) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name.clone()),
        (None, Some(version)) => Some(version.clone()),
        (None, None) => None,
    }
}

/// Physical / logical core count (`4 / 8 THREADS`).
fn cores_label(snap: &SystemInfoSnapshot) -> String {
    match (snap.physical_cores, snap.logical_cores) {
        (Some(physical), Some(logical)) => format!("{physical} / {logical} THREADS"),
        (None, Some(logical)) => format!("{logical} THREADS"),
        _ => "Unavailable".to_owned(),
    }
}

/// Rated maximum frequency at two decimals (`3.60 GHz`, the mock readout).
fn max_freq_label(snap: &SystemInfoSnapshot) -> String {
    match snap.max_freq_ghz {
        Some(ghz) if ghz.is_finite() => format!("{ghz:.2} GHz"),
        _ => "Unavailable".to_owned(),
    }
}

/// Registers painter-only text as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (same pattern as the other widgets, T4).
pub(super) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("sysinfo_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

#[cfg(test)]
mod tests;
