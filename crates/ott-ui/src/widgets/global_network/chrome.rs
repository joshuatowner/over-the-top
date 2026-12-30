//! GN3 chrome bands: the header-band extras (meta line + `GEO LOADED` /
//! `PARTIAL-OWNERSHIP` annunciators), the filter toolbar (sharp process
//! pills + 60 s churn note), the reserved lens frame (GN4 paints the map
//! inside) and the decluttered footer. NC7 retired the proto/state/cc
//! filter band, the pinned `SCOPE` band and the `socket-table` surface
//! note — the footer keeps the one quiet CC BY 4.0 credit the bundled
//! DB-IP Lite license requires.
//!
//! Sharp rectilinear grammar throughout (P0.1): 0px corners, 1px `#5C5C5C`
//! frames, white-inverted active cells; `#c40606` never fires here (no
//! critical net state in this feature — E15 §0).

use eframe::egui::{self, Align2, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::{
    theme,
    widgets::{
        detail_shell::{
            chip_rect, header_band_above, header_slots, paint_annunciator_chip, segmented_toggle,
        },
        processes,
    },
};

use super::{label_node, GlobalNetworkState, LensMode};

/// Toolbar band height (process pills + churn note).
pub const TOOLBAR_H: f32 = 36.0;
/// Footer band height (NC7: the one quiet credit line pinned to the
/// surface bottom — the retired honest-scope band's 44px two-line budget
/// shrinks to a single tiny row).
pub const FOOTER_H: f32 = 16.0;
/// Shared cell/pill height (P0.1 annunciator band).
pub const CELL_H: f32 = 20.0;
/// Cell side padding.
pub const CELL_PAD_X: f32 = 9.0;
/// Gap between adjacent process pills.
pub const PILL_GAP: f32 = 8.0;
/// Gap between the lens toggle and the toolbar content that follows it.
pub const SEG_GAP: f32 = 16.0;
/// Gap between the `FILTER` caption and the first pill.
pub const CAP_GAP: f32 = 8.0;
/// Lens frame caption strip height.
pub const CAP_H: f32 = 24.0;
/// Gap between the two body columns.
pub const COL_GAP: f32 = 12.0;
/// Left (lens) column fraction of the body width (the r2 766/1216 split).
pub const LEFT_COL_FRAC: f32 = 0.615;
/// The filter-row caption (r2 verbatim).
pub const FILTER_CAP: &str = "FILTER";
/// The footer's single quiet credit (NC7 declutter): the CC BY 4.0
/// attribution the bundled DB-IP Lite license requires wherever its data
/// is shown — one tiny line; the retired honest band's scope line and
/// surface note are gone (the honesty story rides the header chips + the
/// ledger footnotes).
pub const GEO_CREDIT: &str = "GeoIP: DB-IP Lite (db-ip.com) · CC BY 4.0";
/// Lens frame caption + projection meta (GN4 paints the body inside).
pub const LENS_CAP: &str = "LENS · 2D EQUIRECTANGULAR";
pub const LENS_META_OFFLINE: &str = "projection: plate carrée · GEO-OFFLINE";
/// Lens frame caption (GN5 globe mode, r2 verbatim).
pub const LENS_CAP_3D: &str = "LENS · 3D ORTHOGRAPHIC GLOBE";
/// Lens-mode toggle cell labels (r2 `[2D MAP │ 3D GLOBE]`).
pub const LENS_OPTIONS: [&str; 2] = ["2D MAP", "3D GLOBE"];

/// One process pill: label + painted/clickable rect.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterPill {
    /// Pill label (`ALL`, process name).
    pub label: String,
    /// The pill rect (hit area == paint area).
    pub rect: Rect,
}

/// The `[2D MAP │ 3D GLOBE]` lens-toggle rect at the toolbar head (r2
/// grammar): equal cells sized off the wider label, `CELL_H` tall, vertically
/// centered in the band. Pure layout — the painter and the click tests share
/// it.
pub fn lens_toggle_rect(ctx: &egui::Context, band: Rect) -> Rect {
    let font = theme::exo(theme::TAG_SIZE);
    let cell_w = LENS_OPTIONS
        .iter()
        .map(|l| processes::measure(ctx, font.clone(), l))
        .fold(0.0, f32::max)
        + 2.0 * CELL_PAD_X;
    Rect::from_min_size(
        Pos2::new(band.min.x, band.min.y + (TOOLBAR_H - CELL_H) / 2.0),
        Vec2::new(cell_w * LENS_OPTIONS.len() as f32, CELL_H),
    )
}

