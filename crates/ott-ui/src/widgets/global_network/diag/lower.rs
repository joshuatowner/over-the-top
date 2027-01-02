//! UN5 / v01311 N1 → v01311 T1 (Diag Option C): the compact lower split —
//! `LINK & ROUTE` (left 42%) beside `PATH TO <target> · <N> HOPS` (right
//! 58%) — ANCHORED AT THE BODY FLOOR: the band seats directly above the
//! bottom bar ([`super::bottom_bar`]), separated from the upper canvas by
//! a subtle inset 1px `#383838` hairline at [`LOWER_H`] + [`LOWER_GAP`]
//! above it. The roomy [`ROW_PITCH`] rhythm + the 12px top/bottom
//! breathings keep the band natural and architectural — never stretched
//! to fill the body, never squeezed (a body too short degrades the band
//! away; the centred topology wins).
//!
//! - **LINK & ROUTE:** borderless quiet key/value rows over real
//!   [`DiagData`] fields only — INTERFACE / LOCAL IP / GATEWAY /
//!   RESOLVERS / IPv6 — each degrading to its honest dim state.
//! - **PATH HOPS:** the compact borderless hop ladder over
//!   [`TraceReport::Ran`] — hop #, IP address, the thin 2px white-on-dim
//!   relative latency bar and right-aligned ms; silent hops read `*
//!   NO REPLY` in dim `#5C5C5C`; an unrun/unsupported trace keeps its
//!   honest dim state (`NOT RUN` / `UNAVAILABLE`).
//!
//! Monochrome discipline: `#c40606` never fires here (the trace lanes'
//! red lives on the chain / fork); the split is pure
//! `#FFFFFF / #9A9A9A / #5C5C5C / #4D4D4D` + the `#383838` hairline.

use std::time::Duration;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke};
use ott_core::net_diag::{HopOutcome, TraceHop, TraceReport};

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

use super::chain;
use super::diag_data::{path_header, path_state_token, resolvers_token, DiagData, Tone};

/// The roomy row pitch (the crisp 26px rhythm — up from the cramped 22px).
pub const ROW_PITCH: f32 = 26.0;
/// Left column fraction (`LINK & ROUTE` 42% / `PATH HOPS` 58%).
pub const LEFT_FRAC: f32 = 0.42;
/// Column gap around the vertical hairline.
pub const COL_GAP: f32 = 16.0;
/// Side inset of the horizontal hairline + the column text.
pub const PAD_X: f32 = 12.0;
/// The band's top/bottom breathing room inside the lower split (12px).
pub const LOWER_PAD: f32 = 12.0;
/// Micro-header band: the header row's centre sits half-way in.
pub const HEADER_CY: f32 = 8.0;
/// First row centre below the column top — the clean 23px header-to-first
/// gap ([`HEADER_CY`] in, [`ROW_PITCH`] rhythm out).
pub const FIRST_ROW_DY: f32 = 31.0;
/// The lower band's natural height: the 12px top breathing + the header /
/// first-row lead + the 5-row ladder (the taller `LINK & ROUTE` column —
/// 4 pitches after the first row + the half-pitch tail) + the 12px bottom
/// breathing. The body-floor anchor reserves exactly this much.
pub const LOWER_H: f32 = LOWER_PAD + FIRST_ROW_DY + 4.0 * ROW_PITCH + ROW_PITCH / 2.0 + LOWER_PAD;
/// The moat between the lower band's floor and the bottom bar (14px) —
/// the split seats directly above `RE-TEST` / `LAST RUN` without touching.
pub const LOWER_GAP: f32 = 14.0;
/// Key column width (LINK & ROUTE key/value rows).
pub const KEY_W: f32 = 84.0;
/// Hop-ladder columns: number · address · bar zone · ms.
pub const HOP_NUM_W: f32 = 20.0;
pub const ADDR_W: f32 = 126.0;
pub const BAR_GAP: f32 = 10.0;
pub const MS_W: f32 = 54.0;
/// The thin relative latency bar's edge (2px).
pub const LAT_BAR_H: f32 = 2.0;
/// The subtle `#383838` separator hairline (the split's only tone).
const HAIRLINE: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
/// The left column's micro header (verbatim).
pub const LINK_CAP: &str = "LINK & ROUTE";

/// Pure lower-section split: the left [`LEFT_FRAC`] `LINK & ROUTE` column
/// and the right `PATH HOPS` column, [`COL_GAP`] apart around the
/// vertical hairline.
pub fn column_rects(body: Rect) -> (Rect, Rect) {
    let split_x = body.min.x + body.width() * LEFT_FRAC;
    let left = Rect::from_min_max(
        Pos2::new(body.min.x, body.min.y),
        Pos2::new(split_x - COL_GAP / 2.0, body.max.y),
    );
    let right = Rect::from_min_max(
        Pos2::new(split_x + COL_GAP / 2.0, body.min.y),
        Pos2::new(body.max.x, body.max.y),
    );
    (left, right)
}

