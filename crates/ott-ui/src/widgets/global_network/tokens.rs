//! GN6 line-budget split: the display-token + geo-resolution helpers the
//! ledger chrome, the filters and the GN6 sampler seam share (moved out of
//! [`super`] verbatim — re-exported there so every call site stays put).

use eframe::egui::{self, Context, Rect};
use ott_core::{GeoHit, GeoResolver, SocketRow, SocketState};

use super::{chrome::PILL_GAP, GlobalNetworkState, LOCAL, TITLE, UNRESOLVED};
use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, header_band_above, header_slots, ChipTone},
        processes,
    },
};

/// GN6: map a sampled socket table's geo hits to the r2 CC-column labels —
/// LOCAL short-circuit → [`LOCAL`], DB hit → its `cc`, honest empty hit →
/// [`UNRESOLVED`] (E15 §3.4 per-field degrade). Parallel to the sample's
/// rows, the [`resolve_cc_labels`](super::resolve_cc_labels) contract over
/// hits instead of a live resolver.
pub fn cc_labels(hits: &[GeoHit]) -> Vec<String> {
    hits.iter()
        .map(|hit| {
            if hit.local {
                LOCAL.to_owned()
            } else {
                hit.cc.clone().unwrap_or_else(|| UNRESOLVED.to_owned())
            }
        })
        .collect()
}

/// Display token of a socket state (the ledger STATE column + filter
/// vocabulary): EST / T-WAIT / LISTEN / UDP; every other code degrades to
/// [`UNRESOLVED`] (the E10 per-field degrade rule).
pub fn state_token(state: SocketState) -> &'static str {
    match state {
        SocketState::Established => "EST",
        SocketState::TimeWait => "T-WAIT",
        SocketState::Listen => "LISTEN",
        SocketState::Udp => "UDP",
        _ => UNRESOLVED,
    }
}

/// Within-group ledger rank (the r2 grammar): live EST rows first, then
/// the TIME_WAIT churn tail, then listeners / idle UDP.
pub(super) fn state_rank(state: SocketState) -> u8 {
    match state {
        SocketState::Established => 0,
        SocketState::TimeWait => 1,
        SocketState::Listen | SocketState::Udp => 2,
        _ => 0,
    }
}

/// Resolve the per-row geo labels over `resolver` (the GN6 sampler seam):
/// `None` remote → [`UNRESOLVED`]; LOCAL short-circuit → [`LOCAL`]; DB hit
/// → its `cc`; DB miss → [`UNRESOLVED`] (E15 §3.4 per-field degrade).
pub fn resolve_cc_labels(rows: &[SocketRow], resolver: &mut GeoResolver) -> Vec<String> {
    rows.iter()
        .map(|row| match row.raddr {
            None => UNRESOLVED.to_owned(),
            Some(ip) => {
                let hit = resolver.resolve(ip);
                if hit.local {
                    LOCAL.to_owned()
                } else {
                    hit.cc.unwrap_or_else(|| UNRESOLVED.to_owned())
                }
            }
        })
        .collect()
}

// ── QW4a: header-band non-overlap grammar ───────────────────────────────────

/// The header-band annunciator chips in right-anchored paint order (r2
/// grammar): Partial-ownership while the sample is partial, then the geo
/// chip rightmost.
pub fn header_chips(state: &GlobalNetworkState) -> Vec<(&'static str, ChipTone)> {
    let mut chips = Vec::new();
    if state.coverage() != ott_core::OwnerCoverage::Full {
        chips.push(("PARTIAL-OWNERSHIP", ChipTone::Quiet));
    }
    chips.push(match state.geo() {
        ott_core::GeoStatus::Loaded { .. } => ("GEO LOADED", ChipTone::Live),
        _ => ("GEO-OFFLINE", ChipTone::Quiet),
    });
    chips
}

/// The resolved header-band non-overlap contract: the meta run anchors
/// right of the measured title and ellipsis-fits into the room left of the
/// right-anchored chip row, so `meta_x + meta_w` never crosses
/// `chips_left` at any width (a band too narrow for the ellipsis drops the
/// meta entirely; the title + chips always survive). Pure layout — the
/// painter and the unit tests share it.
pub struct HeaderFit {
    /// The meta run's left anchor (right of the measured title).
    pub meta_x: f32,
    /// The meta truncated to the remaining room, `None` when there is none.
    pub meta: Option<String>,
    /// The chip row's left edge (the meta run's hard right bound).
    pub chips_left: f32,
}

/// Resolve [`HeaderFit`] over the shell content `rect` (the widget owns the
/// meta + chips; the shell only the title / ✕ / `ESC` cluster).
pub fn header_fit(ctx: &Context, content: Rect, state: &GlobalNetworkState) -> HeaderFit {
    let slots = header_slots(header_band_above(content), 0.0);
    let title_w = processes::measure(ctx, theme::exo_bold(theme::TITLE_SIZE), TITLE);
    let chips = header_chips(state);
    let chips_w: f32 = chips
        .iter()
        .map(|(label, _)| chip_rect(ctx, egui::pos2(0.0, 0.0), label, false).width())
        .sum::<f32>()
        + PILL_GAP * (chips.len().saturating_sub(1)) as f32;
    let meta_x = content.min.x + title_w + 12.0;
    let room = slots.actions.max.x - chips_w - PILL_GAP - meta_x;
    HeaderFit {
        meta_x,
        meta: fit_meta(ctx, &state.header_meta(), room),
        chips_left: slots.actions.max.x - chips_w,
    }
}

/// Ellipsis-truncate `meta` to `avail` px so it never crosses the chip row;
/// `None` when even the bare ellipsis does not fit (char-boundary safe).
pub fn fit_meta(ctx: &Context, meta: &str, avail: f32) -> Option<String> {
    let font = theme::exo(theme::LABEL_SIZE);
    if processes::measure(ctx, font.clone(), meta) <= avail {
        return Some(meta.to_owned());
    }
    if avail <= 0.0 {
        return None;
    }
    let mut end = meta.len();
    while end > 0 {
        end -= 1;
        if !meta.is_char_boundary(end) {
            continue;
        }
        let candidate = format!("{}…", &meta[..end]);
        if processes::measure(ctx, font.clone(), &candidate) <= avail {
            return Some(candidate);
        }
    }
    None
}
