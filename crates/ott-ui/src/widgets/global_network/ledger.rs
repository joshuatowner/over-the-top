//! GN3 endpoint ledger panel: the framed process-grouped table (PROC /
//! PID / CC / REMOTE ADDR : PORT / STATE) over the r2 grammar, with the
//! dim-not-hide filter inks, the row drop guard and the OWNERSHIP / GEO /
//! CHURN footnotes pinned to the panel bottom.
//!
//! Dim semantics (r2 renders): TIME_WAIT and unresolved-pid rows are
//! base-dim (`#9A9A9A` ink, `#4D4D4D` bar); when any filter is active the
//! non-matching rows dim a further step (`#5C5C5C`) — never hidden.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use ott_core::SocketRow;

use crate::{theme, widgets::processes};

use super::{label_node, GlobalNetworkState, UNRESOLVED};

// UN5 line-budget split (the `tokens.rs` precedent): the ledger vocabulary
// moved here out of `mod.rs` verbatim — re-exported from there so every
// call site stays put.

/// One ledger row: the GN1 socket row + its resolved geo label (`US`,
/// [`LOCAL`](super::LOCAL) or [`UNRESOLVED`] — the r2 CC column vocabulary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    /// The underlying socket-table row.
    pub row: SocketRow,
    /// Resolved country label for the remote endpoint (`None` remote →
    /// [`UNRESOLVED`]; LOCAL short-circuit → [`LOCAL`](super::LOCAL); DB
    /// miss → [`UNRESOLVED`]).
    pub cc: String,
}

impl LedgerRow {
    /// The process-group name (the r2 PROC column / pill vocabulary).
    pub fn proc_group(&self) -> &str {
        self.row.proc_name.as_deref().unwrap_or(UNRESOLVED)
    }
}

/// One process group in ledger order: the group name + the ledger indices
/// of its rows (sample order preserved within the group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessGroup {
    /// Process name or [`UNRESOLVED`].
    pub name: String,
    /// Ledger indices (sample order), state-rank sorted within the group.
    pub rows: Vec<usize>,
}

/// Caption strip height (`ENDPOINT LEDGER` band).
pub const CAP_H: f32 = 26.0;
/// Column-header row height.
pub const COLS_H: f32 = 20.0;
/// Row pitch (the r2 ~23px ledger rhythm).
pub const ROW_PITCH: f32 = 23.0;
/// Row text inset from the panel left.
pub const ROW_PAD_X: f32 = 12.0;
/// Left status bar width / height.
pub const BAR_W: f32 = 3.0;
pub const BAR_H: f32 = 12.0;
/// Column widths after the bar zone.
pub const COL_PROC: f32 = 70.0;
pub const COL_PID: f32 = 40.0;
pub const COL_CC: f32 = 48.0;
pub const COL_STATE: f32 = 52.0;
/// Footnote block: lead + 3 lines.
pub const FOOT_LEAD: f32 = 8.0;
pub const FOOT_PITCH: f32 = 14.0;
/// Below this panel width the table degrades to a note.
pub const MIN_W: f32 = 360.0;
/// Ledger caption (r2 verbatim).
pub const LEDGER_CAP: &str = "ENDPOINT LEDGER";
/// Caption subtitle (r2 verbatim).
pub const PROCESS_GROUPED: &str = "· process-grouped";
/// Drop-guard note (the house degrade grammar).
pub const ROWS_DROPPED: &str = "MORE ROWS — TALLER VIEWPORT";
/// Narrow-viewport degrade note.
pub const TOO_NARROW: &str = "LEDGER TOO NARROW — WIDEN VIEWPORT";

/// Column x positions from the panel left (shared by header + rows).
fn col_x(rect: Rect) -> [f32; 5] {
    let bar = rect.min.x + ROW_PAD_X;
    [
        bar + BAR_W + 8.0,                               // PROC
        bar + BAR_W + 8.0 + COL_PROC,                    // PID
        bar + BAR_W + 8.0 + COL_PROC + COL_PID,          // CC
        bar + BAR_W + 8.0 + COL_PROC + COL_PID + COL_CC, // REMOTE
        rect.max.x - ROW_PAD_X,                          // STATE (right edge)
    ]
}

