//! AL5/S3: the Settings rule editor — the `ALERT RULES` category of the
//! Settings shell's v4 left rail (the drawer's footer link opens it): the
//! aligned rule ledger table (RULE / METRIC / THRESHOLD / SEVERITY / ENABLED
//! — the heads share the cells' exact column anchors, the CRIT rows carry
//! the reserved `#c40606` dot, the sharp 32×16 toggle reports instant
//! `set_enabled`s), the pinned action band (`+ ADD RULE` white-filled +
//! `SEND TEST ALERT` / `RELOAD RULES` strokes + the honest rule-count
//! status) and the inline draft band (plain sharp threshold/hold inputs,
//! the metric selector dropdown, the `WARN | CRIT` segmented toggle, the
//! notify box, APPLY/DISCARD).
//!
//! The widget stays IO-free: every side effect leaves as a [`RuleAction`]
//! the app applies (engine calls + the `alerts.toml` upsert/reload). The
//! view's navigation rides the shell's 150px category rail (S2) — the old
//! `[GENERAL │ ALERT RULES]` header toggle is retired with it.
//!
//! This root owns the selection/draft state; [`render`] paints the table +
//! pinned band, [`draft`] the inline edit band and [`metric_popup`] the
//! metric selector's dropdown.

mod draft;
mod metric_popup;
pub(crate) mod render;
pub(crate) mod table;

pub use render::render_rules_editor;

use ott_core::alerts::{Metric, Op, Rule, RuleView, Scope, Severity, Threshold};

/// One action the rule editor requests from the app — the widget reports,
/// the app owns the engine calls and the `alerts.toml` IO.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleAction {
    /// The table row's sharp toggle → `set_enabled(id, enabled)`.
    SetEnabled(String, bool),
    /// The draft editor's APPLY → upsert into the user `alerts.toml` +
    /// live reload (the app persists + reloads; a failed write degrades to
    /// a session-only apply with honest feedback).
    Upsert(Rule),
    /// `SEND TEST ALERT` — the whole-pipeline sink verification (E19 §7).
    TestAlert,
    /// `RELOAD RULES` — re-merge the user `alerts.toml` (E19 §3.2).
    Reload,
}

/// S3: every [`Metric`] the draft band's selector offers, in declaration
/// order (the popup's row stack — a new metric variant joins the list here).
pub(crate) const METRICS: [Metric; 21] = [
    Metric::CpuUsagePct,
    Metric::CpuTempC,
    Metric::GpuUsagePct,
    Metric::GpuTempC,
    Metric::RamUsedPct,
    Metric::SwapUsedPct,
    Metric::DiskUsedPct,
    Metric::DiskBusyPct,
    Metric::NetUtilPct,
    Metric::PingUp,
    Metric::PingLatencyMs,
    Metric::BatterySocPct,
    Metric::CpuIowaitPct,
    Metric::LoadPerCore,
    Metric::CpuPressurePct,
    Metric::MemPressurePct,
    Metric::IoPressurePct,
    Metric::DiskInodesPct,
    Metric::NetErrRate,
    Metric::ZombieProcCount,
    Metric::DStateProcCount,
];

/// The rule editor's selection/draft state (widget-owned presentation
/// state — the app only reads it through the render entry).
#[derive(Debug, Default)]
pub struct RulesEditorState {
    /// The selected table row (`None` = no draft open).
    pub(super) selected: Option<usize>,
    /// The open draft (row edit or new-rule add).
    pub(super) draft: Option<RuleDraft>,
    /// S3: the table stack's scroll offset (the viewport clamps it into
    /// the stack's tail every frame — it shrinks under the draft band).
    pub table_scroll: f32,
    /// S3: the metric selector's dropdown open state (the draft band's
    /// metric box; the popup clamps + scrolls like the interface dropdown).
    pub metric_popup_open: bool,
    /// S3: the dropdown's row-stack scroll (the wheel over the open panel
    /// owns the rows while the table freezes behind it).
    pub metric_popup_scroll: f32,
}

/// The inline draft: the editable rule fields (op/scope stay fixed at open;
/// the editor edits the metric, threshold, holds, severity, notify, enabled
/// state and label; the message template round-trips untouched).
///
/// S3: the numeric fields ride string-backed typed buffers (the plain sharp
/// text inputs — direct typing, committed on the change frame; a bad buffer
/// keeps the last-good slot and flags the box) — the same discipline as the
/// form's [`super::NumericDrafts`].
#[derive(Debug, Clone)]
pub(super) struct RuleDraft {
    pub(super) id: String,
    pub(super) id_editable: bool,
    pub(super) metric: Metric,
    pub(super) op: Op,
    pub(super) scope: Scope,
    /// The typed threshold buffer (bool metrics read `TRUE`/`FALSE`).
    pub(super) threshold_text: String,
    /// The committed threshold slot (the buffer's last-good value).
    pub(super) threshold: f64,
    /// The typed debounce-hold buffer (seconds, bare number).
    pub(super) for_text: String,
    pub(super) for_seconds: f64,
    /// The typed re-fire suppression buffer (seconds, bare number).
    pub(super) cooldown_text: String,
    pub(super) cooldown_seconds: f64,
    pub(super) severity: Severity,
    pub(super) desktop_notify: bool,
    /// The rule's enabled state — round-tripped (an APPLY over a silenced
    /// rule keeps it silenced; only `+ ADD RULE` defaults to on).
    pub(super) enabled: bool,
    pub(super) label: String,
    pub(super) message: Option<String>,
}

