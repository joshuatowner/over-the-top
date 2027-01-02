//! S4: pure geometry of the settings form (D3 two-column layout).
//!
//! [`layout`] turns the detail-shell content rect into every control and
//! anchor rect the renderer paints and the unit/kittest flows click — the
//! single source of truth so render and tests can never drift apart.

use eframe::egui::{Pos2, Rect, Vec2};

/// Column gutter between the two form columns.
const COL_GAP: f32 = 48.0;
/// Section-title band: 13px title + `#AAA` rule + breathing room.
const TITLE_BAND: f32 = 30.0;
const SECTION_GAP: f32 = 12.0;
/// QW8b/M2: the validation banner owns the content's top row (band + gap),
/// sitting directly above the sections it validates instead of drifting to
/// the shell bottom, ~500px from the field it names.
const BANNER_ROW_H: f32 = 30.0;
/// Vertical pitch of one field row.
const ROW_PITCH: f32 = 28.0;
/// Height of every control box (stepper value, selector, text field).
const FIELD_H: f32 = 26.0;
/// Stepper square side (`[-]` / `[+]`).
const BTN: f32 = 26.0;
const BTN_GAP: f32 = 6.0;
const VALUE_GAP: f32 = 8.0;
const VALUE_W: f32 = 110.0;
const SELECT_W: f32 = 200.0;
const TEXT_W: f32 = 260.0;
/// SAVE / RESET DEFAULTS band height (v1 `.process-action-buttons`).
const BAND_H: f32 = 38.0;
const RESET_W: f32 = 160.0;
const SAVE_W: f32 = 110.0;
const BANNER_H: f32 = 22.0;

/// One stepper row's geometry (label + `[-] [value] [+]`), pure layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowRects {
    /// Label area (left of the value box).
    pub label: Rect,
    /// `[-]` hit area.
    pub minus: Rect,
    /// Value box.
    pub value: Rect,
    /// `[+]` hit area.
    pub plus: Rect,
}

/// Every interactive / anchor rect of the settings form, pure layout of the
/// content rect handed by [`crate::widgets::detail_shell`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldRects {
    /// Left column stepper rows.
    pub poll: RowRects,
    pub history: RowRects,
    pub memory: RowRects,
    pub process: RowRects,
    pub gpu_poll: RowRects,
    /// Interface selector box (DF10: click opens the interface dropdown).
    pub interface: Rect,
    /// Ping-target text field.
    pub ping: Rect,
    /// Web-target text field.
    pub web: Rect,
    /// Window-mode selector box (click cycles the four modes).
    pub mode: Rect,
    /// W1a: the `CLOCK FORMAT` toggle box (under the window-mode
    /// selector; click flips 12H ⇄ 24H).
    pub clock_format: Rect,
    /// Config-path readout row.
    pub config_path: Rect,
    /// PA10: the `GEOIP DATABASE` row (status + DOWNLOAD/UPDATE button).
    pub geoip: Rect,
    /// PA10: the geo attribution footnote anchor (under the geoip row).
    pub geoip_note: Pos2,
    /// FU1: the `SUNBURST DEPTH` stepper row (FILE section, under the geo
    /// footnote).
    pub sunburst: RowRects,
    /// FU1: the `TREEMAP DEPTH` stepper row (under the sunburst row).
    pub treemap: RowRects,
    /// RESET DEFAULTS button.
    pub reset: Rect,
    /// SAVE button.
    pub save: Rect,
    /// Validation banner / status band (QW8b/M2: the content's top row).
    pub banner: Rect,
    /// First content row below the banner band (section titles sit here).
    pub top: f32,
    /// Right column x origin + column width (section rules).
    pub rx: f32,
    pub col_w: f32,
    /// DISPLAY (left column, under POLLING) / FILE (right column)
    /// section-title anchors.
    pub display_title: Pos2,
    pub file_title: Pos2,
}

