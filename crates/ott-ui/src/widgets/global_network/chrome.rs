//! GN3 chrome bands: the header-band extras (meta line + `GEO LOADED` /
//! `PARTIAL-OWNERSHIP` annunciators), the filter toolbar (sharp process
//! pills + 60 s churn note), the proto/state/cc filter band, the reserved
//! lens frame (GN4 paints the map inside) and the pinned honest-scope band.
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
/// Filter band height (proto / state / cc segmented cells).
pub const FILT_H: f32 = 28.0;
/// Honest-scope band height (two lines pinned to the surface bottom).
pub const HONEST_H: f32 = 44.0;
/// Shared cell/pill height (P0.1 annunciator band).
pub const CELL_H: f32 = 20.0;
/// Cell side padding.
pub const CELL_PAD_X: f32 = 9.0;
/// Gap between adjacent process pills.
pub const PILL_GAP: f32 = 8.0;
/// Gap between filter controls (proto / state / cc).
pub const SEG_GAP: f32 = 16.0;
/// Caption-to-frame gap inside a filter control.
pub const CAP_GAP: f32 = 8.0;
/// Lens frame caption strip height.
pub const CAP_H: f32 = 24.0;
/// Gap between the two body columns.
pub const COL_GAP: f32 = 12.0;
/// Left (lens) column fraction of the body width (the r2 766/1216 split).
pub const LEFT_COL_FRAC: f32 = 0.615;
/// The filter-row caption (r2 verbatim).
pub const FILTER_CAP: &str = "FILTER";
/// Pinned-band lead (r2 verbatim).
pub const HONEST_LABEL: &str = "SCOPE";
/// The pinned scope line (footnote, r2 verbatim).
pub const HONEST_SCOPE: &str =
    "per-app country / endpoints only — no per-peer MB/s or RTT without eBPF or active probing.";
/// Geo attribution line (GEO LOADED mode): the CC BY 4.0 credit the DB-IP
/// Lite license requires (T6b), plus the surface's honesty contract.
pub const GEO_ATTRIBUTION: &str = "GeoIP: offline DB-IP Lite — IP Geolocation by DB-IP (https://db-ip.com) · CC BY 4.0 · endpoint list in-memory only, never persisted · zero network geolocation calls.";
/// Geo attribution line (GEO-OFFLINE degrade, E15 §3.4): PA10 replaced the
/// passive drop-path hint with the one-click install pointer (the map
/// lens's `[DOWNLOAD GEOIP DB]` button carries the source + license).
pub const GEO_OFFLINE_NOTE: &str = "GeoIP: no DB loaded — one-click DB-IP Lite install available in the map lens · endpoint list in-memory only, never persisted · zero network geolocation calls.";
/// Surface footer right note (r2 verbatim).
pub const SURFACE_NOTE: &str = "socket-table layer · /proc/net";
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

/// One segmented filter control (proto / state / cc): caption + cell row.
#[derive(Debug, Clone, PartialEq)]
pub struct SegControl {
    /// Caption label painted left of the frame.
    pub caption: &'static str,
    /// Cell labels (index 0 is always `ALL`).
    pub labels: Vec<String>,
    /// Active cell index (the filter's current value, `ALL` = 0).
    pub active: usize,
    /// The framed cell row rect.
    pub frame: Rect,
    /// Per-cell rects (index-aligned with `labels`).
    pub cells: Vec<Rect>,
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

/// Pure segmented-control layout (the painter and the click tests share
/// it): proto → state → cc left-to-right, each `CAPTION [cells]`; controls
/// that overflow the band are dropped whole.
pub fn seg_layouts(ctx: &egui::Context, band: Rect, state: &GlobalNetworkState) -> Vec<SegControl> {
    let f = state.filters();
    let mut defs: Vec<(&'static str, Vec<String>, usize)> = Vec::new();
    let proto_opts = state.proto_options();
    let proto_active = match f.proto {
        None => "ALL",
        Some(ott_core::Proto::Tcp) => "TCP",
        Some(ott_core::Proto::Udp) => "UDP",
    };
    let proto_idx = active_index(&proto_opts, proto_active);
    defs.push(("PROTO", proto_opts, proto_idx));
    let state_opts = state.state_options();
    let state_active = f.state.clone().unwrap_or_else(|| "ALL".to_owned());
    let state_idx = active_index(&state_opts, &state_active);
    defs.push(("STATE", state_opts, state_idx));
    let cc_opts = state.cc_options();
    let cc_active = f.cc.clone().unwrap_or_else(|| "ALL".to_owned());
    let cc_idx = active_index(&cc_opts, &cc_active);
    defs.push(("CC", cc_opts, cc_idx));
    let mut out = Vec::new();
    let mut x = band.min.x;
    for (caption, labels, active) in defs {
        let cap_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), caption);
        let cell_ws: Vec<f32> = labels
            .iter()
            .map(|l| processes::measure(ctx, theme::exo(theme::TAG_SIZE), l) + 2.0 * CELL_PAD_X)
            .collect();
        let w = cap_w + CAP_GAP + cell_ws.iter().sum::<f32>();
        if x + w > band.max.x {
            break;
        }
        let cy = band.min.y + (FILT_H - CELL_H) / 2.0;
        let frame_x = x + cap_w + CAP_GAP;
        let mut cells = Vec::new();
        let mut cx = frame_x;
        for cw in &cell_ws {
            cells.push(Rect::from_min_size(
                Pos2::new(cx, cy),
                Vec2::new(*cw, CELL_H),
            ));
            cx += cw;
        }
        out.push(SegControl {
            caption,
            labels,
            active,
            frame: Rect::from_min_size(Pos2::new(frame_x, cy), Vec2::new(cx - frame_x, CELL_H)),
            cells,
        });
        x = cx + SEG_GAP;
    }
    out
}

