//! GN6 line-budget split: the display-token + geo-resolution helpers the
//! ledger chrome, the filters and the GN6 sampler seam share (moved out of
//! [`super`] verbatim — re-exported there so every call site stays put).

use eframe::egui::{self, Context, Rect};
use ott_core::{GeoHit, GeoResolver, SocketRow, SocketState};

use super::{chrome::PILL_GAP, GlobalNetworkState, LOCAL, MAX_PILLS, TITLE, UNRESOLVED};
use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, header_band_above, header_slots, ChipTone},
        processes,
    },
};

/// The per-row geo label (T6b): the r2 CC-column token plus the City DB's
/// city + coordinates. A Country DB (or a miss / LOCAL short-circuit) fills
/// `cc` only — `city`/`lat`/`lon` stay `None` and the map lenses fall back
/// to the country centroid (the E15 §3.4 per-field degrade).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeoLabel {
    /// The r2 CC-column token (`US`, [`LOCAL`](super::LOCAL) or
    /// [`UNRESOLVED`](super::UNRESOLVED)).
    pub cc: String,
    /// City name (English), City DBs only.
    pub city: Option<String>,
    /// Approximate latitude (City DBs only).
    pub lat: Option<f32>,
    /// Approximate longitude (City DBs only).
    pub lon: Option<f32>,
}

/// GN6/T6b: map a sampled socket table's geo hits to the r2 geo labels —
/// LOCAL short-circuit → [`LOCAL`], DB hit → its `cc` + (City DBs) the
/// city/coords, honest empty hit → [`UNRESOLVED`] (E15 §3.4 per-field
/// degrade). Parallel to the sample's rows, the
/// [`resolve_geo_labels`](super::resolve_geo_labels) contract over hits
/// instead of a live resolver.
pub fn geo_labels(hits: &[GeoHit]) -> Vec<GeoLabel> {
    hits.iter()
        .map(|hit| {
            if hit.local {
                GeoLabel {
                    cc: LOCAL.to_owned(),
                    ..GeoLabel::default()
                }
            } else {
                GeoLabel {
                    cc: hit.cc.clone().unwrap_or_else(|| UNRESOLVED.to_owned()),
                    city: hit.city.clone(),
                    lat: hit.lat,
                    lon: hit.lon,
                }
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
/// → its `cc` + (City DBs) the city/coords; DB miss → [`UNRESOLVED`]
/// (E15 §3.4 per-field degrade).
pub fn resolve_geo_labels(rows: &[SocketRow], resolver: &mut GeoResolver) -> Vec<GeoLabel> {
    rows.iter()
        .map(|row| match row.raddr {
            None => GeoLabel {
                cc: UNRESOLVED.to_owned(),
                ..GeoLabel::default()
            },
            Some(ip) => {
                let hit = resolver.resolve(ip);
                if hit.local {
                    GeoLabel {
                        cc: LOCAL.to_owned(),
                        ..GeoLabel::default()
                    }
                } else {
                    GeoLabel {
                        cc: hit.cc.unwrap_or_else(|| UNRESOLVED.to_owned()),
                        city: hit.city,
                        lat: hit.lat,
                        lon: hit.lon,
                    }
                }
            }
        })
        .collect()
}

// ── QW4a: header-band non-overlap grammar ───────────────────────────────────

/// The header-band annunciator chips in right-anchored paint order (r2
/// grammar). Q4 declutter: the `PARTIAL-OWNERSHIP` and `GEO LOADED` chips
/// are retired — the honest offline annunciator is the surface's only chip
/// (the loaded story rides the lens meta + the quiet footer credit).
pub fn header_chips(state: &GlobalNetworkState) -> Vec<(&'static str, ChipTone)> {
    match state.geo() {
        ott_core::GeoStatus::Loaded { .. } => Vec::new(),
        _ => vec![("GEO-OFFLINE", ChipTone::Quiet)],
    }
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
/// meta + chips; the shell only the title / ✕ cluster).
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

// ── WF2 line-budget split: the filter/vocabulary helpers ────────────────────
// Moved verbatim out of [`super`] (the 500-line gate): the surface state's
// display vocabulary — the filter pill labels (NC7 retired the proto/state/
// cc option vocabularies with their filter band), the geo-unresolved count
// and the churn note.

impl GlobalNetworkState {
    /// The process pill labels: `ALL` + the named groups in ledger order
    /// (cap [`MAX_PILLS`]; the unresolved group has no pill).
    pub fn pills(&self) -> Vec<String> {
        let mut pills = vec!["ALL".to_owned()];
        for group in self.groups().iter().filter(|g| g.name != UNRESOLVED) {
            if pills.len() > MAX_PILLS {
                break;
            }
            pills.push(group.name.clone());
        }
        pills
    }

    /// Remote rows whose geo label degraded to [`UNRESOLVED`] (the honest
    /// count — Q4 retired the GEO footnote that used to report it).
    pub fn geo_unresolved(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.row.raddr.is_some() && r.cc == UNRESOLVED)
            .count()
    }

    /// The toolbar churn note (`60s churn +3 / −2`), `None` while the window
    /// is quiet (never paint a fake zero delta).
    pub fn churn_note(&self) -> Option<String> {
        (self.churn_added + self.churn_closed > 0)
            .then(|| format!("60s churn +{} / −{}", self.churn_added, self.churn_closed))
    }

    /// `(EST, LISTEN, UDP, TIME_WAIT)` hero counts (the header meta).
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut c = (0usize, 0usize, 0usize, 0usize);
        for row in &self.rows {
            match row.row.state {
                SocketState::Established => c.0 += 1,
                SocketState::Listen => c.1 += 1,
                SocketState::Udp => c.2 += 1,
                SocketState::TimeWait => c.3 += 1,
                _ => {}
            }
        }
        c
    }

    /// The header meta line (r2 grammar; NC7 retired the `socket-table
    /// layer` run — the hero counts stay).
    pub fn header_meta(&self) -> String {
        let (est, listen, udp, twait) = self.counts();
        format!(
            "{} · user {} · EST {est} · LISTEN {listen} · UDP {udp} · TIME_WAIT {twait}",
            self.host, self.user
        )
    }

    /// The ledger meta (right of the caption): `N of M rows` while a filter
    /// is active, else `M rows · 1 Hz`.
    pub fn ledger_meta(&self) -> String {
        if self.filters.is_active() {
            format!("{} of {} rows", self.matched().len(), self.rows.len())
        } else {
            format!("{} rows · 1 Hz", self.rows.len())
        }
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