/// Pure layout of the whole form inside `rect`.
pub fn layout(content: Rect) -> FieldRects {
    let col_w = ((content.width() - COL_GAP) / 2.0).max(0.0);
    let lx = content.min.x;
    let rx = lx + col_w + COL_GAP;
    // QW8b/M2: the banner band owns the top row; the sections start below it.
    let top = content.min.y + BANNER_ROW_H;
    let mut y = top + TITLE_BAND;
    let poll = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let history = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let memory = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let process = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let gpu_poll = row_rects(lx, y, col_w);
    // QW8b/M2: DISPLAY rides the left column under POLLING so the two columns
    // balance (left ≈ right) instead of leaving ~360px of dead charcoal.
    let display_title = Pos2::new(lx, y + SECTION_GAP + 10.0);
    let mode = Rect::from_min_size(
        Pos2::new(lx + col_w - SELECT_W, display_title.y + TITLE_BAND + 1.0),
        Vec2::new(SELECT_W, FIELD_H),
    );
    // W1a: the CLOCK FORMAT toggle rides the DISPLAY section under the
    // window-mode selector — same right-aligned selector grammar.
    let clock_format = Rect::from_min_size(
        Pos2::new(lx + col_w - SELECT_W, mode.max.y + BTN_GAP + 1.0),
        Vec2::new(SELECT_W, FIELD_H),
    );
    let right = right_column(rx, col_w, top + TITLE_BAND);
    let save = Rect::from_min_size(
        Pos2::new(content.max.x - SAVE_W, content.max.y - BAND_H),
        Vec2::new(SAVE_W, BAND_H),
    );
    let reset = Rect::from_min_size(
        Pos2::new(save.min.x - BTN_GAP - RESET_W, save.min.y),
        Vec2::new(RESET_W, BAND_H),
    );
    let banner = Rect::from_min_max(
        Pos2::new(content.min.x, content.min.y),
        Pos2::new(content.max.x, content.min.y + BANNER_H),
    );
    FieldRects {
        poll,
        history,
        memory,
        process,
        gpu_poll,
        interface: right.interface,
        ping: right.ping,
        web: right.web,
        mode,
        clock_format,
        config_path: right.config_path,
        geoip: right.geoip,
        geoip_note: right.geoip_note,
        sunburst: right.sunburst,
        treemap: right.treemap,
        reset,
        save,
        banner,
        top,
        rx,
        col_w,
        display_title,
        file_title: right.file_title,
    }
}

/// One stepper row at `(x, y)`: label, `[-]`, value box, `[+]` right-aligned.
fn row_rects(x: f32, y: f32, col_w: f32) -> RowRects {
    let top = y + (ROW_PITCH - FIELD_H) / 2.0;
    let plus = Rect::from_min_size(Pos2::new(x + col_w - BTN, top), Vec2::splat(BTN));
    let minus = Rect::from_min_size(Pos2::new(plus.min.x - BTN_GAP - BTN, top), Vec2::splat(BTN));
    let value = Rect::from_min_size(
        Pos2::new(minus.min.x - VALUE_GAP - VALUE_W, top),
        Vec2::new(VALUE_W, FIELD_H),
    );
    let label = Rect::from_min_max(Pos2::new(x, top), Pos2::new(value.min.x - 12.0, plus.max.y));
    RowRects {
        label,
        minus,
        value,
        plus,
    }
}

/// The right column's NETWORK / FILE controls + title anchors (QW8b/M2:
/// DISPLAY moved to the left column to balance the two columns).
struct RightColumn {
    interface: Rect,
    ping: Rect,
    web: Rect,
    config_path: Rect,
    /// PA10: the `GEOIP DATABASE` row (under the config-path readout).
    geoip: Rect,
    /// PA10: the attribution footnote anchor (under the geoip row).
    geoip_note: Pos2,
    /// FU1: the `SUNBURST DEPTH` stepper row (under the geo footnote).
    sunburst: RowRects,
    /// FU1: the `TREEMAP DEPTH` stepper row (under the sunburst row).
    treemap: RowRects,
    file_title: Pos2,
}