/// Index of `label` in `labels` (defensive: falls back to the ALL cell).
fn active_index(labels: &[String], label: &str) -> usize {
    labels.iter().position(|l| l == label).unwrap_or(0)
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

/// The proto / state / cc filter band: caption + segmented cells; a cell
/// click sets the facet (`ALL` clears it).
pub fn paint_filter_band(ui: &mut egui::Ui, band: Rect, state: &mut GlobalNetworkState) {
    for ctl in seg_layouts(ui.ctx(), band, state) {
        let cap_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), ctl.caption);
        label_node(ui.ctx(), ctl.caption);
        ui.painter().text(
            Pos2::new(ctl.frame.min.x - CAP_GAP - cap_w, ctl.frame.center().y),
            Align2::LEFT_CENTER,
            ctl.caption,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        let mut clicked: Option<usize> = None;
        for (i, cell) in ctl.cells.iter().enumerate() {
            if paint_cell(ui, *cell, &ctl.labels[i], i == ctl.active) && clicked.is_none() {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            apply_seg_click(state, ctl.caption, &ctl.labels[i]);
        }
    }
}

/// Route a segmented-cell click onto the matching filter facet.
fn apply_seg_click(state: &mut GlobalNetworkState, caption: &str, label: &str) {
    match caption {
        "PROTO" => state.set_proto(match label {
            "TCP" => Some(ott_core::Proto::Tcp),
            "UDP" => Some(ott_core::Proto::Udp),
            _ => None,
        }),
        "STATE" => state.set_state(if label == "ALL" { None } else { Some(label) }),
        "CC" => state.set_cc(if label == "ALL" { None } else { Some(label) }),
        _ => {}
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

/// The pinned honest-scope band (r2 verbatim): lead + scope line, the geo
/// attribution line and the surface note right.
pub fn paint_honest_band(ui: &mut egui::Ui, rect: Rect, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y,
        Stroke::new(1.0, theme::SECONDARY),
    );
    let cy1 = rect.min.y + 16.0;
    label_node(ctx, HONEST_LABEL);
    painter.text(
        Pos2::new(rect.min.x, cy1),
        Align2::LEFT_CENTER,
        HONEST_LABEL,
        theme::exo_bold(theme::MICRO_SIZE),
        theme::PRIMARY,
    );
    let lead_w = processes::measure(ctx, theme::exo_bold(theme::MICRO_SIZE), HONEST_LABEL);
    label_node(ctx, HONEST_SCOPE);
    painter.text(
        Pos2::new(rect.min.x + lead_w + 12.0, cy1),
        Align2::LEFT_CENTER,
        HONEST_SCOPE,
        theme::exo(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    let geo_line = match state.geo() {
        ott_core::GeoStatus::Loaded { .. } => GEO_ATTRIBUTION,
        _ => GEO_OFFLINE_NOTE,
    };
    let cy2 = rect.min.y + 32.0;
    label_node(ctx, geo_line);
    painter.text(
        Pos2::new(rect.min.x, cy2),
        Align2::LEFT_CENTER,
        geo_line,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    label_node(ctx, SURFACE_NOTE);
    painter.text(
        Pos2::new(rect.max.x, cy2),
        Align2::RIGHT_CENTER,
        SURFACE_NOTE,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}