impl RulesEditorState {
    /// Fresh state — no selection, no draft.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a draft editor is open (test seam + paint guard).
    pub fn draft_open(&self) -> bool {
        self.draft.is_some()
    }

    /// Click on table row `index`: selects it and opens its draft (clicking
    /// the selected row again closes the draft). The open metric dropdown
    /// never survives the selection change.
    pub fn toggle_row(&mut self, index: usize, view: &RuleView) {
        if self.selected == Some(index) {
            self.close();
            return;
        }
        self.selected = Some(index);
        self.close_metric_popup();
        self.draft = Some(RuleDraft::from_view(view));
    }

    /// `+ ADD RULE`: opens a new-rule draft over the first free
    /// `custom_N` id (numeric metrics only — bool rules stay TOML-authored).
    pub fn open_add(&mut self, views: &[RuleView]) {
        let mut n = 1;
        while views.iter().any(|v| v.id == format!("custom_{n}")) {
            n += 1;
        }
        self.selected = None;
        self.close_metric_popup();
        self.draft = Some(RuleDraft {
            id: format!("custom_{n}"),
            id_editable: true,
            metric: Metric::CpuUsagePct,
            op: Op::Ge,
            scope: Scope::Global,
            threshold_text: "90".to_owned(),
            threshold: 90.0,
            for_text: "30".to_owned(),
            for_seconds: 30.0,
            cooldown_text: "300".to_owned(),
            cooldown_seconds: 300.0,
            severity: Severity::Warn,
            desktop_notify: true,
            enabled: true,
            label: String::new(),
            message: None,
        });
    }

    /// Closes the draft (APPLY/DISCARD/row re-click) — the open metric
    /// dropdown never survives the band closing.
    pub fn close(&mut self) {
        self.selected = None;
        self.close_metric_popup();
        self.draft = None;
    }

    /// S3: closes the metric selector's dropdown and resets its scroll.
    fn close_metric_popup(&mut self) {
        self.metric_popup_open = false;
        self.metric_popup_scroll = 0.0;
    }

    /// S3: the metric selector's row click — adopts the metric. A bool
    /// metric adopts `==` (and vice versa: a numeric metric never keeps a
    /// `==`/`!=` op), and the threshold buffer re-seeds to the new metric's
    /// kind (`TRUE`/`FALSE` ↔ the trimmed number).
    pub fn pick_metric(&mut self, metric: Metric) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.metric.is_bool() != metric.is_bool() {
            draft.op = if metric.is_bool() { Op::Eq } else { Op::Ge };
        }
        draft.metric = metric;
        draft.threshold_text = seed_threshold(metric, draft.threshold);
    }

    /// S3: the `WARN | CRIT` segmented cell click — direct severity pick.
    pub fn set_severity(&mut self, severity: Severity) {
        if let Some(draft) = self.draft.as_mut() {
            draft.severity = severity;
        }
    }

    /// The band's enabled toggle — flips the draft's round-tripped state.
    pub fn toggle_enabled(&mut self) {
        if let Some(draft) = self.draft.as_mut() {
            draft.enabled = !draft.enabled;
        }
    }

    /// The notify toggle.
    pub fn toggle_notify(&mut self) {
        if let Some(draft) = self.draft.as_mut() {
            draft.desktop_notify = !draft.desktop_notify;
        }
    }

    /// S3: commits the typed threshold buffer — a value the metric's kind
    /// accepts (bool → `true`/`false` any case; numeric → a finite number
    /// ≥ 0) mirrors into the slot; a bad buffer keeps the last-good value
    /// (the box paints its invalid border — [`threshold_ok`](Self::threshold_ok)).
    pub fn commit_threshold(&mut self) {
        let value = self
            .draft
            .as_ref()
            .and_then(|d| parse_threshold(d.metric, &d.threshold_text));
        if let (Some(draft), Some(value)) = (self.draft.as_mut(), value) {
            draft.threshold = value;
        }
    }

    /// S3: commits the typed hold buffer (a finite number of seconds ≥ 0;
    /// a bad buffer keeps the last-good slot).
    pub fn commit_for(&mut self) {
        let value = self.draft.as_ref().and_then(|d| parse_secs(&d.for_text));
        if let (Some(draft), Some(value)) = (self.draft.as_mut(), value) {
            draft.for_seconds = value;
        }
    }

    /// S3: commits the typed suppression buffer (a finite number of seconds
    /// ≥ 0; a bad buffer keeps the last-good slot).
    pub fn commit_cooldown(&mut self) {
        let value = self
            .draft
            .as_ref()
            .and_then(|d| parse_secs(&d.cooldown_text));
        if let (Some(draft), Some(value)) = (self.draft.as_mut(), value) {
            draft.cooldown_seconds = value;
        }
    }

    /// S3: the typed threshold buffer's validity for the draft's metric kind
    /// (the box's `#c40606` invalid-border flag — checked WITHOUT committing,
    /// so the border reflects the buffer as typed).
    pub(super) fn threshold_ok(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|d| parse_threshold(d.metric, &d.threshold_text).is_some())
    }

    /// S3: the typed hold buffer's validity (a finite number of seconds ≥ 0).
    pub(super) fn for_ok(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|d| parse_secs(&d.for_text).is_some())
    }

    /// S3: the typed suppression buffer's validity (a finite number of
    /// seconds ≥ 0).
    pub(super) fn cooldown_ok(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|d| parse_secs(&d.cooldown_text).is_some())
    }

    /// APPLY: builds the rule (empty ids refuse — the caller surfaces the
    /// message); the message template round-trips untouched.
    pub(super) fn to_rule(&self) -> Option<Rule> {
        let draft = self.draft.as_ref()?;
        let id = draft.id.trim();
        if id.is_empty() {
            return None;
        }
        Some(Rule {
            id: id.to_owned(),
            metric: draft.metric,
            op: draft.op,
            threshold: if draft.metric.is_bool() {
                Threshold::B(draft.threshold >= 0.5)
            } else {
                Threshold::F(draft.threshold)
            },
            for_seconds: draft.for_seconds,
            cooldown_seconds: draft.cooldown_seconds,
            severity: draft.severity,
            desktop_notify: draft.desktop_notify,
            enabled: draft.enabled,
            label: if draft.label.trim().is_empty() {
                None
            } else {
                Some(draft.label.trim().to_owned())
            },
            scope: draft.scope,
            message: draft.message.clone(),
        })
    }
}