/// The whole ledger column: framed panel, caption strip, column headers,
/// grouped rows (drop-guarded) and the pinned footnotes.
pub fn paint_ledger(ui: &egui::Ui, rect: Rect, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
    paint_caption(ui, rect, state);
    if rect.width() < MIN_W {
        label_node(ctx, TOO_NARROW);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            TOO_NARROW,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    let xs = col_x(rect);
    let cols_cy = rect.min.y + CAP_H + COLS_H / 2.0;
    for (i, head) in ["PROC", "PID", "CC", "REMOTE ADDR : PORT", "STATE"]
        .iter()
        .enumerate()
    {
        label_node(ctx, head);
        if i == 4 {
            painter.text(
                Pos2::new(xs[4], cols_cy),
                Align2::RIGHT_CENTER,
                *head,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        } else {
            painter.text(
                Pos2::new(xs[i], cols_cy),
                Align2::LEFT_CENTER,
                *head,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
    }
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + CAP_H + COLS_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    let order: Vec<usize> = state.groups().into_iter().flat_map(|g| g.rows).collect();
    let plan = ledger_plan(rect, order.len());
    for (drawn, idx) in order.iter().enumerate().take(plan.drawn) {
        let cy = plan.rows_top + drawn as f32 * ROW_PITCH + ROW_PITCH / 2.0;
        paint_row(ui, rect, state, *idx, cy);
    }
    // QW4b: the drop-guard note owns its own whole row slot below the rows
    // (the row loop stops at `plan.drawn`), so the last row never rides into
    // the note and the note never rides into the footnote block.
    if plan.note {
        let note = format!("+{} {ROWS_DROPPED}", order.len() - plan.drawn);
        label_node(ctx, &note);
        painter.text(
            Pos2::new(
                rect.min.x + ROW_PAD_X + BAR_W + 8.0,
                plan.content_bottom + ROW_PITCH / 2.0,
            ),
            Align2::LEFT_CENTER,
            &note,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    paint_footnotes(ui, rect, plan.footnotes_top, state);
}

/// QW4b: the pure row-budget split (the `disk_detail::body_split` precedent):
/// how many rows fit above the pinned footnotes, whether the drop-guard note
/// owns a row slot of its own, and where the footnote block anchors — so the
/// last row, the `+N MORE ROWS` note and the OWNERSHIP/GEO/CHURN footnotes
/// never collide at any panel height (the screenshot-0 note rode straight
/// into the last drawn row).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgerPlan {
    /// Top of the first row slot (`rect.min.y + CAP_H + COLS_H + 2`).
    pub rows_top: f32,
    /// Row slots drawn (the drop guard).
    pub drawn: usize,
    /// `true` when the `+N MORE ROWS` note owns the slot below the rows.
    pub note: bool,
    /// Top of the note slot — the bottom of the drawn row stack (equals
    /// [`LedgerPlan::footnotes_top`] when there is no note).
    pub content_bottom: f32,
    /// Anchor the footnote block trails from (first line centre =
    /// `footnotes_top + FOOT_LEAD`).
    pub footnotes_top: f32,
}

/// Pure ledger row budget for `rect` over `row_count` rows: rows stack down
/// from [`LedgerPlan::rows_top`]; when the rows overflow the band the note
/// claims the last whole slot (rows stop strictly above it), and the
/// footnote block anchors at or above the pinned bottom minus its own
/// height. Degenerate rects clamp instead of inverting.
pub fn ledger_plan(rect: Rect, row_count: usize) -> LedgerPlan {
    let rows_top = rect.min.y + CAP_H + COLS_H + 2.0;
    let pinned = rect.max.y - (FOOT_LEAD + 3.0 * FOOT_PITCH);
    let band = (pinned - rows_top).max(0.0);
    let fit = (band / ROW_PITCH).floor().max(0.0) as usize;
    if row_count <= fit {
        // Everything fits: no note; the footnote block trails the stack
        // (the PA5 GN-5 sparse-sample grammar).
        LedgerPlan {
            rows_top,
            drawn: row_count,
            note: false,
            content_bottom: rows_top + row_count as f32 * ROW_PITCH,
            footnotes_top: rows_top + row_count as f32 * ROW_PITCH,
        }
    } else if fit >= 1 {
        // Overflow: the note claims the last whole slot; rows stop above it.
        LedgerPlan {
            rows_top,
            drawn: fit - 1,
            note: true,
            content_bottom: rows_top + (fit as f32 - 1.0) * ROW_PITCH,
            footnotes_top: rows_top + fit as f32 * ROW_PITCH,
        }
    } else {
        // No slot fits at all: no rows, no note; the footnotes trail the
        // (empty) stack head.
        LedgerPlan {
            rows_top,
            drawn: 0,
            note: false,
            content_bottom: rows_top,
            footnotes_top: rows_top,
        }
    }
}

/// Caption strip: `ENDPOINT LEDGER · process-grouped [· filter: …]` left,
/// the `N of M rows` / `M rows · 1 Hz` meta right, over a hairline.
fn paint_caption(ui: &egui::Ui, rect: Rect, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.min.y + CAP_H / 2.0;
    label_node(ctx, LEDGER_CAP);
    painter.text(
        Pos2::new(rect.min.x + ROW_PAD_X, cy),
        Align2::LEFT_CENTER,
        LEDGER_CAP,
        theme::exo_bold(theme::TITLE_SIZE),
        theme::PRIMARY,
    );
    let cap_w = processes::measure(ctx, theme::exo_bold(theme::TITLE_SIZE), LEDGER_CAP);
    let mut x = rect.min.x + ROW_PAD_X + cap_w + 8.0;
    for tail in [Some(PROCESS_GROUPED.to_owned()), state.filters().describe()]
        .into_iter()
        .flatten()
    {
        label_node(ctx, &tail);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            &tail,
            theme::exo(theme::TAG_SIZE),
            theme::INK_SUB,
        );
        x += processes::measure(ctx, theme::exo(theme::TAG_SIZE), &tail) + 6.0;
    }
    let meta = state.ledger_meta();
    label_node(ctx, &meta);
    painter.text(
        Pos2::new(rect.max.x - ROW_PAD_X, cy),
        Align2::RIGHT_CENTER,
        &meta,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + CAP_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
}

/// One ledger row: status bar + PROC / PID / CC / REMOTE ADDR : PORT /
/// STATE with the dim-not-hide inks.
fn paint_row(ui: &egui::Ui, rect: Rect, state: &GlobalNetworkState, idx: usize, cy: f32) {
    let Some(entry) = state.rows().get(idx) else {
        return;
    };
    let ctx = ui.ctx();
    let painter = ui.painter();
    let xs = col_x(rect);
    let filtered_out = state.filters().is_active() && !state.filters().matches(entry);
    let dim_base = entry.row.state == ott_core::SocketState::TimeWait || entry.row.pid.is_none();
    let (proc_ink, cell_ink, state_ink, bar) = row_inks(filtered_out, dim_base);
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.min.x + ROW_PAD_X, cy - BAR_H / 2.0),
            Vec2::new(BAR_W, BAR_H),
        ),
        theme::RADIUS_SHARP,
        bar,
    );
    let proc_font = theme::exo_medium(theme::LABEL_SIZE);
    label_node(ctx, entry.proc_group());
    painter.text(
        Pos2::new(xs[0], cy),
        Align2::LEFT_CENTER,
        entry.proc_group(),
        proc_font,
        proc_ink,
    );
    let pid = entry
        .row
        .pid
        .map(|p| p.to_string())
        .unwrap_or_else(|| UNRESOLVED.to_owned());
    let cell_font = theme::exo(theme::TAG_SIZE);
    for (x, text) in [(xs[1], pid), (xs[2], entry.cc.clone())] {
        label_node(ctx, &text);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            &text,
            cell_font.clone(),
            cell_ink,
        );
    }
    let addr = match (entry.row.raddr, entry.row.rport) {
        (Some(ip), Some(port)) => format!("{ip}:{port}"),
        _ => format!("{}:{}", entry.row.laddr, entry.row.lport),
    };
    label_node(ctx, &addr);
    painter.text(
        Pos2::new(xs[3], cy),
        Align2::LEFT_CENTER,
        &addr,
        cell_font.clone(),
        state_ink,
    );
    let token = super::state_token(entry.row.state);
    label_node(ctx, token);
    painter.text(
        Pos2::new(xs[4], cy),
        Align2::RIGHT_CENTER,
        token,
        cell_font,
        state_ink,
    );
}

/// The ink ramp for one row: live white → base-dim (TIME_WAIT churn /
/// unresolved pid) → filtered-out dim (the dim-not-hide story).
fn row_inks(filtered_out: bool, dim_base: bool) -> (Color32, Color32, Color32, Color32) {
    if filtered_out {
        (
            theme::INK_DIM,
            theme::INK_DIM,
            theme::INK_DIM,
            theme::GUIDE_SECONDARY,
        )
    } else if dim_base {
        (
            theme::INK_SUB,
            theme::INK_SUB,
            theme::INK_SUB,
            theme::GUIDE_PRIMARY,
        )
    } else {
        (
            theme::INK_PRIMARY,
            theme::INK_SUB,
            theme::INK_PRIMARY,
            theme::PRIMARY,
        )
    }
}

/// The pinned footnotes: OWNERSHIP coverage, the geo lens line, the CHURN
/// caveat (r2 verbatim grammar, counts live over the sample).
fn paint_footnotes(ui: &egui::Ui, rect: Rect, rows_bottom: f32, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let resolved = state.rows().iter().filter(|r| r.row.pid.is_some()).count();
    let ownership = format!(
        "OWNERSHIP   {resolved}/{} rows resolved · pid — = another user / kernel (no elevation)",
        state.rows().len()
    );
    let geo = match state.geo() {
        ott_core::GeoStatus::Loaded { .. } => format!(
            "GEO   {} remote row unresolved (—) · LOCAL = RFC1918/broadcast, no DB lookup",
            state.geo_unresolved()
        ),
        _ => "GEO-OFFLINE · country column degrades to — · no DB loaded".to_owned(),
    };
    let churn = "CHURN   TIME_WAIT listed but excluded from hero EST count (60 s window)";
    for (i, line) in [ownership, geo, churn.to_owned()].into_iter().enumerate() {
        let cy = rows_bottom + FOOT_LEAD + i as f32 * FOOT_PITCH;
        label_node(ctx, &line);
        painter.text(
            Pos2::new(rect.min.x + ROW_PAD_X, cy),
            Align2::LEFT_CENTER,
            &line,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
}
