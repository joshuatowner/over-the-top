//! AL5/S3: the rule editor's render flow — the aligned ledger table (the
//! grammar lives in [`super::table`]: every head anchor shares the cells'
//! exact column x-coordinate, the CRIT rows carry the reserved `#c40606`
//! dot, the sharp 32×16 toggle reports instant `set_enabled`s), the pinned
//! action band (`+ ADD RULE` white-filled + the two strokes + the honest
//! rule count) and the draft band's hit pass. The draft band's grammar
//! lives in [`super::draft`], the metric selector's dropdown in
//! [`super::metric_popup`].
//!
//! [`EditorGeo`] is the single source of truth: the hit pass, the dispatch,
//! every paint pass and the tests derive the same rects, so the head/cell
//! alignment the diagnosis flagged cannot drift again.

use eframe::egui::{self, Align2, Pos2, Rect, Vec2};

use ott_core::alerts::RuleView;

use super::super::render::{clicked, label_node};
use super::super::SettingsState;
use super::draft::{self, DraftGeo, DraftHits};
use super::metric_popup;
use super::table::{
    paint_table_head, paint_table_rows, row_rect, row_toggle_rect, table_max_scroll, HEAD_H,
};
use super::RuleAction;
use crate::{theme, widgets::processes};

// Editor geometry.
/// The action band's height (22px buttons + slack).
const ACTION_H: f32 = 34.0;
/// The draft band's height (header + two 32px field rows + the button row).
pub(crate) const DRAFT_H: f32 = 132.0;

/// S3: the editor's pure geometry for one frame — the scroll viewport, the
/// pinned action band's anchor, the draft band (when open) and the table's
/// column anchors ([`super::table::TableColumns`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EditorGeo {
    /// The table's scroll viewport (head bottom → action band top).
    pub viewport: Rect,
    /// The action band's top y (pinned above the draft band / bottom edge).
    pub band_y: f32,
    /// The draft band's top y (`None` while no draft is open).
    pub draft_top: Option<f32>,
    /// The table's column anchors.
    pub cols: super::table::TableColumns,
    /// The draft band's control rects (`None` while no draft is open).
    pub draft: Option<DraftGeo>,
}

impl EditorGeo {
    /// S3: the editor's geometry for one frame — `draft_open` seats the
    /// draft band + its geometry, `id_editable` the new rule's ID box.
    pub(crate) fn new(rect: Rect, draft_open: bool, id_editable: bool) -> Self {
        let draft_top = draft_open.then(|| rect.bottom() - DRAFT_H);
        let band_bottom = draft_top.map_or(rect.bottom() - 4.0, |top| top - 4.0);
        let band_y = band_bottom - ACTION_H;
        let viewport = Rect::from_min_max(
            Pos2::new(rect.min.x, rect.top() + HEAD_H),
            Pos2::new(rect.max.x, (band_y - 4.0).max(rect.top() + HEAD_H)),
        );
        let cols = super::table::TableColumns::new(rect);
        let geo_draft =
            draft_open.then(|| DraftGeo::new(rect, rect.bottom() - DRAFT_H, id_editable));
        Self {
            viewport,
            band_y,
            draft_top,
            cols,
            draft: geo_draft,
        }
    }
}