/// The x where the toolbar content (`FILTER` caption + pills) starts: right
/// of the lens toggle (+ the segment gap); a band too narrow for the toggle
/// falls back to the band head (degrade, never overlap).
pub fn toolbar_content_x(ctx: &egui::Context, band: Rect) -> f32 {
    let toggle = lens_toggle_rect(ctx, band);
    if toggle.max.x + SEG_GAP > band.max.x {
        band.min.x
    } else {
        toggle.max.x + SEG_GAP
    }
}

/// Pure pill layout (the painter and the click tests share it): `ALL` +
/// the named groups in ledger order, laid out left-to-right after the
/// `FILTER` caption (right of the lens toggle); pills that overflow the band
/// are dropped.
pub fn pill_layout(ctx: &egui::Context, band: Rect, state: &GlobalNetworkState) -> Vec<FilterPill> {
    let font = theme::exo(theme::TAG_SIZE);
    let mut x = toolbar_content_x(ctx, band)
        + processes::measure(ctx, theme::exo(theme::MICRO_SIZE), FILTER_CAP)
        + 2.0 * CAP_GAP;
    let mut out = Vec::new();
    for label in state.pills() {
        let w = processes::measure(ctx, font.clone(), &label) + 2.0 * CELL_PAD_X;
        let rect = Rect::from_min_size(
            Pos2::new(x, band.min.y + (TOOLBAR_H - CELL_H) / 2.0),
            Vec2::new(w, CELL_H),
        );
        if rect.max.x > band.max.x {
            break;
        }
        x = rect.max.x + PILL_GAP;
        out.push(FilterPill { label, rect });
    }
    out
}

/// Header-band extras: the meta line right of the shell title and the
/// `PARTIAL-OWNERSHIP` / `GEO LOADED` chips right-anchored in the actions
/// slot (the shell owns title/✕/`Esc`; the widgets own their own chrome).
/// QW4a: the meta run ellipsis-fits into the room left of the chip row
/// ([`super::tokens::header_fit`]) so the two never overlap when the band
/// narrows.
pub fn paint_header_band(ui: &mut egui::Ui, content: Rect, state: &GlobalNetworkState) {
    let slots = header_slots(header_band_above(content), 0.0);
    let ctx = ui.ctx();
    let fit = super::tokens::header_fit(ctx, content, state);
    if let Some(meta) = &fit.meta {
        label_node(ctx, meta);
        ui.painter().text(
            Pos2::new(fit.meta_x, slots.cy),
            Align2::LEFT_CENTER,
            meta,
            theme::exo(theme::LABEL_SIZE),
            theme::INK_SUB,
        );
    }
    // Chips laid left-to-right from the shared bound (r2 grammar:
    // PARTIAL-OWNERSHIP, then GEO rightmost) — `chips_left` is the same
    // bound the meta run fits against, so painter and fit agree exactly.
    let mut x = fit.chips_left;
    for (label, tone) in super::tokens::header_chips(state) {
        let rect = chip_rect(ctx, Pos2::new(x, slots.cy - 9.0), label, false);
        paint_annunciator_chip(ui.painter(), rect, label, tone, false);
        label_node(ctx, label);
        x = rect.max.x + PILL_GAP;
    }
}

