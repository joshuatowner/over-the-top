//! UN5 / v01310 D1+DF2: the DIAG tab body — the finalized first-party-DNS
//! design.
//!
//! The tab is a single honest topology read: a hero chain of three framed
//! glyph nodes (`LOCAL → ROUTER → INTERNET`) joined by balanced inline RTT
//! bridges over the horizontal bus line (each seating its crisp burst RTT,
//! the quieter ± jitter run and a `<n>% LOSS` tag when the burst dropped a
//! ping), the DNS lane promoted to a first-party 24x24px Circle-in-Circle
//! node on the Opt 3 symmetric split fork (its latency seated on the exact
//! same inline-bridge grammar), and a clean bottom bar (quiet `IPv6` left,
//! a crisp `RE-TEST` right). The stacked GATEWAY / DNS / PATH cards, the
//! hop ladder, the DNS bottom-bar block and every footer disclaimer are
//! retired (zero slop).
//!
//! Contract:
//! - **Zero fake values:** every token is a real collector reading; a lane
//!   without a reading renders its honest state (`NOT RUN` / `NO REPLY` /
//!   `ICMP UNAVAILABLE` / `NO RESOLVER`), never a zero, never a mock.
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

pub use diag_data::{
    bridge_token, dns_bridge_token, dns_fork_owner, dns_node_addr, is_broken, BridgeLabel,
    DiagData, Tone,
};

/// Vertical offset from the bus line to the bottom bar centre: the DNS
/// fork's sub-line bottom sits ~117px under the bus line, so the quiet
/// bar seats ~136px under it (the approved Opt 3 mock's rhythm — compact,
/// not pinned to a tall body's floor).
const BAR_DY: f32 = 136.0;

/// Renders the DIAG tab body into `rect`: the hero chain at the top, the
/// first-party DNS fork beneath it, and the clean IPv6 / RE-TEST bar
/// seated compactly under the fork (the finalized DF2 geometry).
pub fn render_diag_tab(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    chain::paint_chain(ui, rect, data);
    fork::paint_fork(ui, rect, data);
    let bar_cy = (rect.min.y + chain::BUS_DY + BAR_DY).min(rect.max.y - bottom_bar::BAR_H / 2.0);
    let bar = Rect::from_min_size(
        Pos2::new(rect.min.x, bar_cy - bottom_bar::BAR_H / 2.0),
        Vec2::new(rect.width(), bottom_bar::BAR_H),
    );
    bottom_bar::paint_bottom_bar(ui, bar, data);
}
