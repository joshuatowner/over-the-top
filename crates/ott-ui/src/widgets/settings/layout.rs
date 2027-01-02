//! S2: pure v4 geometry of the settings shell — the 150px category rail,
//! the single-column scrollable ledger (one 32px-pitch row stack carrying
//! every section) and the pinned footer band.
//!
//! [`layout`] turns the detail-shell content rect into every control and
//! anchor rect the renderer paints and the unit/kittest flows click — the
//! single source of truth so render and tests can never drift apart. All
//! row rects are expressed at scroll offset zero (absolute screen coords
//! for the unscrolled ledger); the renderer shifts them by the live scroll
//! offset inside the scroll viewport.

use eframe::egui::{Pos2, Rect, Vec2};

use super::Field;

/// S2: the left-rail width (v4 blueprint: 150px).
pub const RAIL_W: f32 = 150.0;
/// Rail → ledger gutter (the blueprint's 32px content inset).
pub const RAIL_GAP: f32 = 32.0;
/// Ledger right inset (the blueprint's quiet right margin).
const LEDGER_RIGHT_PAD: f32 = 8.0;
/// Rail caption inset from the content top + left edge.
const RAIL_CAPTION_INSET: f32 = 20.0;
/// First rail item's center offset from the content top; item pitch 32px.
const RAIL_FIRST_CY: f32 = 48.0;
pub const RAIL_ITEM_PITCH: f32 = 32.0;
/// The active category's sharp 2px white left accent bar.
pub const RAIL_ACCENT_W: f32 = 2.0;
pub const RAIL_ACCENT_H: f32 = 28.0;
/// Uniform row pitch (v4: 32px) and control size (220×22, right-aligned).
pub const ROW_PITCH: f32 = 32.0;
pub const CTRL_W: f32 = 220.0;
pub const CTRL_H: f32 = 22.0;
/// Section title band — the blueprint's head rhythm: title center +8, the
/// 1px hairline +18 and the first row's center +36, so the first control's
/// top (+25) clears the rule by 7px (the mock's head→first-row delta).
const TITLE_BAND: f32 = 36.0;
const TITLE_CY: f32 = 8.0;
const RULE_Y: f32 = 18.0;
/// Pinned footer band height (hairline + buttons + slack).
pub const FOOTER_H: f32 = 40.0;
/// Equal-weight footer buttons (RESET stroke + SAVE white-filled).
pub const FOOTER_BTN_W: f32 = 96.0;
pub const FOOTER_BTN_H: f32 = 28.0;
const FOOTER_BTN_GAP: f32 = 12.0;
/// Dirty-square marker (4×4 white, left of a modified row's label).
pub const DIRTY: f32 = 4.0;

/// What a ledger row edits — the layout and the renderer share this enum,
/// so the row stack can never drift between the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, std::hash::Hash)]
pub enum RowKind {
    /// One of the seven numeric fields (typed text box + `MS` suffix).
    Numeric(Field),
    /// The interface dropdown selector.
    Interface,
    /// The ping-target text field.
    Ping,
    /// The web-target text field.
    Web,
    /// The window-mode segmented toggle.
    Mode,
    /// The clock-format segmented toggle.
    Clock,
    /// The config-path readout (dim, truncated — not editable).
    ConfigPath,
    /// The GeoIP database row (status + DOWNLOAD/UPDATE trigger).
    GeoIp,
}

impl RowKind {
    /// The flush-left row label (v4: `#9A9A9A` 11px).
    pub fn label(self) -> &'static str {
        match self {
            RowKind::Numeric(Field::Poll) => "POLL INTERVAL",
            RowKind::Numeric(Field::History) => "HISTORY SAMPLES",
            RowKind::Numeric(Field::Memory) => "MEMORY POLL INTERVAL",
            RowKind::Numeric(Field::Process) => "PROCESS POLL INTERVAL",
            RowKind::Numeric(Field::GpuPoll) => "GPU POLL INTERVAL",
            RowKind::Numeric(Field::SunburstDepth) => "SUNBURST DEPTH",
            RowKind::Numeric(Field::TreemapDepth) => "TREEMAP DEPTH",
            RowKind::Interface => "INTERFACE",
            RowKind::Ping => "PING TARGET",
            RowKind::Web => "WEB URL TARGET",
            RowKind::Mode => "WINDOW MODE",
            RowKind::Clock => "CLOCK FORMAT",
            RowKind::ConfigPath => "CONFIG PATH",
            RowKind::GeoIp => "GEOIP DATABASE",
        }
    }
}

