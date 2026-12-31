//! FU4 chrome bands: the header-band extras (meta next to the shell title +
//! the `[SUNBURST │ TREEMAP]` toggle aligned through P0.1 `header_slots`),
//! the unified top strip (the live scanned story while walking, the volume
//! story told once when the walk settles), the breadcrumb drill bar and the
//! framed reserved viz body (FU5 paints it).
//!
//! Geometry follows the `05_file_usage_r2` sheets: one 34px top strip, the
//! 26px breadcrumb band and a clean 6px gap before the two-column body (FUP2:
//! no full-width rule bridging the panels). While walking the strip tells the
//! live scanned story (DF9: `<bytes_seen> GB SCANNED` + the honest `∼<pct>%`
//! approximation off the statvfs denominator, clamped to 99 — never a fake
//! completion); terminal states settle into the volume's real statvfs story
//! (`used/total GB · bar · %`), shown exactly once.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::{Progress, ScanSummary};

use crate::{
    theme,
    widgets::{
        detail_shell::{
            chip_rect, header_slots, paint_annunciator_chip, segmented_toggle, ChipTone,
        },
        processes,
    },
};

use super::{
    comma, elapsed_s, gb1, label_node, partition, scan_hero, FileUsageState, ScanState, VizMode,
    TITLE,
};

/// Unified top strip height (hero + counters + chip).
pub const STATS_H: f32 = 34.0;
/// Clean vertical gap between the breadcrumb band and the two body panels
/// (FUP2: no full-width rule bridges them).
pub const BODY_GAP: f32 = 6.0;
/// Breadcrumb band height (segments + pop chip).
pub const BREAD_H: f32 = 26.0;
/// Panel caption strip height (viz + ledger headers).
pub const CAP_H: f32 = 24.0;
/// Gap between the two body columns.
pub const COL_GAP: f32 = 12.0;
/// Left (viz) column fraction of the body width (the r2 652/1092 split).
pub const LEFT_COL_FRAC: f32 = 0.604;
/// Header-band actions zone width reserved for the mode toggle + `MODE`
/// caption (P0.1 `header_slots` reservation).
pub const ACTIONS_W: f32 = 288.0;
/// The mode toggle rect (R05 grammar: 236×25 in the r2 title bar).
pub const TOGGLE_W: f32 = 236.0;
pub const TOGGLE_H: f32 = 25.0;
/// Breadcrumb pop-chip rect (the trailing pop-one-level chip).
pub const POP_W: f32 = 24.0;
pub const POP_H: f32 = 18.0;
/// Annunciator chip height (P0.1 grammar).
pub const CHIP_H: f32 = 18.0;
/// The breadcrumb right hint (r2 grammar; `BACKSPACE` pops — the shell
/// owns `Esc` = close, S1 grammar).
pub const BREAD_HINT: &str = "CLICK BLOCK OR ROW TO DRILL · BACKSPACE = UP";
/// Cancelled-state right note (E14 §3: partial results kept + labeled).
pub const CANCELLED_NOTE: &str = "PARTIAL RESULTS KEPT · REOPEN TO RESCAN";
/// The indeterminate sweep marker (never a percentage — E14 §3): a white
/// block head sweeping a 1px-framed channel (PA5 FU-2: the bare grey dash on
/// a hairline read as a slider thumb, not progress).
pub const SWEEP_W: f32 = 80.0;
pub const SWEEP_H: f32 = 8.0;
pub const SWEEP_BLOCK_W: f32 = 12.0;
pub const SWEEP_BLOCK_H: f32 = 4.0;
/// Sweep period in seconds (one left-to-right pass).
pub const SWEEP_PERIOD: f64 = 1.6;

/// Scanning counters: live `DIRS · FILES` over the walk so far (the hero
/// carries the bytes seen; the percentage story is the hero's alone — DF9).
pub fn scanning_counters(progress: Option<Progress>) -> String {
    let p = progress.unwrap_or(Progress {
        dirs_done: 0,
        files_done: 0,
        bytes_seen: 0,
        dirs_per_sec: 0,
    });
    format!(
        "{} DIRS · {} FILES",
        comma(p.dirs_done),
        comma(p.files_done)
    )
}

