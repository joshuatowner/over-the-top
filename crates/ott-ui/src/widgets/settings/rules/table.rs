//! AL5/S3: the ledger table's grammar — the column anchors
//! ([`TableColumns`]: the head, the rows, the hit rects and the tests all
//! paint from the SAME x anchors, so the 16–26px head/cell misalignment the
//! diagnosis flagged cannot recur), the row geometry (28px pitch + scroll
//! shift), the CRIT dot (the reserved `#c40606` square — WARN rows stay
//! monochrome) and the sharp 32×16 toggle (the draft band's notify toggle
//! reuses [`paint_toggle`]).

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};

use ott_core::alerts::RuleView;

use super::super::render::label_node;
use crate::{theme, widgets::processes};

/// The table head's height (the column-label band).
pub(crate) const HEAD_H: f32 = 24.0;
/// The ledger row's pitch.
pub(crate) const ROW_H: f32 = 28.0;
/// The sharp toggle's geometry (S3: 32×16).
pub(crate) const TOG_W: f32 = 32.0;
pub(crate) const TOG_H: f32 = 16.0;
/// The CRIT dot's square side (the reserved `#c40606`, E19 §12).
const DOT: f32 = 4.0;
/// The gutter between the SEVERITY anchor and its CRIT dot.
const DOT_GUTTER: f32 = 12.0;

/// S3: the table's column anchors — every head label and every cell shares
/// the SAME x (RULE/METRIC/THRESHOLD/SEVERITY left-anchored; the ENABLED
/// head right-aligns to the toggle's right edge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TableColumns {
    pub rule_x: f32,
    pub metric_x: f32,
    pub threshold_x: f32,
    pub severity_x: f32,
    pub toggle_x: f32,
    pub toggle_right: f32,
}

impl TableColumns {
    pub(crate) fn new(rect: Rect) -> Self {
        Self {
            rule_x: rect.min.x + 20.0,
            metric_x: rect.min.x + 200.0,
            threshold_x: rect.min.x + 380.0,
            severity_x: rect.min.x + 530.0,
            toggle_x: rect.max.x - 20.0 - TOG_W,
            toggle_right: rect.max.x - 20.0,
        }
    }
}

/// Row `index`'s full-width rect at scroll `scroll` (the stack's top
/// anchors at the head's bottom; the scroll shifts it up).
pub(crate) fn row_rect(rect: Rect, index: usize, scroll: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            rect.min.x,
            rect.top() + HEAD_H + index as f32 * ROW_H - scroll,
        ),
        Vec2::new(rect.width(), ROW_H),
    )
}

/// Row `index`'s sharp toggle rect (32×16, vertically centered in the row).
pub(crate) fn row_toggle_rect(cols: &TableColumns, row: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(cols.toggle_x, row.center().y - TOG_H / 2.0),
        Vec2::new(TOG_W, TOG_H),
    )
}

/// The CRIT row's subtle `#c40606` dot — a 4px square in the SEVERITY
/// column's gutter. WARN rows carry none (they stay monochrome).
pub(crate) fn crit_dot_rect(cols: &TableColumns, view: &RuleView, cy: f32) -> Option<Rect> {
    view.severity.is_crit().then(|| {
        Rect::from_min_size(
            Pos2::new(cols.severity_x - DOT_GUTTER, cy - DOT / 2.0),
            Vec2::splat(DOT),
        )
    })
}

/// The stack's max scroll (`0` while every rule fits the viewport).
pub(crate) fn table_max_scroll(count: usize, viewport_h: f32) -> f32 {
    (count as f32 * ROW_H - viewport_h).max(0.0)
}

/// The table head: the column labels — every one at its column's exact x
/// anchor (ENABLED right-aligns to the toggle's right edge) — + the hairline.
pub(crate) fn paint_table_head(
    painter: &egui::Painter,
    ctx: &egui::Context,
    rect: Rect,
    cols: &TableColumns,
) {
    let font = theme::exo(theme::CAP_SIZE);
    let cy = rect.top() + HEAD_H / 2.0;
    for (text, x) in [
        ("RULE", cols.rule_x),
        ("METRIC", cols.metric_x),
        ("THRESHOLD", cols.threshold_x),
        ("SEVERITY", cols.severity_x),
    ] {
        label_node(ctx, text);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            theme::INK_DIM,
        );
    }
    label_node(ctx, "ENABLED");
    painter.text(
        Pos2::new(cols.toggle_right, cy),
        Align2::RIGHT_CENTER,
        "ENABLED",
        font,
        theme::INK_DIM,
    );
    painter.hline(
        rect.min.x..=rect.max.x,
        rect.top() + HEAD_H - 0.5,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// The table rows: the visible stack inside the viewport clip (the scroll
/// shifts it; the culled rows paint nothing) + the quiet scroll thumb.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_table_rows(
    ui: &egui::Ui,
    ctx: &egui::Context,
    rect: Rect,
    viewport: Rect,
    cols: &TableColumns,
    scroll: f32,
    selected: Option<usize>,
    views: &[RuleView],
) {
    let painter = ui.painter_at(viewport);
    for (i, view) in views.iter().enumerate() {
        let row = row_rect(rect, i, scroll);
        if !row.intersects(viewport) {
            continue;
        }
        paint_table_row(&painter, ctx, cols, view, row, selected == Some(i));
    }
    paint_scroll_thumb(&painter, viewport, views.len(), scroll);
}

