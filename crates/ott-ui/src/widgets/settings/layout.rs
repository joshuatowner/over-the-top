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
    /// Interface selector box (click cycles detected interfaces).
    pub interface: Rect,
    /// Ping-target text field.
    pub ping: Rect,
    /// Web-target text field.
    pub web: Rect,
    /// Window-mode selector box (click cycles the four modes).
    pub mode: Rect,
    /// Config-path readout row.
    pub config_path: Rect,
    /// PA10: the `GEOIP DATABASE` row (status + DOWNLOAD/UPDATE button).
    pub geoip: Rect,
    /// PA10: the geo attribution footnote anchor (under the geoip row).
    pub geoip_note: Pos2,
    /// RESET DEFAULTS button.
    pub reset: Rect,
    /// SAVE button.
    pub save: Rect,
    /// Validation banner / status band.
    pub banner: Rect,
    /// Right column x origin + column width (section rules).
    pub rx: f32,
    pub col_w: f32,
    /// DISPLAY / FILE section-title anchors (right column).
    pub display_title: Pos2,
    pub file_title: Pos2,
}

/// Pure layout of the whole form inside `rect`.
pub fn layout(content: Rect) -> FieldRects {
    let col_w = ((content.width() - COL_GAP) / 2.0).max(0.0);
    let lx = content.min.x;
    let rx = lx + col_w + COL_GAP;
    let mut y = content.min.y + TITLE_BAND;
    let poll = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let history = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let memory = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let process = row_rects(lx, y, col_w);
    y += ROW_PITCH;
    let gpu_poll = row_rects(lx, y, col_w);
    let right = right_column(rx, col_w, content.min.y + TITLE_BAND);
    let save = Rect::from_min_size(
        Pos2::new(content.max.x - SAVE_W, content.max.y - BAND_H),
        Vec2::new(SAVE_W, BAND_H),
    );
    let reset = Rect::from_min_size(
        Pos2::new(save.min.x - BTN_GAP - RESET_W, save.min.y),
        Vec2::new(RESET_W, BAND_H),
    );
    let banner = Rect::from_min_max(
        Pos2::new(content.min.x, reset.min.y - BANNER_H - 6.0),
        Pos2::new(content.max.x, reset.min.y - 6.0),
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
        mode: right.mode,
        config_path: right.config_path,
        geoip: right.geoip,
        geoip_note: right.geoip_note,
        reset,
        save,
        banner,
        rx,
        col_w,
        display_title: right.display_title,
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

/// The right column's NETWORK / DISPLAY / FILE controls + title anchors.
struct RightColumn {
    interface: Rect,
    ping: Rect,
    web: Rect,
    mode: Rect,
    config_path: Rect,
    /// PA10: the `GEOIP DATABASE` row (under the config-path readout).
    geoip: Rect,
    /// PA10: the attribution footnote anchor (under the geoip row).
    geoip_note: Pos2,
    display_title: Pos2,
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
    let display_y = web.max.y + SECTION_GAP + 10.0;
    let mode = Rect::from_min_size(
        Pos2::new(rx + col_w - SELECT_W, display_y + TITLE_BAND + 1.0),
        Vec2::new(SELECT_W, FIELD_H),
    );
    let file_y = mode.max.y + SECTION_GAP + 10.0;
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
    RightColumn {
        interface,
        ping,
        web,
        mode,
        config_path,
        geoip,
        geoip_note,
        display_title: Pos2::new(rx, display_y),
        file_title: Pos2::new(rx, file_y),
    }
}
