//! UN5 / v01310 D1+DF2 → v01311 N1: the DIAG tab body — the finalized
//! Diag Option C layout.
//!
//! The tab is a single honest topology read: a hero chain of three framed
//! glyph nodes (`LOCAL → ROUTER → INTERNET`) joined by balanced inline RTT
//! bridges over the horizontal bus line (each seating its crisp burst RTT,
//! the quieter ± jitter run and a `<n>% LOSS` tag when the burst dropped a
//! ping), the DNS lane promoted to a first-party 28x28px Circle-in-Circle
//! node on the symmetric Opt 3 split fork (seated directly under the next
//! chain node, its latency on the exact same inline-bridge grammar), the
//! compact lower split (`LINK & ROUTE` 42% · `PATH TO <target> · <N> HOPS`
//! 58%, hairline-separated from the topology), and a clean bottom bar
//! anchored at the body floor (quiet `LAST RUN <age> AGO` left, a crisp
//! `RE-TEST` right). The stacked GATEWAY / DNS / PATH cards, the DNS
//! bottom-bar block and every footer disclaimer are retired (zero slop).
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

pub use chain::chain_xs;
pub use diag_data::{
    bridge_token, dns_bridge_token, dns_fork_owner, dns_node_addr, is_broken, path_header,
    path_state_token, resolvers_token, BridgeLabel, DiagData, Tone,
};
pub use lower::column_rects;

/// Renders the DIAG tab body into `rect`: the centered hero topology at
/// the top, the symmetric DNS fork beneath it, the compact lower split
/// under the fork, and the clean run-age / RE-TEST bar anchored at the
/// body floor (the finalized Option C geometry).
pub fn render_diag_tab(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    chain::paint_chain(ui, rect, data);
    fork::paint_fork(ui, rect, data);
    lower::paint_lower(ui, rect, data);
    let bar = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.max.y - bottom_bar::BAR_H),
        Vec2::new(rect.width(), bottom_bar::BAR_H),
    );
    bottom_bar::paint_bottom_bar(ui, bar, data);
}