/// One ledger row's geometry at scroll offset zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowRects {
    /// What the row edits.
    pub kind: RowKind,
    /// The flush-left label area.
    pub label: Rect,
    /// The uniform 220px right-aligned control box.
    pub control: Rect,
    /// The 4×4 dirty-square anchor (left of the label).
    pub dirty: Rect,
    /// The row's center y.
    pub cy: f32,
}

/// One ledger section: title anchor + hairline + the row stack.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionRects {
    /// The section's top (body-relative: 0 at the ledger's head).
    pub top: f32,
    /// The bold title anchor (left-aligned).
    pub title: Pos2,
    /// Y of the 1px `#4D4D4D` hairline under the title.
    pub rule_y: f32,
    /// The section's rows (display order).
    pub rows: Vec<RowRects>,
    /// The section's bottom (body-relative).
    pub bottom: f32,
}

/// Every rect of the settings shell: rail, ledger, footer (v4 blueprint).
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerRects {
    /// The `CATEGORIES` caption anchor.
    pub rail_caption: Pos2,
    /// One hit rect per rail category (rail order).
    pub rail_items: [Rect; 5],
    /// X of the 1px `#333333` rail/content divider.
    pub rail_divider_x: f32,
    /// The left edge of the ledger column.
    pub ledger_x: f32,
    /// The right edge of the ledger column (controls right-align here).
    pub ledger_right: f32,
    /// The scroll viewport (rows clip here; the footer sits below it).
    pub body: Rect,
    /// Y of the footer's 1px `#4D4D4D` hairline.
    pub footer_line_y: f32,
    /// The pinned footer band (hairline → content bottom).
    pub footer: Rect,
    /// RESET button (stroke) + SAVE button (white-filled), equal weight.
    pub reset_btn: Rect,
    pub save_btn: Rect,
    /// The four form sections (POLLING, NETWORK, DISPLAY, FILE).
    pub sections: [SectionRects; 4],
    /// The full row-stack height the body scrolls over.
    pub content_height: f32,
}

/// Pure layout of the whole settings shell inside `rect` (the detail-shell
/// content rect): rail + single-column ledger + pinned footer.
pub fn layout(content: Rect) -> LedgerRects {
    let rail_x = content.min.x;
    let ledger_x = rail_x + RAIL_W + RAIL_GAP;
    let ledger_right = (content.max.x - LEDGER_RIGHT_PAD).max(ledger_x + CTRL_W);
    let footer_line_y = content.max.y - FOOTER_H;
    let body = Rect::from_min_max(
        Pos2::new(ledger_x, content.min.y),
        Pos2::new(ledger_right, footer_line_y),
    );
    let rail_caption = Pos2::new(
        rail_x + RAIL_CAPTION_INSET,
        content.min.y + RAIL_CAPTION_INSET,
    );
    let rail_items = super::SettingsCategory::ALL
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let cy = content.min.y + RAIL_FIRST_CY + i as f32 * RAIL_ITEM_PITCH;
            Rect::from_min_size(
                Pos2::new(rail_x, cy - RAIL_ITEM_PITCH / 2.0),
                Vec2::new(RAIL_W, RAIL_ITEM_PITCH),
            )
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("five categories");
    let reset_w = FOOTER_BTN_W;
    let save = Rect::from_min_size(
        Pos2::new(
            ledger_right - FOOTER_BTN_W,
            footer_line_y + (FOOTER_H - FOOTER_BTN_H) / 2.0,
        ),
        Vec2::new(FOOTER_BTN_W, FOOTER_BTN_H),
    );
    let reset = Rect::from_min_size(
        Pos2::new(save.min.x - FOOTER_BTN_GAP - reset_w, save.min.y),
        Vec2::new(reset_w, FOOTER_BTN_H),
    );
    // The four sections stack from the body top; every row is 32px pitch.
    let sections = form_sections(content, ledger_x, ledger_right);
    let content_height = sections[3].bottom;
    LedgerRects {
        rail_caption,
        rail_items,
        rail_divider_x: rail_x + RAIL_W + 0.5,
        ledger_x,
        ledger_right,
        body,
        footer_line_y,
        footer: Rect::from_min_max(
            Pos2::new(content.min.x, footer_line_y),
            Pos2::new(content.max.x, content.max.y),
        ),
        reset_btn: reset,
        save_btn: save,
        sections,
        content_height,
    }
}