/// Renders the rule editor inside `rect` (a detail-shell content rect
/// right of the 150px rail): the scrollable ledger table + the pinned
/// action band + the open draft band (+ the metric dropdown over them).
pub fn render_rules_editor(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut SettingsState,
    views: &[RuleView],
    action: &mut Option<RuleAction>,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let draft = state.rules_editor.draft.as_ref();
    let geo = EditorGeo::new(rect, draft.is_some(), draft.is_some_and(|d| d.id_editable));
    // The scroll clamps into the stack's tail every frame (the viewport
    // shrinks under the draft band).
    let max_scroll = table_max_scroll(views.len(), geo.viewport.height());
    state.rules_editor.table_scroll = state.rules_editor.table_scroll.clamp(0.0, max_scroll);
    let popup_open = state.rules_editor.metric_popup_open && state.rules_editor.draft.is_some();

    // ── Hit pass (allocation order = click priority: rows, band, draft;
    // the open dropdown's catcher + rows ride after everything) ────────────
    let hits = hit_pass(ui, rect, &geo, state, views, popup_open);
    // The wheel over the table viewport scrolls the stack (the open
    // dropdown owns the wheel while it is up).
    if !popup_open && ui.rect_contains_pointer(geo.viewport) {
        let delta = ui.input(|i| i.smooth_scroll_delta().y);
        if delta != 0.0 {
            state.rules_editor.table_scroll =
                (state.rules_editor.table_scroll - delta).clamp(0.0, max_scroll);
        }
    }
    // ── Dispatch ──────────────────────────────────────────────────────────
    dispatch_editor(hits, state, views, action);
    // ── Paint pass ────────────────────────────────────────────────────────
    let ctx = ui.ctx().clone();
    paint_table_head(ui.painter(), &ctx, rect, &geo.cols);
    paint_table_rows(
        ui,
        &ctx,
        rect,
        geo.viewport,
        &geo.cols,
        state.rules_editor.table_scroll,
        state.rules_editor.selected,
        views,
    );
    paint_action_band(ui, &ctx, rect, geo.band_y, state, views.len());
    if let (Some(top), Some(draft_geo)) = (geo.draft_top, geo.draft.as_ref()) {
        draft::paint_draft_band(ui.painter(), &ctx, rect, top, draft_geo, state);
        if !popup_open {
            // The band's interactive controls (the segmented toggle's house
            // grammar couples hit + paint + dispatch in one call).
            draft::paint_draft_controls(ui, draft_geo, state);
        }
    }
    if popup_open {
        metric_popup::paint_metric_popup(ui, rect, &geo, state);
    }
    // The real `TextEdit`s allocate last (focus + change rides the change
    // frame) — the open dropdown freezes the band behind it, so they skip
    // their allocation while it is up.
    if let Some(draft_geo) = geo.draft.as_ref() {
        if !popup_open {
            draft::paint_draft_text_fields(ui, draft_geo, state);
        }
    }
}

/// One frame's click results (the hit pass fills them; [`dispatch_editor`]
/// consumes them — the allocation and the side effects stay separated).
struct HitPass {
    /// The table row's hits: `(row, toggle)` — the toggle wins when both
    /// rects contain the pointer (the smaller widget allocated later).
    table: (Option<usize>, Option<usize>),
    add: bool,
    test: bool,
    reload: bool,
    draft: DraftHits,
}

/// The hit pass: the visible rows + their toggles (culled to the viewport —
/// a scrolled-out row claims no hits), the action band's buttons and the
/// draft band's rects (skipped while the dropdown owns the editor).
#[allow(clippy::too_many_arguments)] // the `paint_row` precedent
fn hit_pass(
    ui: &mut egui::Ui,
    rect: Rect,
    geo: &EditorGeo,
    state: &SettingsState,
    views: &[RuleView],
    popup_open: bool,
) -> HitPass {
    let scroll = state.rules_editor.table_scroll;
    let mut row_clicked: Option<usize> = None;
    let mut toggle_clicked: Option<usize> = None;
    for i in 0..views.len() {
        let row = row_rect(rect, i, scroll);
        if !row.intersects(geo.viewport) {
            continue;
        }
        if clicked(ui, row, true) {
            row_clicked = Some(i);
        }
        if clicked(ui, row_toggle_rect(&geo.cols, row), true) {
            toggle_clicked = Some(i);
        }
    }
    let buttons = action_band_rects(rect, geo.band_y);
    let draft = match geo.draft.as_ref() {
        Some(draft_geo) if !popup_open => draft::draft_hits(ui, draft_geo),
        _ => DraftHits::default(),
    };
    HitPass {
        table: (row_clicked, toggle_clicked),
        add: clicked(ui, buttons[0], true),
        test: clicked(ui, buttons[1], true),
        reload: clicked(ui, buttons[2], true),
        draft,
    }
}