impl RuleDraft {
    /// The draft over an existing rule view (op/scope fixed; the message
    /// template rides through for the upsert round-trip).
    ///
    /// S1/P0: the rule's label is preserved — the view carries the
    /// *resolved* display label (explicit or auto-generated), so a label
    /// equal to the auto grammar means the rule carries no explicit label
    /// and the draft stays empty (APPLY keeps writing `label = none`
    /// instead of materializing the auto label into the user TOML).
    ///
    /// S3: the numeric buffers seed from the committed slots (integer-
    /// trimmed seconds; the threshold reads `TRUE`/`FALSE` for bool
    /// metrics).
    fn from_view(view: &RuleView) -> Self {
        let auto = auto_label(view.metric, view.severity);
        let label = if view.label.trim() == auto.trim() {
            String::new()
        } else {
            view.label.clone()
        };
        Self {
            id: view.id.clone(),
            id_editable: false,
            metric: view.metric,
            op: view.op,
            scope: view.scope,
            threshold_text: seed_threshold(view.metric, view.threshold.as_f64()),
            threshold: view.threshold.as_f64(),
            for_text: seed_secs(view.for_seconds),
            for_seconds: view.for_seconds,
            cooldown_text: seed_secs(view.cooldown_seconds),
            cooldown_seconds: view.cooldown_seconds,
            severity: view.severity,
            desktop_notify: view.desktop_notify,
            enabled: view.enabled,
            label,
            message: view.message.clone(),
        }
    }
}

/// S3: the threshold buffer's seed — `TRUE`/`FALSE` for bool metrics, the
/// integer-trimmed number for the rest.
fn seed_threshold(metric: Metric, threshold: f64) -> String {
    if metric.is_bool() {
        return if threshold >= 0.5 { "TRUE" } else { "FALSE" }.to_owned();
    }
    if threshold == threshold.trunc() && threshold.is_finite() {
        format!("{}", threshold as i64)
    } else {
        format!("{threshold}")
    }
}

/// S3: a seconds buffer's seed, integer-trimmed (`30` not `30.0` — the
/// committed slots may carry fractional hand-authored TOML holds).
fn seed_secs(secs: f64) -> String {
    if secs == secs.trunc() && secs.is_finite() {
        format!("{}", secs as i64)
    } else {
        format!("{secs}")
    }
}

/// S3: parses the typed threshold buffer for the metric's kind — bool →
/// `true`/`false`/`1`/`0` any case; numeric → a finite number ≥ 0. The
/// commits AND the invalid-border flags share this one grammar.
fn parse_threshold(metric: Metric, text: &str) -> Option<f64> {
    let text = text.trim();
    if metric.is_bool() {
        return match text.to_ascii_uppercase().as_str() {
            "TRUE" | "1" => Some(1.0),
            "FALSE" | "0" => Some(0.0),
            _ => None,
        };
    }
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// S3: parses a seconds buffer (a finite number of seconds ≥ 0 — the hold
/// and the suppression buffer share the grammar).
fn parse_secs(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// E19 §7's auto-label grammar (mirrors `Rule::label_or_auto` — the view
/// only carries the resolved string, so the draft needs the generator to
/// tell an explicit label apart from an auto-generated one).
fn auto_label(metric: Metric, severity: Severity) -> String {
    let word = if severity.is_crit() {
        "critical"
    } else {
        "warning"
    };
    format!("{} {}", metric.display_name(), word)
}
