//! AL5/T9 line-budget split: the drawer's pure row/string builders — the
//! firing detail line, the history-ring rows and the UTC stamp. The app
//! glue (frame derivation + hit dispatch) lives in [`super::alerts_drawer`].

use std::time::{SystemTime, UNIX_EPOCH};

use super::alerts_pills::{fmt_pill_value, pill_subject};
use crate::widgets::alerts_drawer::{HistoryGlyph, HistoryRow};
use ott_core::alerts::AlertEvent;

/// T9: the firing row's detail line — subject (scope uppercased, else the
/// metric's short name) + the live readout (bool metrics carry no value);
/// shared by the firing and the snoozed rows.
pub(super) fn firing_detail(alert: &ott_core::alerts::ActiveAlert) -> String {
    let subject = pill_subject(alert.scope.as_deref(), alert.metric);
    if alert.metric.is_bool() {
        format!(
            "{subject} · {}",
            if alert.value >= 0.5 { "UP" } else { "DOWN" }
        )
    } else {
        format!(
            "{subject} · {}{}",
            fmt_pill_value(alert.value),
            alert.metric.unit()
        )
    }
}

/// AL5: the history ring rows, newest first (the app reverses the ring —
/// the engine's ring is chronological) with UTC stamps + the sharp-glyph
/// kinds (filled red = fired crit, filled sub = fired warn, hollow =
/// resolved).
pub(super) fn build_history_rows(history: &[AlertEvent]) -> Vec<HistoryRow> {
    history
        .iter()
        .rev()
        .map(|event| {
            let (at, glyph, text) = match event {
                AlertEvent::Fired {
                    rule_id,
                    severity,
                    at,
                    ..
                } => (
                    *at,
                    if severity.is_crit() {
                        HistoryGlyph::FiredCrit
                    } else {
                        HistoryGlyph::FiredWarn
                    },
                    format!("FIRED · {}", rule_id.to_uppercase()),
                ),
                AlertEvent::Resolved { rule_id, at, .. } => (
                    *at,
                    HistoryGlyph::Resolved,
                    format!("RESOLVED · {}", rule_id.to_uppercase()),
                ),
            };
            HistoryRow {
                time: utc_hms(at),
                glyph,
                text,
            }
        })
        .collect()
}

/// AL5: the wall-clock `HH:MM:SS` UTC stamp — zero-dep (the epoch seconds
/// carry no timezone; the drawer's footnote says `TIMES UTC` honestly).
pub(super) fn utc_hms(at: SystemTime) -> String {
    let secs = at
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600 % 24,
        secs / 60 % 60,
        secs % 60
    )
}
