//! UN5 / v01310 D1+DF2 → v01311 N1 → v01311 T1: the DIAG tab body — the
//! finalized Diag Option C layout.
//!
//! The tab is a single honest topology read: a hero chain of three framed
//! glyph nodes (`LOCAL → ROUTER → INTERNET`) joined by balanced inline RTT
//! bridges over the horizontal bus line (each seating its crisp burst RTT,
//! the quieter ± jitter run and a `<n>% LOSS` tag when the burst dropped a
//! ping), the DNS lane promoted to a first-party 28x28px Circle-in-Circle
//! node on the symmetric Opt 3 split fork (seated directly under the next
//! chain node, its latency on the exact same inline-bridge grammar), the
//! compact lower split (`LINK & ROUTE` 42% · `PATH TO <target> · <N> HOPS`
//! 58%) ANCHORED AT THE BODY FLOOR directly above the bottom bar, and the
//! clean run-age / RE-TEST bar at the body floor. T1 seats the ENTIRE hero
//! topology (bus + fork + sub-lines, ~180px) VERTICALLY CENTRED in the
//! remaining upper stage between the body top and the split hairline, so
//! the awkward void between the lower split and the bar vanishes at every
//! viewport. The stacked GATEWAY / DNS / PATH cards, the DNS bottom-bar
//! block and every footer disclaimer are retired (zero slop).
//!
//! Contract:
//! - **Zero fake values:** every token is a real collector reading; a lane
//!   without a reading renders its honest state (`NOT RUN` / `NO REPLY` /
//!   `ICMP UNAVAILABLE` / `NO RESOLVER` / `UNAVAILABLE`), never a zero,
//!   never a mock.
//! - **Monochrome discipline:** `#c40606` fires ONLY on a broken/unreachable
//!   hop (dashed red link + red node + red `NO REPLY`), a failed DNS query
//!   (the fork's red line / node / value), or packet loss > 0% (the quiet
//!   `<n>% LOSS` tag); everything else stays
//!   `#FFFFFF / #9A9A9A / #5C5C5C / #4D4D4D`.
//! - **`RE-TEST` is a real trigger:** the click sets
//!   [`DiagData::run_requested`]; the app layer spawns the bounded probe
//!   sweep off the UI thread and clears the flag.

use eframe::egui::{self, Pos2, Rect, Vec2};

mod bottom_bar;
mod chain;
mod diag_data;
mod fork;
mod lower;

pub use chain::{chain_xs, TOPO_UP};
pub use diag_data::{
    bridge_token, dns_bridge_token, dns_fork_owner, dns_node_addr, is_broken, path_header,
    path_state_token, resolvers_token, BridgeLabel, DiagData, Tone,
};
pub use fork::TOPO_DOWN;
pub use lower::{column_rects, LOWER_GAP, LOWER_H, LOWER_PAD, ROW_PITCH};

/// The topology stage's breathing margin: the hero chain keeps at least
/// this much clear air above / below inside its stage before the lower
/// split degrades away (the short-viewport clamp).
pub const TOPO_MARGIN: f32 = 12.0;

/// The lower band's split (hairline) y — the body-floor anchor:
/// `bar.min.y - LOWER_H - LOWER_GAP`, so the band seats directly above the
/// bottom bar. `None` when the body is too short to host both the band and
/// the centred topology: the split degrades away (the topology wins, never
/// a hairline overlapping the hero chain on short viewports).
pub fn split_anchor(body: Rect, bar: Rect) -> Option<f32> {
    let split_y = bar.min.y - LOWER_H - LOWER_GAP;
    let upper_h = split_y - body.min.y;
    let topo_h = TOPO_UP + TOPO_DOWN;
    if upper_h >= topo_h + 2.0 * TOPO_MARGIN {
        Some(split_y)
    } else {
        None
    }
}

/// The bus line's y: the hero topology (the node-box top [`TOPO_UP`] above
/// the bus, the DNS sub-line bottom [`TOPO_DOWN`] below) seats VERTICALLY
/// CENTRED in the stage above `stage_bottom` (the split hairline, or the
/// bar floor when the band degraded away); the clamp keeps it clear of the
/// body top so a cramped stage degrades honestly instead of clipping.
pub fn topology_bus_cy(body: Rect, stage_bottom: f32) -> f32 {
    let centred = (body.min.y + stage_bottom) / 2.0 - (TOPO_DOWN - TOPO_UP) / 2.0;
    centred.max(body.min.y + TOPO_UP + TOPO_MARGIN)
}

/// Renders the DIAG tab body into `rect`: the hero topology vertically
/// centred in the upper stage, the compact lower split anchored at the
/// body floor above the run-age / RE-TEST bar (the finalized Option C
/// geometry).
pub fn render_diag_tab(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let bar = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - bottom_bar::BAR_H),
        Vec2::new(rect.width(), bottom_bar::BAR_H),
    );
    let split_y = split_anchor(rect, bar);
    let stage_bottom = split_y.unwrap_or(bar.min.y);
    let bus_cy = topology_bus_cy(rect, stage_bottom);
    // The chain / fork contract keeps the bus line `BUS_DY` under the body
    // top, so the topology stage's min.y rides that offset.
    let topo = Rect::from_min_size(
        Pos2::new(rect.min.x, bus_cy - chain::BUS_DY),
        Vec2::new(rect.width(), (stage_bottom - bus_cy).max(0.0)),
    );
    chain::paint_chain(ui, topo, data);
    fork::paint_fork(ui, topo, data);
    if let Some(split_y) = split_y {
        let band = Rect::from_min_max(
            Pos2::new(rect.min.x, split_y),
            Pos2::new(rect.max.x, bar.min.y - LOWER_GAP),
        );
        lower::paint_lower(ui, band, data);
    }
    bottom_bar::paint_bottom_bar(ui, bar, data);
}