/// One ledger row: the id + metric + threshold + severity (with the subtle
/// CRIT dot — the only red in the table) + the sharp 32×16 toggle; the
/// selected row carries a 1px frame, a silenced row dims every cell.
#[allow(clippy::too_many_arguments)] // the `paint_row` precedent
fn paint_table_row(
    painter: &egui::Painter,
    ctx: &egui::Context,
    cols: &TableColumns,
    view: &RuleView,
    row: Rect,
    selected: bool,
) {
    let cy = row.center().y;
    if selected {
        painter.rect_stroke(
            row,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
            StrokeKind::Middle,
        );
    }
    let dim = !view.enabled;
    let ink = if dim {
        theme::INK_DIM
    } else {
        theme::INK_PRIMARY
    };
    let id_font = theme::exo_medium(theme::MICRO_SIZE);
    let body_font = theme::exo(theme::MICRO_SIZE);
    // RULE: the id (medium, white — dim when the rule is silenced).
    cell(
        painter,
        ctx,
        cols.rule_x,
        cy,
        &view.id,
        id_font,
        cols.metric_x - cols.rule_x - 20.0,
        ink,
    );
    // METRIC: the display name (the calm gray tier).
    let metric = view.metric.display_name();
    cell(
        painter,
        ctx,
        cols.metric_x,
        cy,
        metric,
        body_font.clone(),
        cols.threshold_x - cols.metric_x - 20.0,
        if dim { theme::INK_DIM } else { theme::INK_SUB },
    );
    // THRESHOLD: the op + the integer-trimmed value with its unit.
    let threshold = threshold_cell_text(view);
    cell(
        painter,
        ctx,
        cols.threshold_x,
        cy,
        &threshold,
        body_font.clone(),
        cols.severity_x - DOT_GUTTER - cols.threshold_x - 8.0,
        ink,
    );
    // SEVERITY: the text + the subtle CRIT dot (the reserved red — E19 §12;
    // WARN rows stay monochrome).
    let sev = view.severity.as_str().to_uppercase();
    let sev_ink = if dim {
        theme::INK_DIM
    } else if view.severity.is_crit() {
        theme::INK_PRIMARY
    } else {
        theme::INK_SUB
    };
    cell(
        painter,
        ctx,
        cols.severity_x,
        cy,
        &sev,
        body_font,
        cols.toggle_x - cols.severity_x - 8.0,
        sev_ink,
    );
    if let Some(dot) = crit_dot_rect(cols, view, cy) {
        painter.rect_filled(dot, theme::RADIUS_SHARP, theme::ERROR);
    }
    // ENABLED: the sharp 32×16 toggle.
    paint_toggle(painter, row_toggle_rect(cols, row), view.enabled);
}

/// One left-anchored cell: the introspection label node + the text
/// truncated to the column's available width.
#[allow(clippy::too_many_arguments)] // the `hero::paint_cell` precedent
fn cell(
    painter: &egui::Painter,
    ctx: &egui::Context,
    x: f32,
    cy: f32,
    text: &str,
    font: FontId,
    avail: f32,
    ink: Color32,
) {
    label_node(ctx, text);
    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        processes::truncate(ctx, &font, text, avail),
        font,
        ink,
    );
}

/// The THRESHOLD cell's grammar: the op + the integer-trimmed threshold
/// with its unit (`>= 90°C`; bool metrics read `== FALSE`/`== TRUE`).
fn threshold_cell_text(view: &RuleView) -> String {
    let value = if view.metric.is_bool() {
        view.threshold.text().to_uppercase()
    } else {
        format!("{}{}", view.threshold.text(), view.metric.unit())
    };
    format!("{} {}", view.op.as_str(), value)
}

/// The sharp 32×16 on/off toggle (S3: white track + dark knob right when
/// ON; `#2B2B2B` bed + `#4D4D4D` border + dim knob left when OFF).
pub(super) fn paint_toggle(painter: &egui::Painter, rect: Rect, enabled: bool) {
    let knob = Vec2::splat(TOG_H - 4.0);
    if enabled {
        painter.rect_filled(rect, theme::RADIUS_SHARP, theme::PRIMARY);
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(rect.max.x - 2.0 - knob.x, rect.min.y + 2.0), knob),
            theme::RADIUS_SHARP,
            theme::BG,
        );
    } else {
        painter.rect_filled(rect, theme::RADIUS_SHARP, theme::GUIDE_TERTIARY);
        painter.rect_stroke(
            rect,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
            StrokeKind::Middle,
        );
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(rect.min.x + 2.0, rect.min.y + 2.0), knob),
            theme::RADIUS_SHARP,
            theme::INK_DIM,
        );
    }
}

/// The quiet 2px scroll thumb (the overflow affordance — only while the
/// stack overflows the viewport).
fn paint_scroll_thumb(painter: &egui::Painter, viewport: Rect, count: usize, scroll: f32) {
    let content_h = count as f32 * ROW_H;
    let vp_h = viewport.height();
    if content_h <= vp_h {
        return;
    }
    let max_scroll = content_h - vp_h;
    let thumb_h = (vp_h * vp_h / content_h).max(24.0).min(vp_h);
    let y = viewport.min.y + (scroll / max_scroll) * (vp_h - thumb_h);
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(viewport.max.x - 6.0, y), Vec2::new(2.0, thumb_h)),
        theme::RADIUS_SHARP,
        theme::GUIDE_PRIMARY,
    );
}
