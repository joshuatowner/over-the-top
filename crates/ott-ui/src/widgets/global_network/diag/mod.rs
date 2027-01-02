//! UN5 / v01310 D1: the DIAG tab body — the finalized V3+V2+DNS design.
//!
//! The tab is a single honest topology read: a hero chain of three framed
//! glyph nodes (`LOCAL → ROUTER → INTERNET`) joined by balanced inline RTT
//! bridges over the horizontal bus line, closed by a clean bottom bar
//! (`DNS <resolver> · <ms>` + quiet `IPv6` on the left, a crisp `RE-TEST`
//! on the right). The stacked GATEWAY / DNS / PATH cards, the hop ladder
//! and every footer disclaimer are retired (zero slop).
//!
//! Contract:
//! - **Zero fake values:** every token is a real collector reading; a lane
//!   without a reading renders its honest state (`NOT RUN` / `NO REPLY` /
//!   `ICMP UNAVAILABLE` / `NO RESOLVER`), never a zero, never a mock.
//! - **Monochrome discipline:** `#c40606` fires ONLY on a broken/unreachable
//!   hop (dashed red link + red node + red `NO REPLY`) or a failed DNS
//!   query; everything else stays `#FFFFFF / #9A9A9A / #5C5C5C / #4D4D4D`.
//! - **`RE-TEST` is a real trigger:** the click sets
//!   [`DiagData::run_requested`]; the app layer spawns the bounded probe
//!   sweep off the UI thread and clears the flag.

use eframe::egui::{self, Pos2, Rect, Vec2};

mod chain;
mod diag_data;
mod dns_bar;

pub use diag_data::DiagData;
// The token/tone helpers live in `diag_data` and are consumed directly by
// `chain` / `dns_bar`; the public re-export keeps them reachable (and the
// unit-test surface) without a dead-code warning in the lib build.
pub use diag_data::{
    bridge_token, dns_bar_addr, dns_bar_value, dns_token, resolver_chip, rtt_token, Tone,
};

/// Vertical offset from the bus line to the DNS bar centre (the mock seats
/// the clean bottom bar ~60px under the chain, compact — not pinned to a
/// tall body's floor).
const BAR_DY: f32 = 60.0;

/// Renders the DIAG tab body into `rect`: the hero chain at the top and the
/// clean DNS / IPv6 / RE-TEST bar seated compactly beneath it (the finalized
/// V3+V2+DNS geometry).
pub fn render_diag_tab(ui: &mut egui::Ui, rect: Rect, data: &mut DiagData) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    chain::paint_chain(ui, rect, data);
    let bar_cy = (rect.min.y + chain::BUS_DY + BAR_DY).min(rect.max.y - dns_bar::BAR_H / 2.0);
    let bar = Rect::from_min_size(
        Pos2::new(rect.min.x, bar_cy - dns_bar::BAR_H / 2.0),
        Vec2::new(rect.width(), dns_bar::BAR_H),
    );
    dns_bar::paint_dns_bar(ui, bar, data);
}
