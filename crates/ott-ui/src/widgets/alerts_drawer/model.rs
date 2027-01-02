//! P3 (v0.13.10 Part 2): the alerts drawer's per-frame model — the floating
//! Var 4B event feed card. The app owns every string (the E19 §12 text
//! grammar, like [`super::super::header`]); this module only defines the
//! shapes the painter lays out and hits.
//!
//! The Var 4B surface is a pure event feed: firing rows pinned on top
//! (severity badge + duration + inline ACK) over a hairline, then the
//! `RECENTLY CLEARED` log (or the `ALL QUIET — NOTHING FIRING` empty row)
//! and one quiet `CONFIGURE RULES →` footer link. The Quick Rules column,
//! the action buttons and the sink/engine plumbing are retired — rules live
//! in Settings only.

/// One firing row's ink treatment — the refined bar tones plus the
/// acknowledged de-escalation (E19 §12 red discipline: only firing crit is
/// red; an ACK'd instance stops demanding attention until it resolves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveKind {
    /// Firing crit — the red LED + the filled `#c40606` `CRIT` badge: the
    /// only red in the drawer.
    FiringCrit,
    /// Firing warn — the sub LED + the crisp bordered `WARN` badge (warn is
    /// never red).
    FiringWarn,
    /// Firing + acknowledged — dim LED/title + the dim muted `ACKED` badge;
    /// the inline ACK chip drops away (nothing left to acknowledge).
    FiringAcked,
}

impl ActiveKind {
    /// `true` while the row still carries the inline ACK chip (the
    /// acknowledged instance's badge speaks for it).
    pub fn wants_ack(self) -> bool {
        matches!(self, ActiveKind::FiringCrit | ActiveKind::FiringWarn)
    }
}

/// One firing row: rule title, live detail readout, firing duration — every
/// line pre-formatted by the app.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveRow {
    /// The row's ink treatment.
    pub kind: ActiveKind,
    /// The rule id, upper-case micro-caps (`DISK_USAGE_CRITICAL`).
    pub title: String,
    /// The detail line (`SDB2 · 98.4% ≥ 98%`).
    pub detail: String,
    /// The firing duration, `MM:SS` (right-anchored on the title line).
    pub duration: String,
}

/// One cleared-history glyph — a sharp 4px square (the P0.1 vector grammar;
/// Exo lacks `●○`), monochrome: history never goes red.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryGlyph {
    /// Fired crit — filled `#FFFFFF` square.
    FiredCrit,
    /// Fired warn — filled `#9A9A9A` square.
    FiredWarn,
    /// Resolved — hollow `#9A9A9A` square.
    Resolved,
}

/// One RECENTLY CLEARED row: a `HH:MM:SS` UTC stamp + glyph + event text
/// (newest first — the app reverses the engine ring).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    /// The wall-clock stamp (`HH:MM:SS`, UTC — zero-dep, no tz database).
    pub time: String,
    /// The event glyph.
    pub glyph: HistoryGlyph,
    /// The event text (`FIRED · DISK_USAGE_CRITICAL` /
    /// `RESOLVED · NETWORK_DOWN`).
    pub text: String,
}

/// One frame of drawer data (the app builds it per frame from the engine;
/// the widget lays out, paints and reports hits).
#[derive(Debug, Clone)]
pub struct DrawerFrame<'a> {
    /// The visible firing count — the header's count chip.
    pub count: usize,
    /// The firing rows (crit first), each carrying its badge treatment.
    pub active: &'a [ActiveRow],
    /// The RECENTLY CLEARED rows, newest first.
    pub history: &'a [HistoryRow],
}

/// A drawer hit — the app dispatches these (ack bookkeeping, the Settings
/// rule-editor hand-off).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawerHit {
    /// The header `×` — close the drawer.
    Close,
    /// The ACK chip on firing row `i` (index into [`DrawerFrame::active`]).
    Ack(usize),
    /// The quiet `CONFIGURE RULES →` footer link — open the Settings rule
    /// editor section.
    OpenEditor,
}