/// Completed-state counters: the r2 `61,433 DIRS · 1,284,902 FILES · 2.4 S
/// SCAN` grammar straight off the terminal summary.
pub fn completed_counters(summary: &ScanSummary) -> String {
    format!(
        "{} DIRS · {} FILES · {} SCAN",
        comma(summary.total_dirs),
        comma(summary.total_files),
        elapsed_s(summary.elapsed)
    )
}

/// The top-strip annunciator: label + tone + LED per scan phase — `None`
/// for [`ScanState::Completed`] (FUP2: the healthy terminal state needs no
/// pill; the strip's used/total readout already tells the story). Chips fire
/// only for `Scanning` / `Cancelled` / `Partial` / `Failed`. Red never fires
/// in this feature — [`ChipTone::Critical`] stays reserved for the ≥90% /
/// firing / low-battery stories of other surfaces.
pub fn stats_chip(state: &FileUsageState) -> Option<(String, ChipTone, bool)> {
    match state.state() {
        ScanState::Scanning => Some(("SCANNING".to_owned(), ChipTone::Live, true)),
        ScanState::Completed => None,
        ScanState::Cancelled => Some(("CANCELLED".to_owned(), ChipTone::Quiet, true)),
        ScanState::Partial => Some(("PARTIAL — NODE CAP".to_owned(), ChipTone::Quiet, false)),
        ScanState::Failed(reason) => Some((format!("ERROR · {reason}"), ChipTone::Quiet, false)),
    }
}

/// The header-band meta line (`/ ~ · 512 GB VOLUME`; a missing volume
/// degrades to `/ ~`, never to `None GB`).
pub fn header_meta(state: &FileUsageState) -> String {
    match state.volume() {
        Some(v) => format!("/ {} · {} VOLUME", state.root_label(), v),
        None => format!("/ {}", state.root_label()),
    }
}