/// Renders the lower split into `band` (the hairline row down to the
/// band floor, [`LOWER_GAP`] above the bottom bar): the inset `#383838`
/// hairline at the band top, then the two columns at the roomy
/// [`ROW_PITCH`]. A row that would overflow the band degrades honestly —
/// the `+N MORE` note carries the remainder, never a squeezed row.
pub fn paint_lower(ui: &mut egui::Ui, band: Rect, data: &DiagData) {
    let painter = ui.painter();
    painter.hline(
        (band.min.x + PAD_X)..=(band.max.x - PAD_X),
        band.min.y,
        Stroke::new(1.0, HAIRLINE),
    );
    let body = Rect::from_min_max(
        Pos2::new(band.min.x + PAD_X, band.min.y + LOWER_PAD),
        Pos2::new(band.max.x - PAD_X, band.max.y - LOWER_PAD),
    );
    let (left, right) = column_rects(body);
    let split_x = body.min.x + body.width() * LEFT_FRAC;
    painter.vline(
        split_x,
        (body.min.y)..=body.max.y,
        Stroke::new(1.0, HAIRLINE),
    );
    paint_link_route(ui, left, data);
    paint_path_hops(ui, right, data);
}

/// One key/value row's honest token: the value at [`Tone::Sub`] when
/// present, the dim missing token (`—` / `NONE`) otherwise.
fn opt_row(
    key: &'static str,
    value: Option<String>,
    missing: &str,
) -> (&'static str, String, Tone) {
    match value {
        Some(v) => (key, v, Tone::Sub),
        None => (key, missing.to_owned(), Tone::Dim),
    }
}