/// The filter toolbar: the `[2D MAP │ 3D GLOBE]` lens toggle (GN5) +
/// `FILTER` caption + process pills (click = set / `ALL` = clear) + the
/// 60 s churn note right.
pub fn paint_toolbar(ui: &mut egui::Ui, band: Rect, state: &mut GlobalNetworkState) {
    let cy = band.min.y + TOOLBAR_H / 2.0;
    let ctx = ui.ctx().clone();
    let toggle = lens_toggle_rect(&ctx, band);
    let active = match state.lens_mode() {
        LensMode::Map2D => 0,
        LensMode::Globe3D => 1,
    };
    let resp = segmented_toggle(ui, toggle, &LENS_OPTIONS, active);
    match resp.clicked {
        Some(0) => state.set_lens_mode(LensMode::Map2D),
        Some(1) => state.set_lens_mode(LensMode::Globe3D),
        _ => {}
    }
    let start = toolbar_content_x(&ctx, band);
    label_node(&ctx, FILTER_CAP);
    ui.painter().text(
        Pos2::new(start, cy),
        Align2::LEFT_CENTER,
        FILTER_CAP,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    for pill in pill_layout(ui.ctx(), band, state) {
        let active = if pill.label == "ALL" {
            state.filters().process.is_none()
        } else {
            state.filters().process.as_deref() == Some(pill.label.as_str())
        };
        if paint_cell(ui, pill.rect, &pill.label, active) {
            state.set_process(if pill.label == "ALL" {
                None
            } else {
                Some(pill.label.as_str())
            });
        }
    }
    if let Some(note) = state.churn_note() {
        label_node(ui.ctx(), &note);
        ui.painter().text(
            Pos2::new(band.max.x, cy),
            Align2::RIGHT_CENTER,
            &note,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
}

/// Paints one sharp filter cell: 1px `#5C5C5C` frame, white-inverted active
/// cell (P0.1 toggle grammar), quiet hover wash, pointing-hand cursor.
/// Returns `true` when the cell was clicked this frame.
fn paint_cell(ui: &mut egui::Ui, rect: Rect, label: &str, active: bool) -> bool {
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let font = theme::exo(theme::TAG_SIZE);
    if active {
        painter.rect_filled(rect, theme::RADIUS_SHARP, theme::PRIMARY);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            theme::BG,
        );
    } else {
        if resp.hovered() {
            painter.rect_filled(rect, theme::RADIUS_SHARP, processes::over(theme::BG, 0.1));
        }
        painter.rect_stroke(
            rect,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::INK_DIM),
            StrokeKind::Middle,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            theme::INK_SUB,
        );
    }
    label_node(ui.ctx(), label);
    resp.clicked()
}

/// The lens frame's projection meta (T6b): honest per-DB-kind — a City DB
/// plots exact city coordinates, a Country DB plots country centroids
/// (the E15 §3.4 per-field pattern; never a stale vendor claim).
pub fn lens_meta(geo: &ott_core::GeoStatus) -> String {
    match geo {
        ott_core::GeoStatus::Loaded {
            db: ott_core::GeoDbKind::City,
        } => "projection: plate carrée · city coordinates".to_owned(),
        ott_core::GeoStatus::Loaded {
            db: ott_core::GeoDbKind::Country,
        } => "projection: plate carrée · country centroids".to_owned(),
        ott_core::GeoStatus::Loaded { .. } => "projection: plate carrée · geo DB".to_owned(),
        _ => LENS_META_OFFLINE.to_owned(),
    }
}

/// The reserved lens frame: 1px sharp frame + caption strip + projection
/// meta over a hairline — the caption/meta follow the active lens mode
/// (GN4 2D map / GN5 3D globe paint the body inside).
pub fn paint_lens_frame(ui: &mut egui::Ui, rect: Rect, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    let (cap, meta): (String, String) = match state.lens_mode() {
        LensMode::Map2D => (LENS_CAP.to_owned(), lens_meta(state.geo())),
        LensMode::Globe3D => (
            LENS_CAP_3D.to_owned(),
            super::globe_3d::globe_meta(state.globe()),
        ),
    };
    label_node(ctx, &cap);
    painter.text(
        Pos2::new(rect.min.x + 12.0, rect.min.y + CAP_H / 2.0),
        Align2::LEFT_CENTER,
        &cap,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    label_node(ctx, &meta);
    painter.text(
        Pos2::new(rect.max.x - 12.0, rect.min.y + CAP_H / 2.0),
        Align2::RIGHT_CENTER,
        meta,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + CAP_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// The decluttered footer (NC7): one tiny quiet line — the CC BY 4.0
/// credit the bundled DB-IP Lite license requires — right-anchored in the
/// surface's bottom band over the shared hairline. The old band's `SCOPE`
/// lead, scope line and `socket-table` surface note are retired (the
/// honesty story rides the header chips + the ledger footnotes).
pub fn paint_footer(ui: &mut egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y,
        Stroke::new(1.0, theme::SECONDARY),
    );
    let cy = rect.min.y + rect.height() / 2.0;
    label_node(ctx, GEO_CREDIT);
    painter.text(
        Pos2::new(rect.max.x, cy),
        Align2::RIGHT_CENTER,
        GEO_CREDIT,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}
