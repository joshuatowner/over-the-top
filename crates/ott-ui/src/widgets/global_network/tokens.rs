//! GN6 line-budget split: the display-token + geo-resolution helpers the
//! ledger chrome, the filters and the GN6 sampler seam share (moved out of
//! [`super`] verbatim — re-exported there so every call site stays put).

use ott_core::{GeoHit, GeoResolver, SocketRow, SocketState};

use super::{LOCAL, UNRESOLVED};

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