/// Header-band extras: the meta line beside the shell title and the
/// `[SUNBURST │ TREEMAP]` toggle in the reserved actions slot. The shell
/// owns title/✕/`Esc`; this band adds only the v3 chrome aligned through
/// P0.1 `header_slots`.
pub fn paint_header_band(ui: &mut egui::Ui, content: Rect, state: &mut FileUsageState) {
    let band = crate::widgets::detail_shell::header_band_above(content);
    let slots = header_slots(band, ACTIONS_W);
    let ctx = ui.ctx();
    // Meta line right of the shell title: the shell paints the bold title
    // at the panel's PAD inset, which is exactly the content rect's left
    // edge — so the meta anchors off `content.min.x` + the measured title.
    let title_font = theme::exo_bold(theme::TITLE_SIZE);
    let title_w = processes::measure(ctx, title_font.clone(), TITLE);
    let meta = header_meta(state);
    label_node(ctx, &meta);
    ui.painter().text(
        Pos2::new(content.min.x + title_w + 12.0, slots.cy),
        Align2::LEFT_CENTER,
        &meta,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    // `MODE` caption + the segmented toggle, right-anchored in the actions
    // slot (the r2 title-bar grammar; the active cell inverts to white).
    let toggle = Rect::from_min_size(
        Pos2::new(slots.actions.max.x - TOGGLE_W, slots.cy - TOGGLE_H / 2.0),
        Vec2::new(TOGGLE_W, TOGGLE_H),
    );
    label_node(ctx, "MODE");
    ui.painter().text(
        Pos2::new(toggle.min.x - 8.0, slots.cy),
        Align2::RIGHT_CENTER,
        "MODE",
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    let resp = segmented_toggle(ui, toggle, &VizMode::OPTIONS, state.mode().index());
    state.select_mode(resp.clicked);
}

/// The unified top strip (FUP2 + DF9): while scanning, the live scanned
/// story — [`scan_hero::paint_scanning_hero`]'s `<bytes_seen> GB SCANNED`
/// hero + the honest `∼<pct>%` bar when the statvfs denominator is known;
/// the terminal states tell the volume story once — the partition's
/// `used/total GB · bar · %` via [`partition::paint_inline`] when the stats
/// are known, else the summary hero — with the `DIRS · FILES` counters right
/// beside it, the state chip (abnormal states only) and the scanning right
/// zone (sweep + `CANCEL`, or the cancelled note). Returns the strip's
/// bottom y (the breadcrumb band starts there).
pub fn paint_stats(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) -> f32 {
    let ctx = ui.ctx();
    let top = rect.min.y;
    let cy = top + STATS_H / 2.0 - 1.0;
    let scanning = matches!(state.state(), ScanState::Scanning);
    // Hero zone (DF9): while scanning, the strip tells the live scanned
    // story — the `<bytes_seen> GB SCANNED` run + the honest `∼<pct>%`
    // completion bar when the statvfs denominator is known; the terminal
    // states settle into the partition's volume readout when known, else
    // the summary hero fallback.
    let mut x = if scanning {
        scan_hero::paint_scanning_hero(ctx, ui.painter(), rect.min.x, cy, state)
    } else {
        match partition::paint_inline(ctx, ui.painter(), rect.min.x, cy, state) {
            Some(after) => after,
            None => {
                let hero = format!(
                    "{} GB",
                    gb1(state.summary().map(|s| s.total_bytes).unwrap_or(0))
                );
                label_node(ctx, &hero);
                let hero_font = theme::exo_bold(theme::TITLE_SIZE);
                ui.painter().text(
                    Pos2::new(rect.min.x, cy),
                    Align2::LEFT_CENTER,
                    &hero,
                    hero_font.clone(),
                    theme::PRIMARY,
                );
                rect.min.x + processes::measure(ctx, hero_font, &hero) + partition::PART_GAP
            }
        }
    };
    // Counters right beside the hero (live `DIRS · FILES` / terminal + scan).
    let counters = if scanning {
        scanning_counters(state.progress())
    } else {
        state
            .summary()
            .map(completed_counters)
            .unwrap_or_else(|| "—".to_owned())
    };
    let counters_font = theme::exo(theme::TAG_SIZE);
    label_node(ctx, &counters);
    ui.painter().text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        &counters,
        counters_font.clone(),
        theme::INK_SUB,
    );
    x += processes::measure(ctx, counters_font, &counters) + 14.0;
    // State chip after the counters — abnormal states only (Completed is
    // chip-free: the strip's used/total readout is the healthy story).
    if let Some((chip_label, tone, led)) = stats_chip(state) {
        let chip = chip_rect(ctx, Pos2::new(x, cy - CHIP_H / 2.0), &chip_label, led);
        paint_annunciator_chip(ui.painter(), chip, &chip_label, tone, led);
        label_node(ctx, &chip_label);
    }
    // Right zone: scanning sweep + CANCEL, or the cancelled-state note.
    if scanning {
        paint_scanning_right(ui, rect, cy, state);
    } else if matches!(state.state(), ScanState::Cancelled) {
        right_note(ui, rect, cy, CANCELLED_NOTE);
    }
    top + STATS_H
}

/// Right-aligned dim micro note at the stats band centerline.
fn right_note(ui: &mut egui::Ui, rect: Rect, cy: f32, note: &str) {
    label_node(ui.ctx(), note);
    ui.painter().text(
        Pos2::new(rect.max.x, cy),
        Align2::RIGHT_CENTER,
        note,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// Scanning right zone: the indeterminate sweep marker (a white block head
/// looping a framed channel — no percentage implied) + the `CANCEL` chip
/// (E14 §3: cancel stays visible throughout the walk; the job handle lands
/// with FU6). PA5 FU-2: the chip carries the live tone mid-scan — a dim
/// `Quiet` frame read as a disabled control during an active walk.
fn paint_scanning_right(ui: &mut egui::Ui, rect: Rect, cy: f32, state: &mut FileUsageState) {
    let cancel_w = chip_rect(ui.ctx(), Pos2::ZERO, "CANCEL", false).width();
    let cancel = chip_rect(
        ui.ctx(),
        Pos2::new(rect.max.x - cancel_w, cy - CHIP_H / 2.0),
        "CANCEL",
        false,
    );
    let track = Rect::from_min_size(
        Pos2::new(cancel.min.x - 12.0 - SWEEP_W, cy - SWEEP_H / 2.0),
        Vec2::new(SWEEP_W, SWEEP_H),
    );
    let phase = ((ui.ctx().input(|i| i.time) % SWEEP_PERIOD) / SWEEP_PERIOD) as f32;
    let block = Rect::from_min_size(
        Pos2::new(
            track.min.x + phase * (SWEEP_W - SWEEP_BLOCK_W),
            cy - SWEEP_BLOCK_H / 2.0,
        ),
        Vec2::new(SWEEP_BLOCK_W, SWEEP_BLOCK_H),
    );
    {
        let painter = ui.painter();
        painter.rect_stroke(
            track,
            theme::RADIUS_SHARP,
            Stroke::new(1.0, theme::GUIDE_PRIMARY),
            StrokeKind::Middle,
        );
        painter.rect_filled(block, theme::RADIUS_SHARP, theme::PRIMARY);
    }
    let resp = ui
        .allocate_rect(cancel, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let ctx = ui.ctx();
    paint_annunciator_chip(ui.painter(), resp.rect, "CANCEL", ChipTone::Live, false);
    label_node(ctx, "CANCEL");
    if resp.clicked() {
        // One-shot request flag for the app layer (FU6 consumes it against
        // the scan job's AtomicBool); the widget itself spawns nothing.
        state.request_cancel();
    }
}

/// The breadcrumb drill bar: clickable `/ › name › …` segments (jump-to-
/// ancestor), the pop chip, `Backspace` = pop, and the drill hint right.
/// Overflow collapses middle segments to `…` (E14 §4). Returns the body top
/// — a clean [`BODY_GAP`] below the band (FUP2: no full-width rule bridges
/// the gap between the two framed panels).
pub fn paint_breadcrumb(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) -> f32 {
    if ui.input(|i| i.key_pressed(egui::Key::Backspace)) && state.can_pop() {
        state.pop();
    }
    let cy = rect.min.y + BREAD_H / 2.0;
    let font = theme::exo(theme::TAG_SIZE);
    // Segments: root label + one entry per drill level.
    let mut segs: Vec<(usize, String)> = vec![(0, state.root_label().to_owned())];
    for (depth, &idx) in state.drill().iter().enumerate() {
        if let Some(node) = state.node(idx) {
            segs.push((depth + 1, node.name.clone()));
        }
    }
    let hint_w = processes::measure(ui.ctx(), theme::exo(theme::MICRO_SIZE), BREAD_HINT);
    let avail = rect.width() - POP_W - 12.0 - hint_w - 16.0;
    let gap = 8.0;
    let seg_w: f32 = segs
        .iter()
        .map(|(_, s)| processes::measure(ui.ctx(), font.clone(), s))
        .sum::<f32>()
        + gap * 2.0 * (segs.len().saturating_sub(1)) as f32;
    // Overflow: keep the root + the last two levels behind a `…` marker.
    let view: Vec<(usize, String)> = if seg_w > avail && segs.len() > 3 {
        let n = segs.len();
        vec![
            segs[0].clone(),
            (usize::MAX, "…".to_owned()),
            segs[n - 2].clone(),
            segs[n - 1].clone(),
        ]
    } else {
        segs.clone()
    };
    let mut x = paint_segments(
        ui,
        &view,
        state,
        SegRun {
            x0: rect.min.x,
            cy,
            font: &font,
            gap,
        },
    );
    if state.drill().is_empty() {
        label_node(ui.ctx(), "ROOT");
        ui.painter().text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            "ROOT",
            font.clone(),
            theme::PRIMARY,
        );
        // Advance past the tag so the pop chip never overlaps it.
        x += processes::measure(ui.ctx(), font, "ROOT") + 10.0;
    }
    paint_pop_chip(ui, Pos2::new(x, cy - POP_H / 2.0), state);
    label_node(ui.ctx(), BREAD_HINT);
    ui.painter().text(
        Pos2::new(rect.max.x, cy),
        Align2::RIGHT_CENTER,
        BREAD_HINT,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    // FUP2: no full-width rule here — a clean 6px gap separates the band
    // from the two framed body panels (the old hline read as a bridge
    // connecting the left & right panels at the top).
    rect.max.y + BODY_GAP
}

/// One breadcrumb segment run's layout (bundled to keep the painter under
/// the workspace `too_many_arguments` lint).
struct SegRun<'a> {
    /// Left edge of the first segment.
    x0: f32,
    /// Shared centerline.
    cy: f32,
    /// Segment font.
    font: &'a egui::FontId,
    /// Inter-segment gap.
    gap: f32,
}

/// Paints one breadcrumb segment run: `›`-joined clickable labels (jump-to-
/// ancestor; the `…` overflow marker is inert) from `x0`, returning the x
/// after the last segment. Every ctx/painter borrow is a temporary — the
/// segment click widgets allocate mutably mid-loop (house idiom).
fn paint_segments(
    ui: &mut egui::Ui,
    view: &[(usize, String)],
    state: &mut FileUsageState,
    run: SegRun<'_>,
) -> f32 {
    let SegRun { x0, cy, font, gap } = run;
    let mut x = x0;
    for (i, (depth, label)) in view.iter().enumerate() {
        if i > 0 {
            label_node(ui.ctx(), "›");
            ui.painter().text(
                Pos2::new(x, cy),
                Align2::LEFT_CENTER,
                "›",
                font.clone(),
                theme::INK_DIM,
            );
            x += processes::measure(ui.ctx(), font.clone(), "›") + gap;
        }
        let w = processes::measure(ui.ctx(), font.clone(), label);
        let last = i + 1 == view.len();
        let ink = if last { theme::PRIMARY } else { theme::INK_SUB };
        let cell = Rect::from_min_size(Pos2::new(x, cy - 9.0), Vec2::new(w, 18.0));
        if *depth != usize::MAX {
            let resp = ui
                .allocate_rect(cell, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                state.jump(*depth);
            }
        }
        label_node(ui.ctx(), label);
        ui.painter().text(
            cell.center(),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            ink,
        );
        x += w + gap;
    }
    x
}

/// The trailing pop chip: a sharp framed box with a left-arrow vector (Exo
/// lacks glyph arrows); dim + inert at the root.
fn paint_pop_chip(ui: &mut egui::Ui, top_left: Pos2, state: &mut FileUsageState) {
    let rect = Rect::from_min_size(top_left, Vec2::new(POP_W, POP_H));
    let can = state.can_pop();
    let resp = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let ink = if can { theme::INK_SUB } else { theme::INK_DIM };
    painter.rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, ink),
        StrokeKind::Middle,
    );
    let c = rect.center();
    let stroke = Stroke::new(1.0, ink);
    painter.line_segment(
        [Pos2::new(c.x + 5.0, c.y), Pos2::new(c.x - 4.0, c.y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x - 1.0, c.y - 3.0)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x - 1.0, c.y + 3.0)],
        stroke,
    );
    if resp.clicked() && can {
        state.pop();
    }
}

/// The framed reserved viz body: a 1px sharp frame and nothing else (FU2:
/// the redundant mode caption strip is gone — the `[SUNBURST │ TREEMAP]`
/// toggle is the sole mode label). FU5 paints the viz into the full frame.
pub fn paint_viz_frame(ui: &mut egui::Ui, rect: Rect) {
    ui.painter().rect_stroke(
        rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::SECONDARY),
        StrokeKind::Middle,
    );
}