/// The four form sections stacked from the body top (every row is 32px
/// pitch): POLLING, NETWORK, DISPLAY, FILE — the blueprint butts the row
/// stacks, so each section's top rides the previous section's bottom
/// directly (no extra gap). The 36px heads over ten 32px rows reach
/// 375px body-relative (the CLOCK FORMAT control's bottom) — the
/// [`super::MODAL_PANEL`] height seats that whole view-1 ledger above the
/// pinned footer under the shared shell chrome (69px top + 60px bottom);
/// the FILE section scrolls below the fold.
fn form_sections(content: Rect, ledger_x: f32, ledger_right: f32) -> [SectionRects; 4] {
    let polling = section(
        content,
        0.0,
        &[
            RowKind::Numeric(Field::Poll),
            RowKind::Numeric(Field::History),
            RowKind::Numeric(Field::Memory),
            RowKind::Numeric(Field::Process),
            RowKind::Numeric(Field::GpuPoll),
        ],
        ledger_x,
        ledger_right,
    );
    let network = section(
        content,
        polling.bottom,
        &[RowKind::Interface, RowKind::Ping, RowKind::Web],
        ledger_x,
        ledger_right,
    );
    let display = section(
        content,
        network.bottom,
        &[RowKind::Mode, RowKind::Clock],
        ledger_x,
        ledger_right,
    );
    let file = section(
        content,
        display.bottom,
        &[
            RowKind::ConfigPath,
            RowKind::GeoIp,
            RowKind::Numeric(Field::SunburstDepth),
            RowKind::Numeric(Field::TreemapDepth),
        ],
        ledger_x,
        ledger_right,
    );
    [polling, network, display, file]
}

/// One section at body-relative `top`: title + hairline + the row stack.
fn section(
    content: Rect,
    top: f32,
    kinds: &[RowKind],
    ledger_x: f32,
    ledger_right: f32,
) -> SectionRects {
    let rows_top = top + TITLE_BAND;
    let rows = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            row_rects(
                *kind,
                ledger_x,
                ledger_right,
                // Absolute screen coords (the module contract): the row stack
                // rides the content top like the title/rule hairline, so the
                // renderer's viewport cull + scroll shift stay in one space.
                content.min.y + rows_top + i as f32 * ROW_PITCH,
            )
        })
        .collect();
    // The next section's head seats here: the blueprint butts the stacks —
    // the next head rides the last row's top + the pitch, i.e. the last
    // row's center + half the pitch.
    let bottom = rows_top + kinds.len() as f32 * ROW_PITCH - ROW_PITCH / 2.0;
    SectionRects {
        top,
        title: Pos2::new(ledger_x, content.min.y + top + TITLE_CY),
        rule_y: content.min.y + top + RULE_Y,
        rows,
        bottom,
    }
}

/// One row's rects: flush-left label + the uniform right-aligned control +
/// the dirty-square anchor, centered on `cy`.
fn row_rects(kind: RowKind, ledger_x: f32, ledger_right: f32, cy: f32) -> RowRects {
    let control = Rect::from_min_size(
        Pos2::new(ledger_right - CTRL_W, cy - CTRL_H / 2.0),
        Vec2::new(CTRL_W, CTRL_H),
    );
    let label = Rect::from_min_max(
        Pos2::new(ledger_x, cy - CTRL_H / 2.0),
        Pos2::new(control.min.x - 12.0, cy + CTRL_H / 2.0),
    );
    let dirty = Rect::from_min_size(
        Pos2::new(ledger_x - 12.0, cy - DIRTY / 2.0),
        Vec2::splat(DIRTY),
    );
    RowRects {
        kind,
        label,
        control,
        dirty,
        cy,
    }
}