/// The editor's side-effect dispatch — the widget reports, the app acts.
fn dispatch_editor(
    hits: HitPass,
    state: &mut SettingsState,
    views: &[RuleView],
    action: &mut Option<RuleAction>,
) {
    let (row_clicked, toggle_clicked) = hits.table;
    if let Some(i) = toggle_clicked {
        if let Some(view) = views.get(i) {
            *action = Some(RuleAction::SetEnabled(view.id.clone(), !view.enabled));
        }
    } else if let Some(i) = row_clicked {
        if let Some(view) = views.get(i) {
            state.rules_editor.toggle_row(i, view);
        }
    }
    if hits.add {
        state.rules_editor.open_add(views);
    }
    if hits.test {
        *action = Some(RuleAction::TestAlert);
    }
    if hits.reload {
        *action = Some(RuleAction::Reload);
    }
    dispatch_draft(&hits.draft, state, action);
}

/// The draft band's dispatch: the metric selector's toggle, APPLY (→
/// `Upsert`; an empty id refuses with the honest status) and DISCARD.
fn dispatch_draft(hits: &DraftHits, state: &mut SettingsState, action: &mut Option<RuleAction>) {
    if hits.metric_box {
        let editor = &mut state.rules_editor;
        editor.metric_popup_open = !editor.metric_popup_open;
        editor.metric_popup_scroll = 0.0;
    }
    if hits.discard {
        state.rules_editor.close();
    }
    if hits.apply {
        match state.rules_editor.to_rule() {
            Some(rule) => {
                *action = Some(RuleAction::Upsert(rule));
                state.rules_editor.close();
            }
            None => {
                state.rule_status = Some("RULE ID MUST NOT BE EMPTY".to_owned());
            }
        }
    }
}

/// The action band's three button rects (left-anchored, 10px gaps — the
/// click test aims through this seam).
pub(crate) fn action_band_rects(rect: Rect, band_y: f32) -> [Rect; 3] {
    const WIDTHS: [f32; 3] = [112.0, 144.0, 128.0];
    const GAP: f32 = 10.0;
    let mut out = [Rect::ZERO; 3];
    let mut x = rect.min.x + 18.0;
    for (i, w) in WIDTHS.into_iter().enumerate() {
        out[i] = Rect::from_min_size(Pos2::new(x, band_y + 6.0), Vec2::new(w, 22.0));
        x += w + GAP;
    }
    out
}

/// The pinned action band: the `+ ADD RULE` white-filled button + the two
/// strokes + the honest line (the app's feedback or the rule count).
#[allow(clippy::too_many_arguments)] // the `paint_row` precedent
fn paint_action_band(
    ui: &egui::Ui,
    ctx: &egui::Context,
    rect: Rect,
    band_y: f32,
    state: &SettingsState,
    count: usize,
) {
    let painter = ui.painter();
    let buttons = action_band_rects(rect, band_y);
    for (i, label) in ["+ ADD RULE", "SEND TEST ALERT", "RELOAD RULES"]
        .iter()
        .enumerate()
    {
        super::super::controls::paint_sharp_button(
            painter,
            buttons[i],
            label,
            if i == 0 {
                super::super::controls::ButtonStyle::Filled
            } else {
                super::super::controls::ButtonStyle::Stroke
            },
            true,
        );
    }
    let line = state
        .rule_status
        .clone()
        .unwrap_or_else(|| format!("{count} RULES"));
    let font = theme::exo(theme::MICRO_SIZE);
    let avail = (rect.max.x - 20.0 - buttons[2].max.x - 16.0).max(40.0);
    let shown = processes::truncate(ctx, &font, &line, avail);
    label_node(ctx, &shown);
    painter.text(
        Pos2::new(rect.max.x - 20.0, band_y + 17.0),
        Align2::RIGHT_CENTER,
        &shown,
        font,
        theme::INK_SUB,
    );
}
