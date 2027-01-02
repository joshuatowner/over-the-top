//! GN3 endpoint ledger panel: the framed process-grouped table (PROC /
//! PID / CC / REMOTE ADDR : PORT / STATE) over the r2 grammar, with the
//! dim-not-hide filter inks and the scrollable row viewport (U1: the
//! `+N MORE ROWS` drop guard retired — every row is a wheel away). Q4:
//! the `OWNERSHIP` / `GEO` / `CHURN` footnote block is retired — the
//! panel ends cleanly at the rows.
//!
//! Dim semantics (r2 renders): TIME_WAIT and unresolved-pid rows are
//! base-dim (`#9A9A9A` ink, `#4D4D4D` bar); when any filter is active the
//! non-matching rows dim a further step (`#5C5C5C`) — never hidden.

use eframe::egui::{self, Align2, Color32, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::SocketRow;

use crate::{theme, widgets::processes};

use super::{label_node, GlobalNetworkState, LOCAL, UNRESOLVED};

// UN5 line-budget split (the `tokens.rs` precedent): the ledger vocabulary
// moved here out of `mod.rs` verbatim — re-exported from there so every
// call site stays put.

/// One ledger row: the GN1 socket row + its resolved geo label (T6b) —
/// the r2 CC token (`US`, [`LOCAL`](super::LOCAL) or [`UNRESOLVED`]) plus
/// the City DB's city + coordinates when present (a Country DB, a miss or
/// the LOCAL short-circuit fill `city`/`lat`/`lon` with `None` — the
/// centroid-fallback grammar).
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerRow {
    /// The underlying socket-table row.
    pub row: SocketRow,
    /// Resolved country label for the remote endpoint (`None` remote →
    /// [`UNRESOLVED`]; LOCAL short-circuit → [`LOCAL`](super::LOCAL); DB
    /// miss → [`UNRESOLVED`]).
    pub cc: String,
    /// City name (English), City DBs only.
    pub city: Option<String>,
    /// Approximate latitude (City DBs only) — the map lenses plot it
    /// directly; `None` falls back to the country centroid.
    pub lat: Option<f32>,
    /// Approximate longitude (City DBs only).
    pub lon: Option<f32>,
}

impl LedgerRow {
    /// The process-group name (the r2 PROC column / pill vocabulary).
    pub fn proc_group(&self) -> &str {
        self.row.proc_name.as_deref().unwrap_or(UNRESOLVED)
    }

    /// N3: true when the row's endpoint is LOCAL — the geo LOCAL
    /// short-circuit (RFC1918/broadcast) or no remote endpoint at all (the
    /// listener / unconnected-UDP rows). LOCAL rows and LOCAL-only groups
    /// sort to the bottom of the ledger.
    pub fn is_local(&self) -> bool {
        self.cc == LOCAL || self.row.raddr.is_none()
    }

    /// The city-qualified place label (`Mountain View, US`) when the City
    /// DB resolved one (T6b); `None` on a Country DB / miss / LOCAL row —
    /// the ledger cell then carries the bare cc token.
    pub fn place(&self) -> Option<String> {
        let city = self.city.as_deref().filter(|c| !c.is_empty())?;
        Some(format!("{city}, {}", self.cc))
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
/// Breathing room between a widened city cell's text and the REMOTE column.
pub const CC_CELL_PAD: f32 = 12.0;
/// The REMOTE column's readable floor (px): a comfortable IPv4 `ip:port`
/// run — the city column never squeezes it below this.
pub const REMOTE_FLOOR_W: f32 = 150.0;
/// The STATE column's floor (px): the right-aligned `T-WAIT` token + margin.
pub const STATE_FLOOR_W: f32 = 44.0;
/// Below this panel width the table degrades to a note.
pub const MIN_W: f32 = 360.0;
/// Ledger caption (r2 verbatim).
pub const LEDGER_CAP: &str = "ENDPOINT LEDGER";
/// Caption subtitle (r2 verbatim).
pub const PROCESS_GROUPED: &str = "· process-grouped";
/// The scroll viewport's stable id salt (the sysinfo-ledger precedent:
/// `Id::unique` hashes deterministically, so the scroll offset survives
/// the 1 Hz sample swap).
pub const ROWS_SCROLL_ID: &str = "gn_ledger_rows";
/// Narrow-viewport degrade note.
pub const TOO_NARROW: &str = "LEDGER TOO NARROW — WIDEN VIEWPORT";

/// Column x positions from the panel left (shared by header + rows); the
/// CC column carries `cc_w` (T6b: [`COL_CC`] for the bare cc token, the
/// widened city width when [`cc_column`] accepts the cities).
fn col_x(rect: Rect, cc_w: f32) -> [f32; 5] {
    let bar = rect.min.x + ROW_PAD_X;
    [
        bar + BAR_W + 8.0,                             // PROC
        bar + BAR_W + 8.0 + COL_PROC,                  // PID
        bar + BAR_W + 8.0 + COL_PROC + COL_PID,        // CC / CITY
        bar + BAR_W + 8.0 + COL_PROC + COL_PID + cc_w, // REMOTE
        rect.max.x - ROW_PAD_X,                        // STATE (right edge)
    ]
}

/// T6b: the ledger's CC-cell grammar over one sample — `Some(width)` when
/// every resolved city fits a widened CC column (the rows then paint their
/// `city, cc` place under a `CITY` header), `None` when no city resolved or
/// the panel is too narrow to carry the widest one without squeezing the
/// REMOTE / STATE floors (the bare cc token at [`COL_CC`] — the Country-DB
/// grammar, all-or-nothing so a cell can never overlap its neighbour).
pub fn cc_column(ctx: &egui::Context, rect: Rect, rows: &[LedgerRow]) -> Option<f32> {
    let font = theme::exo(theme::TAG_SIZE);
    let widest = rows
        .iter()
        .filter_map(LedgerRow::place)
        .map(|place| processes::measure(ctx, font.clone(), &place))
        .fold(0.0, f32::max);
    if widest <= 0.0 {
        return None;
    }
    let want = widest + CC_CELL_PAD;
    let head = ROW_PAD_X + BAR_W + 8.0 + COL_PROC + COL_PID;
    let room = rect.max.x - ROW_PAD_X - STATE_FLOOR_W - REMOTE_FLOOR_W - head;
    (want <= room).then_some(want)
}

/// The whole ledger column: framed panel, caption strip, column headers
/// and grouped rows (drop-guarded; Q4: the pinned footnotes are retired —
/// the panel ends cleanly at the rows). NC9: the row-hover pass writes
/// [`GlobalNetworkState::set_ledger_hover`] every frame (the lenses
/// resolve it to the arc + marker highlight).
pub fn paint_ledger(ui: &egui::Ui, rect: Rect, state: &mut GlobalNetworkState) {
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
    // T6b: the CC cell carries the cities when the panel can (the widened
    // `CITY` column), else the bare cc token (the Country-DB grammar).
    let cc_w = cc_column(ctx, rect, state.rows()).unwrap_or(COL_CC);
    let xs = col_x(rect, cc_w);
    let cc_head = if cc_w > COL_CC { "CITY" } else { "CC" };
    let cols_cy = rect.min.y + CAP_H + COLS_H / 2.0;
    for (i, head) in ["PROC", "PID", cc_head, "REMOTE ADDR : PORT", "STATE"]
        .iter()
        .enumerate()
    {
        label_node(ctx, head);
        // The STATE head rides right-aligned; the rest left-align on the grid.
        let align = [Align2::LEFT_CENTER, Align2::RIGHT_CENTER][usize::from(i == 4)];
        painter.text(
            Pos2::new(xs[i], cols_cy),
            align,
            *head,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + CAP_H + COLS_H,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    let order: Vec<usize> = state.groups().into_iter().flat_map(|g| g.rows).collect();
    // U1: the rows live in a real vertical scroll viewport — the column
    // header above stays pinned and every row is reachable by scrolling
    // (the `+N MORE ROWS` drop guard is retired: overflow is scroll, never
    // a truncation note; Q4: the viewport runs to the panel bottom — the
    // footnote block below is retired). The theme's floating scrollbar
    // rides the monochrome `fg_stroke` (white on hover) — the
    // processes-list precedent.
    let vp = ledger_viewport(rect, order.len());
    let mut body_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::unique(ROWS_SCROLL_ID),
        // F4a: inherit the host's layer — a bare `Ui::new` drops to
        // `LayerId::background()`, under the modal's active layer.
        egui::UiBuilder::new()
            .layer_id(ui.layer_id())
            .max_rect(vp.viewport),
    );
    // Zero the layout spacing so the scroll viewport starts exactly at the
    // body edges (the sysinfo-ledger / disk-list pattern).
    let prev_spacing = body_ui.spacing().item_spacing;
    body_ui.spacing_mut().item_spacing = Vec2::ZERO;
    // NC9: the hovered row — the per-row bands below write it (off-row clears).
    let mut hovered: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt(ROWS_SCROLL_ID)
        .content_margin(Margin::ZERO)
        .show(&mut body_ui, |ui| {
            let origin = ui.max_rect().min;
            // One allocation reserves the full row extent — painter-only
            // text never advances the cursor, so without it the viewport
            // would size to zero and never scroll (the sysinfo T25 anchor
            // contract: the rects anchor at the scroll content origin).
            // F4a: the spacer rides `Sense::empty()` — it reserves the
            // extent without competing with the per-row hover bands.
            ui.allocate_rect(
                Rect::from_min_size(origin, Vec2::new(vp.viewport.width(), vp.content_height)),
                Sense::empty(),
            );
            for (drawn, idx) in order.iter().enumerate() {
                let cy = origin.y + drawn as f32 * ROW_PITCH + ROW_PITCH / 2.0;
                // NC9: the row's hover band — the pointer riding it writes
                // `ledger_hover` (the lenses read it the same frame).
                let band = Rect::from_min_size(
                    Pos2::new(origin.x, cy - ROW_PITCH / 2.0),
                    Vec2::new(vp.viewport.width(), ROW_PITCH),
                );
                if ui.allocate_rect(band, Sense::hover()).hovered() {
                    hovered = Some(*idx);
                }
                paint_row(ui, rect, state, *idx, cy, cc_w, hovered == Some(*idx));
            }
        });
    state.set_ledger_hover(hovered);
    body_ui.spacing_mut().item_spacing = prev_spacing;
}

/// U1: the pure scroll-viewport split (the `ledger_plan` successor): the
/// rows viewport under the pinned column header and the full row-stack
/// extent it scrolls over. When the rows fit, the viewport hugs the stack
/// (the PA5 GN-5 sparse-sample grammar); when they overflow, the viewport
/// runs to the panel bottom and every row stays reachable by scrolling —
/// the `+N MORE ROWS` drop guard and the Q4-retired footnote block are
/// both gone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgerViewport {
    /// The scroll viewport (rows clip here; the header sits above, the
    /// panel frame closes below).
    pub viewport: Rect,
    /// Full row-stack extent (`row_count * ROW_PITCH`) — the scroll
    /// content the viewport carries.
    pub content_height: f32,
}

/// Pure ledger scroll budget for `rect` over `row_count` rows: the viewport
/// spans from the row-stack head down to the stack tail when the rows fit,
/// or to the panel bottom inset when they overflow (Q4: the footnote block
/// is retired — the rows run to the frame). Degenerate rects clamp instead
/// of inverting.
pub fn ledger_viewport(rect: Rect, row_count: usize) -> LedgerViewport {
    let rows_top = rect.min.y + CAP_H + COLS_H + 2.0;
    let bottom_edge = rect.max.y - 2.0;
    let content_height = row_count as f32 * ROW_PITCH;
    let bottom = (rows_top + content_height).min(bottom_edge).max(rows_top);
    LedgerViewport {
        viewport: Rect::from_min_max(
            Pos2::new(rect.min.x, rows_top),
            Pos2::new(rect.max.x, bottom),
        ),
        content_height,
    }
}

/// Caption strip: `ENDPOINT LEDGER · process-grouped [· filter: …]` left,
/// the `N of M rows` / `M rows · 1 Hz` meta right, over a hairline. N3:
/// the caption rides the crisp 11px-medium quiet scale (matching the
/// `LENS · 2D EQUIRECTANGULAR` grammar) instead of the oversized 14px
/// bold title.
fn paint_caption(ui: &egui::Ui, rect: Rect, state: &GlobalNetworkState) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let cy = rect.min.y + CAP_H / 2.0;
    let cap_font = theme::exo_medium(theme::TAG_SIZE);
    label_node(ctx, LEDGER_CAP);
    painter.text(
        Pos2::new(rect.min.x + ROW_PAD_X, cy),
        Align2::LEFT_CENTER,
        LEDGER_CAP,
        cap_font.clone(),
        theme::INK_PRIMARY,
    );
    let cap_w = processes::measure(ctx, cap_font, LEDGER_CAP);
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
/// STATE with the dim-not-hide inks. T6b: `cc_w` above [`COL_CC`] swaps the
/// CC cell to the row's `city, cc` place (the widened-column grammar);
/// rows without a city keep their bare token.
///
/// NC8: every cell strict-fits its column span via
/// [`processes::truncate`](crate::widgets::processes::truncate) — a long
/// process name, pid, place or address ellipsizes inside its own column
/// and never bleeds into its neighbour. The REMOTE cell's bound is the
/// drawn STATE token's left edge (the STATE cell itself fits
/// [`STATE_FLOOR_W`], its documented column).
///
/// F4a: `is_hovered` paints the row's band with the quiet `#2E2E2E` lift
/// fill behind the ink — the hover grammar the pointer rides, never a
/// color accent.
#[allow(clippy::too_many_arguments)] // the `world::place_cc_label` precedent
fn paint_row(
    ui: &egui::Ui,
    rect: Rect,
    state: &GlobalNetworkState,
    idx: usize,
    cy: f32,
    cc_w: f32,
    is_hovered: bool,
) {
    let Some(entry) = state.rows().get(idx) else {
        return;
    };
    let ctx = ui.ctx();
    let painter = ui.painter();
    // F4a: the hovered band lifts under the ink (the quiet hover grammar).
    if is_hovered {
        paint_hover_lift(painter, rect, cy);
    }
    let xs = col_x(rect, cc_w);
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
    let proc_cell = processes::truncate(ctx, &proc_font, entry.proc_group(), COL_PROC);
    label_node(ctx, &proc_cell);
    painter.text(
        Pos2::new(xs[0], cy),
        Align2::LEFT_CENTER,
        &proc_cell,
        proc_font,
        proc_ink,
    );
    let pid = entry
        .row
        .pid
        .map(|p| p.to_string())
        .unwrap_or_else(|| UNRESOLVED.to_owned());
    let cc_src = if cc_w > COL_CC {
        entry.place().unwrap_or_else(|| entry.cc.clone())
    } else {
        entry.cc.clone()
    };
    let cell_font = theme::exo(theme::TAG_SIZE);
    let pid_cell = processes::truncate(ctx, &cell_font, &pid, COL_PID);
    let cc_cell = processes::truncate(ctx, &cell_font, &cc_src, cc_w);
    for (x, text) in [(xs[1], pid_cell), (xs[2], cc_cell)] {
        label_node(ctx, &text);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            &text,
            cell_font.clone(),
            cell_ink,
        );
    }
    // NC8: the STATE cell first — the drawn token's width is the REMOTE
    // cell's hard right bound, so the address never crosses into it.
    let token = super::state_token(entry.row.state);
    let state_cell = processes::truncate(ctx, &cell_font, token, STATE_FLOOR_W);
    let state_w = processes::measure(ctx, cell_font.clone(), &state_cell);
    let addr = match (entry.row.raddr, entry.row.rport) {
        (Some(ip), Some(port)) => format!("{ip}:{port}"),
        _ => format!("{}:{}", entry.row.laddr, entry.row.lport),
    };
    let addr_cell = processes::truncate(ctx, &cell_font, &addr, (xs[4] - state_w - xs[3]).max(0.0));
    label_node(ctx, &addr_cell);
    painter.text(
        Pos2::new(xs[3], cy),
        Align2::LEFT_CENTER,
        &addr_cell,
        cell_font.clone(),
        state_ink,
    );
    label_node(ctx, &state_cell);
    painter.text(
        Pos2::new(xs[4], cy),
        Align2::RIGHT_CENTER,
        &state_cell,
        cell_font,
        state_ink,
    );
}

/// F4a: the hovered row's band lifts one quiet step above the `#242424`
/// base (`#2E2E2E`) — painted before the row's ink so the text stays
/// crisp on top; never a color accent (the monochrome HUD grammar).
fn paint_hover_lift(painter: &egui::Painter, rect: Rect, cy: f32) {
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.min.x, cy - ROW_PITCH / 2.0),
            Vec2::new(rect.width(), ROW_PITCH),
        ),
        0.0,
        Color32::from_rgb(0x2E, 0x2E, 0x2E),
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
