//! AL5/T9: the alerts drawer's per-frame model — the app owns every string
//! (the E19 §12 text grammar, like [`super::super::header`]); this
//! module only defines the shapes the painter lays out and hits.

/// One ACTIVE-column row's ink treatment — the refined bar tones plus the
/// acknowledged de-escalation (E19 §12 red discipline: only firing crit is
/// red; an ACK'd instance stops demanding attention until it resolves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveKind {
    /// Firing crit — the red card (`#c40606` frame + LED + left bar):
    /// the only red in the drawer.
    FiringCrit,
    /// Firing warn — quiet `#4D4D4D` frame + `#9A9A9A` LED (warn is never
    /// red).
    FiringWarn,
    /// Firing + acknowledged — quiet frame, sub LED, dim `ACKD` chip.
    FiringAcked,
    /// T9: snoozed — the instance still fires in the engine but the user
    /// suppressed it for the window: quiet row + `SNOOZED m:ss` readout.
    Snoozed,
    /// Cooldown — hollow white LED row + re-fire suppression readout.
    Cooldown,
    /// Dormant — dim row, "never fires" story (sensorless metric).
    Dormant,
}

impl ActiveKind {
    /// `true` for the three firing variants (they carry the ACK button).
    pub fn is_firing(self) -> bool {
        matches!(
            self,
            ActiveKind::FiringCrit | ActiveKind::FiringWarn | ActiveKind::FiringAcked
        )
    }
}

/// One ACTIVE-column row: firing (with ack state), cooldown or dormant —
/// every line pre-formatted by the app.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveRow {
    /// The row's ink treatment.
    pub kind: ActiveKind,
    /// The rule id, upper-case micro-caps (`DISK_USAGE_HIGH`).
    pub title: String,
    /// The detail line (`SDB2 · 93.9% ≥ 90%` / `1.1.1.1 · RESOLVED 22S AGO`
    /// / `NO SENSOR · METRIC UNAVAILABLE`).
    pub detail: String,
    /// The status line (`FIRING 04:12` / `COOLDOWN 4:38 · RE-FIRE
    /// SUPPRESSED` / `STATE DORMANT — NEVER FIRES`).
    pub status: String,
    /// The dim meta after the status on firing rows (`· FOR 60S · CRIT`);
    /// empty elsewhere.
    pub status_meta: String,
}

/// One RECENT HISTORY glyph — a sharp 4px square (the P0.1 vector grammar;
/// Exo lacks `●○`), never a font glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryGlyph {
    /// Fired crit — filled `#c40606` square.
    FiredCrit,
    /// Fired warn — filled `#9A9A9A` square.
    FiredWarn,
    /// Resolved — hollow `#9A9A9A` square.
    Resolved,
}

/// One RECENT HISTORY row: a `HH:MM:SS` UTC stamp + glyph + event text
/// (newest first — the app reverses the engine ring).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    /// The wall-clock stamp (`HH:MM:SS`, UTC — zero-dep, no tz database).
    pub time: String,
    /// The event glyph.
    pub glyph: HistoryGlyph,
    /// The event text (`FIRED · DISK_USAGE_HIGH` / `RESOLVED · NETWORK_DOWN`).
    pub text: String,
}

/// One QUICK RULES row: the live rule ledger entry (the app derives it
/// from [`ott_core::alerts::RuleView`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RuleRow {
    /// The rule id, upper-case micro-caps.
    pub id: String,
    /// The condition line (`≥ 90% · 60s · WARN · DISK`).
    pub condition: String,
    /// The rule's enabled state (the sharp toggle's position).
    pub enabled: bool,
}

/// One frame of drawer data (the app builds it per frame from the engine
/// + notifier; the widget lays out, paints and reports hits).
#[derive(Debug, Clone)]
pub struct DrawerFrame<'a> {
    /// T9: the visible (non-snoozed) firing count — the header's count box.
    pub count: usize,
    /// The header right meta (`ENGINE OK · 5 RULES · SINK: NONE`).
    pub engine_meta: &'a str,
    /// ACTIVE rows: firing (crit first) → cooldown → dormant.
    pub active: &'a [ActiveRow],
    /// The ACTIVE column bottom note (sink state + notify policy).
    pub active_note: &'a str,
    /// RECENT HISTORY rows, newest first.
    pub history: &'a [HistoryRow],
    /// The history footnote (`NEWEST FIRST · CAPPED 200 · TIMES UTC`).
    pub history_note: &'a str,
    /// QUICK RULES rows (engine order).
    pub rules: &'a [RuleRow],
    /// The quick-rules footnote — or the action feedback (test/reload
    /// results land here, next to their buttons).
    pub rules_note: &'a str,
    /// The footer right readout: history events held.
    pub history_count: usize,
    /// The footer right readout: the ring capacity.
    pub history_cap: usize,
}

/// A drawer hit — the app dispatches these (ack bookkeeping, engine
/// toggles/reload, the sink test, the Settings rule editor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawerHit {
    /// The header `×` — close the drawer.
    Close,
    /// An ACK button on firing row `i` (index into [`DrawerFrame::active`]).
    Ack(usize),
    /// T9: the SNOOZE chip on firing row `i` — the app suppresses the
    /// instance for its window (the chip count + the firing stack yield).
    Snooze(usize),
    /// The on/off toggle on quick-rule row `i` (index into
    /// [`DrawerFrame::rules`]) — instant `set_enabled`.
    RuleToggle(usize),
    /// `SEND TEST ALERT` — the whole-pipeline sink verification (E19 §7).
    TestAlert,
    /// `RELOAD RULES` — re-merge the user `alerts.toml` (E19 §3.2).
    ReloadRules,
    /// The footer editor link — open the Settings rule editor section.
    OpenEditor,
}