/// The rule editor's rect in the rules view: the ledger column's footprint
/// (right of the rail, full content height — the editor carries its own
/// action band).
pub fn rules_rect(geo: &LedgerRects) -> Rect {
    Rect::from_min_max(
        Pos2::new(geo.ledger_x, geo.body.min.y),
        Pos2::new(geo.ledger_right, geo.footer.max.y),
    )
}

/// S2: the row rects of one [`RowKind`] (the sections carry every row). The
/// unit/kittest flows and the snapshot fixtures aim clicks through this seam
/// so they can never drift from the painted row stack.
pub fn find_row(geo: &LedgerRects, kind: RowKind) -> Option<RowRects> {
    geo.sections
        .iter()
        .flat_map(|section| section.rows.iter())
        .find(|row| row.kind == kind)
        .copied()
}

// ── DF10/S2/S3: the dropdown popup geometry (interface + metric selector) ──

/// DF10: dropdown row pitch (the compact chrome row).
const POPUP_ROW_H: f32 = 24.0;
/// DF10: the panel's inner padding around the row stack.
const POPUP_PAD: f32 = 5.0;
/// DF10: the gap between the selector box and the popup panel.
const POPUP_GAP: f32 = 2.0;

/// S2: the open dropdown — the clamped panel rect + the visible row hit
/// rects (row index + clipped row rect, panel order). Shared by the
/// interface selector ([`super::popup`]) and the rule editor's metric
/// selector ([`super::rules::metric_popup`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DropdownPanel {
    /// The popup panel rect (clamped into the viewport, never off-screen).
    pub panel: Rect,
    /// One `(row index, row rect)` pair per VISIBLE row.
    pub items: Vec<(usize, Rect)>,
    /// True when the row stack overflows the panel (scrolling applies).
    pub overflowing: bool,
}

/// S2: pure geometry of the dropdown: the panel seats under the selector
/// box (flipping above when it cannot fit below), clamped to `viewport` so
/// even a long stack never escapes off-screen; overflowing rows clip to the
/// panel interior and ride `scroll` (clamped to the stack's tail).
pub fn dropdown_panel(anchor: Rect, count: usize, viewport: Rect, scroll: f32) -> DropdownPanel {
    let natural = POPUP_PAD * 2.0 + count as f32 * POPUP_ROW_H;
    let below_space = viewport.max.y - anchor.max.y - POPUP_GAP;
    let above_space = anchor.min.y - viewport.min.y - POPUP_GAP;
    let min_h = POPUP_PAD * 2.0 + POPUP_ROW_H;
    let (min, height) = if natural <= below_space.max(0.0) {
        (anchor.max.y + POPUP_GAP, natural)
    } else if natural <= above_space.max(0.0) {
        (anchor.min.y - POPUP_GAP - natural, natural)
    } else if above_space >= below_space {
        (
            anchor.min.y - POPUP_GAP - above_space.max(min_h),
            above_space.max(min_h),
        )
    } else {
        (anchor.max.y + POPUP_GAP, below_space.max(min_h))
    };
    let panel = Rect::from_min_size(
        Pos2::new(anchor.min.x, min),
        Vec2::new(anchor.width(), height),
    );
    let interior = Rect::from_min_max(
        Pos2::new(panel.min.x + POPUP_PAD, panel.min.y + POPUP_PAD),
        Pos2::new(panel.max.x - POPUP_PAD, panel.max.y - POPUP_PAD),
    );
    let max_scroll = (count as f32 * POPUP_ROW_H - interior.height()).max(0.0);
    let scroll = scroll.clamp(0.0, max_scroll);
    let items = (0..count)
        .filter_map(|i| {
            let row = Rect::from_min_size(
                Pos2::new(
                    interior.min.x,
                    interior.min.y + i as f32 * POPUP_ROW_H - scroll,
                ),
                Vec2::new(interior.width(), POPUP_ROW_H),
            );
            row.intersects(interior)
                .then(|| (i, row.intersect(interior)))
        })
        .collect();
    DropdownPanel {
        panel,
        items,
        overflowing: max_scroll > 0.0,
    }
}
