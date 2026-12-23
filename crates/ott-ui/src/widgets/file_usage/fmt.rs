//! FU4/FU5 shared formatters + the luminance ladder of the file-usage
//! surface (pure code motion out of [`super`], P0.0 split pattern): the §9
//! contract decimal-GB unit, the comma-grouped integer, the elapsed-seconds
//! grammar and the monochrome white→`#383838` rank ladder shared by the
//! ledger bars and the FU5 viz fills.

use eframe::egui::Color32;
use ott_core::MOCK_GB;

/// Decimal-GB string at one decimal place (`52.3`) — the §9 contract unit
/// arithmetic (1e9 bytes), no unit suffix.
pub fn gb1(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / MOCK_GB as f64)
}

/// Comma-grouped integer (`61,433`) — std formatting has no grouping.
pub fn comma(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// Elapsed scan time as `2.4 S` (the r2 stats-row grammar).
pub fn elapsed_s(d: std::time::Duration) -> String {
    format!("{:.1} S", d.as_secs_f64())
}

/// Luminance rank ladder shared by the ledger bars and (FU5) the viz fills:
/// rank 0 = white, rank `n-1` = `#383838`, linear between (the r2 palette
/// note; monochrome only — `#c40606` never fires in this feature).
pub fn rank_color(rank: usize, n: usize) -> Color32 {
    if n <= 1 {
        return Color32::from_rgb(0xFF, 0xFF, 0xFF);
    }
    let t = rank.min(n - 1) as f32 / (n - 1) as f32;
    // White (255) down to the `#383838` floor (56), linearly.
    let v = (255.0 - t * (255.0 - 56.0)) as u8;
    Color32::from_rgb(v, v, v)
}