fn right_column(rx: f32, col_w: f32, first_row_y: f32) -> RightColumn {
    let ping = Rect::from_min_size(
        Pos2::new(rx + col_w - TEXT_W, first_row_y + ROW_PITCH + 1.0),
        Vec2::new(TEXT_W, FIELD_H),
    );
    let web = Rect::from_min_size(
        Pos2::new(rx + col_w - TEXT_W, ping.max.y + BTN_GAP + 1.0),
        Vec2::new(TEXT_W, FIELD_H),
    );
    let interface = Rect::from_min_size(
        Pos2::new(rx + col_w - SELECT_W, first_row_y + 1.0),
        Vec2::new(SELECT_W, FIELD_H),
    );
    let file_y = web.max.y + SECTION_GAP + 10.0;
    let config_path = Rect::from_min_size(
        Pos2::new(rx, file_y + TITLE_BAND + 1.0),
        Vec2::new(col_w, FIELD_H),
    );
    // PA10: the geo row rides under the config-path readout (the FILE
    // section's data-file sibling); the attribution footnote pins below.
    let geoip = Rect::from_min_size(
        Pos2::new(rx, config_path.max.y + BTN_GAP + 1.0),
        Vec2::new(col_w, FIELD_H),
    );
    let geoip_note = Pos2::new(rx, geoip.max.y + 8.0);
    // FU1: the File Usage depth steppers ride under the geo footnote — the
    // FILE section's viz-depth controls (the settings modal's only depth UI;
    // the File Usage modal itself carries no inline steppers).
    let depth_y = geoip_note.y + 12.0;
    let sunburst = row_rects(rx, depth_y, col_w);
    let treemap = row_rects(rx, depth_y + ROW_PITCH, col_w);
    RightColumn {
        interface,
        ping,
        web,
        config_path,
        geoip,
        geoip_note,
        sunburst,
        treemap,
        file_title: Pos2::new(rx, file_y),
    }
}

// ── DF10: the interface dropdown popup geometry ───────────────────────────
// The dropdown rows are pure layout too (the module's single-source-of-truth
// contract): the painter and the interaction tests derive the same rects.

/// DF10: dropdown row pitch — the sharp HUD's compact row (the ledger's
/// 30/34 px rows are data rows; a menu row is chrome).
const POPUP_ROW_H: f32 = 24.0;
/// DF10: the panel's inner padding around the row stack.
const POPUP_PAD: f32 = 5.0;
/// DF10: the gap between the selector box and the popup panel.
const POPUP_GAP: f32 = 2.0;

/// DF10: the open interface dropdown — the panel rect + one hit rect per
/// interface row (panel order).
#[derive(Debug, Clone, PartialEq)]
pub struct InterfacePopup {
    /// The popup panel rect (width follows the selector box).
    pub panel: Rect,
    /// One hit rect per interface row, in panel order.
    pub items: Vec<Rect>,
}

/// DF10: pure geometry of the dropdown: the panel seats directly under the
/// selector box (left-aligned with it), flipping above when the content rect
/// cannot carry it below; one [`POPUP_ROW_H`] row per interface.
pub fn interface_popup(anchor: Rect, count: usize, content: Rect) -> InterfacePopup {
    let width = anchor.width();
    let height = POPUP_PAD * 2.0 + count as f32 * POPUP_ROW_H;
    let below = Pos2::new(anchor.min.x, anchor.max.y + POPUP_GAP);
    let above = Pos2::new(anchor.min.x, anchor.min.y - POPUP_GAP - height);
    let min = if below.y + height <= content.max.y {
        below
    } else {
        above
    };
    let items = (0..count)
        .map(|i| {
            Rect::from_min_size(
                Pos2::new(
                    min.x + POPUP_PAD,
                    min.y + POPUP_PAD + i as f32 * POPUP_ROW_H,
                ),
                Vec2::new(width - POPUP_PAD * 2.0, POPUP_ROW_H),
            )
        })
        .collect();
    InterfacePopup {
        panel: Rect::from_min_size(min, Vec2::new(width, height)),
        items,
    }
}