/// The LINK & ROUTE rows — real [`DiagData`] fields only, never a
/// fabricated reading.
fn link_rows(data: &DiagData) -> [(&'static str, String, Tone); 5] {
    let iface = data.route_v4.as_ref().map(|r| r.iface.clone());
    let gateway = data
        .route_v4
        .as_ref()
        .and_then(|r| r.gateway)
        .map(|g| g.to_string());
    let v6 = data.route_v6.as_ref().map(|r| r.next_hop.to_string());
    let (resolvers, resolvers_tone) = resolvers_token(&data.dns);
    [
        opt_row("INTERFACE", iface, "—"),
        opt_row("LOCAL IP", data.local_host.clone(), "—"),
        opt_row("GATEWAY", gateway, "—"),
        ("RESOLVERS", resolvers, resolvers_tone),
        opt_row("IPv6", v6, "NONE"),
    ]
}

/// The left column: the `LINK & ROUTE` micro header + the borderless
/// quiet key/value rows at the crisp [`ROW_PITCH`].
fn paint_link_route(ui: &mut egui::Ui, col: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    label_node(ctx, LINK_CAP);
    painter.text(
        Pos2::new(col.min.x, col.min.y + HEADER_CY),
        Align2::LEFT_CENTER,
        LINK_CAP,
        theme::exo_medium(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    let key_font = theme::exo(theme::MICRO_SIZE);
    let val_font = theme::exo(theme::TAG_SIZE);
    for (i, (key, value, tone)) in link_rows(data).iter().enumerate() {
        let cy = col.min.y + FIRST_ROW_DY + i as f32 * ROW_PITCH;
        if cy + ROW_PITCH / 2.0 > col.max.y {
            break; // the compact band degrades honestly — no squeezed rows
        }
        label_node(ctx, key);
        painter.text(
            Pos2::new(col.min.x, cy),
            Align2::LEFT_CENTER,
            key,
            key_font.clone(),
            theme::INK_DIM,
        );
        let cell = processes::truncate(ctx, &val_font, value, (col.width() - KEY_W).max(0.0));
        label_node(ctx, &cell);
        painter.text(
            Pos2::new(col.min.x + KEY_W, cy),
            Align2::LEFT_CENTER,
            &cell,
            val_font.clone(),
            chain::tone_color(*tone),
        );
    }
}

/// The right column: the `PATH TO <target> · <N> HOPS` micro header +
/// the hop ladder (or the honest dim state when no trace ran).
fn paint_path_hops(ui: &mut egui::Ui, col: Rect, data: &DiagData) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let head = path_header(data.trace.as_ref(), &data.internet_target);
    label_node(ctx, &head);
    painter.text(
        Pos2::new(col.min.x, col.min.y + HEADER_CY),
        Align2::LEFT_CENTER,
        &head,
        theme::exo_medium(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    match path_state_token(data.trace.as_ref()) {
        Some(state) => {
            label_node(ctx, state);
            painter.text(
                Pos2::new(col.min.x, col.min.y + FIRST_ROW_DY),
                Align2::LEFT_CENTER,
                state,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
        None => {
            if let Some(TraceReport::Ran { hops, .. }) = data.trace.as_ref() {
                paint_ladder(ui, col, hops);
            }
        }
    }
}

/// One hop's round-trip in ms (the relative bar's scale base).
fn hop_ms(rtt: &Duration) -> f32 {
    rtt.as_secs_f64() as f32 * 1000.0
}

/// The compact borderless hop ladder: hop # · IP · thin 2px white-on-dim
/// relative latency bar · right-aligned ms, at the crisp [`ROW_PITCH`];
/// silent hops read `*  NO REPLY` in dim ink. When the ladder outgrows
/// the band the remainder stays honest (`+N MORE`), never truncated.
fn paint_ladder(ui: &mut egui::Ui, col: Rect, hops: &[TraceHop]) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let num_font = theme::exo(theme::MICRO_SIZE);
    let addr_font = theme::exo(theme::TAG_SIZE);
    let ms_font = theme::exo(theme::MICRO_SIZE);
    let addr_x = col.min.x + HOP_NUM_W;
    let zone = Rect::from_min_max(
        Pos2::new(addr_x + ADDR_W + BAR_GAP, 0.0),
        Pos2::new(col.max.x - MS_W, 0.0),
    );
    let max_ms = hops
        .iter()
        .filter_map(|h| match &h.outcome {
            HopOutcome::Reply { rtt, .. } | HopOutcome::Reached { rtt, .. } => Some(hop_ms(rtt)),
            HopOutcome::Silent => None,
        })
        .fold(0.0, f32::max);
    let mut drawn = 0;
    for (i, hop) in hops.iter().enumerate() {
        let cy = col.min.y + FIRST_ROW_DY + i as f32 * ROW_PITCH;
        if cy + ROW_PITCH / 2.0 > col.max.y {
            break;
        }
        let num = hop.ttl.to_string();
        label_node(ctx, &num);
        painter.text(
            Pos2::new(col.min.x, cy),
            Align2::LEFT_CENTER,
            num,
            num_font.clone(),
            theme::INK_DIM,
        );
        match &hop.outcome {
            HopOutcome::Silent => {
                let token = "*  NO REPLY";
                label_node(ctx, token);
                painter.text(
                    Pos2::new(addr_x, cy),
                    Align2::LEFT_CENTER,
                    token,
                    addr_font.clone(),
                    theme::INK_DIM,
                );
            }
            HopOutcome::Reply { addr, rtt } | HopOutcome::Reached { addr, rtt } => {
                let cell = processes::truncate(ctx, &addr_font, &addr.to_string(), ADDR_W);
                label_node(ctx, &cell);
                painter.text(
                    Pos2::new(addr_x, cy),
                    Align2::LEFT_CENTER,
                    &cell,
                    addr_font.clone(),
                    theme::INK_SUB,
                );
                if zone.width() >= 8.0 {
                    paint_bar(painter, zone, cy, hop_ms(rtt), max_ms);
                }
                let ms = format!("{:.1} MS", hop_ms(rtt));
                label_node(ctx, &ms);
                painter.text(
                    Pos2::new(col.max.x, cy),
                    Align2::RIGHT_CENTER,
                    &ms,
                    ms_font.clone(),
                    theme::INK_SUB,
                );
            }
        }
        drawn = i + 1;
    }
    // The honest remainder when the ladder outgrows the compact band.
    paint_more_note(ui, col, addr_x, drawn, hops.len());
}

/// The honest `+N MORE` remainder note when the ladder outgrows the
/// compact band — never truncated, never silently dropped.
fn paint_more_note(ui: &egui::Ui, col: Rect, addr_x: f32, drawn: usize, total: usize) {
    let remaining = total - drawn;
    if remaining == 0 {
        return;
    }
    let cy = col.min.y + FIRST_ROW_DY + drawn as f32 * ROW_PITCH;
    if cy + ROW_PITCH / 2.0 > col.max.y {
        return;
    }
    let ctx = ui.ctx();
    let token = format!("+{remaining} MORE");
    label_node(ctx, &token);
    ui.painter().text(
        Pos2::new(addr_x, cy),
        Align2::LEFT_CENTER,
        &token,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// The thin 2px relative latency bar: a dim `#4D4D4D` track with the
/// white proportional fill — the split's only white-on-dim chrome.
/// `zone` carries the bar's x-span; `cy` seats it on the row centre.
fn paint_bar(painter: &egui::Painter, zone: Rect, cy: f32, ms: f32, max_ms: f32) {
    let (x0, x1) = (zone.min.x, zone.max.x);
    painter.hline(x0..=x1, cy, Stroke::new(LAT_BAR_H, theme::GUIDE_PRIMARY));
    if max_ms > 0.0 && ms > 0.0 {
        let fill = ((x1 - x0) * (ms / max_ms)).clamp(2.0, x1 - x0);
        painter.hline(x0..=(x0 + fill), cy, Stroke::new(LAT_BAR_H, theme::PRIMARY));
    }
}
