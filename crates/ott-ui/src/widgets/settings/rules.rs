//! AL5: the Settings rule editor — the `[GENERAL │ ALERT RULES]` section of
//! the Settings shell (the drawer's footer link opens it): the live rule
//! ledger table (firing LED + id + condition + severity + notify + the sharp
//! on/off toggle → instant `set_enabled`), the `+ ADD RULE` / `SEND TEST
//! ALERT` / `RELOAD RULES` action band and the inline draft editor
//! (threshold/for/cooldown steppers, severity cycle, notify toggle, label
//! `TextEdit`, APPLY/DISCARD) in the D3 control grammar.
//!
//! The widget stays IO-free: every side effect leaves as a [`RuleAction`]
//! the app applies (engine calls + the `alerts.toml` upsert/reload). The
//! section toggle rides the shared P0.1 `header_slots` grammar (the
//! file-usage `[SUNBURST │ TREEMAP]` pattern).
//!
//! This root owns the selection/draft state; [`render`] paints the flow and
//! [`draft`] owns the draft band's grammar.

mod draft;
mod render;

pub use render::{paint_section_toggle, render_rules_editor};

use ott_core::alerts::{Metric, Op, Rule, RuleView, Scope, Severity, Threshold};

/// The section toggle's cell labels (P0.1 `segmented_toggle` grammar).
pub const SECTIONS: [&str; 2] = ["GENERAL", "ALERT RULES"];
/// The toggle's reserved actions-slot width + height.
pub(crate) const TOGGLE_W: f32 = 180.0;
pub(crate) const TOGGLE_H: f32 = 22.0;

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

/// The rule editor's selection/draft state (widget-owned presentation
/// state — the app only reads it through the render entry).
#[derive(Debug, Default)]
pub struct RulesEditorState {
    /// The selected table row (`None` = no draft open).
    pub(super) selected: Option<usize>,
    /// The open draft (row edit or new-rule add).
    pub(super) draft: Option<RuleDraft>,
}

/// The inline draft: the editable rule fields (metric/op/scope are fixed at
/// open — the editor edits thresholds, holds, severity, notify and label;
/// the message template round-trips untouched).
#[derive(Debug, Clone)]
pub(super) struct RuleDraft {
    pub(super) id: String,
    pub(super) id_editable: bool,
    pub(super) metric: Metric,
    pub(super) op: Op,
    pub(super) scope: Scope,
    pub(super) threshold: f64,
    pub(super) for_seconds: f64,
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
    /// the selected row again closes the draft).
    pub fn toggle_row(&mut self, index: usize, view: &RuleView) {
        if self.selected == Some(index) {
            self.close();
            return;
        }
        self.selected = Some(index);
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
        self.draft = Some(RuleDraft {
            id: format!("custom_{n}"),
            id_editable: true,
            metric: Metric::CpuUsagePct,
            op: Op::Ge,
            scope: Scope::Global,
            threshold: 90.0,
            for_seconds: 30.0,
            cooldown_seconds: 300.0,
            severity: Severity::Warn,
            desktop_notify: true,
            enabled: true,
            label: String::new(),
            message: None,
        });
    }

    /// Closes the draft (APPLY/DISCARD/row re-click).
    pub fn close(&mut self) {
        self.selected = None;
        self.draft = None;
    }

    /// The threshold stepper: bool metrics flip (`0.0` ↔ `1.0`), numeric
    /// ones nudge ±`delta` clamped to 0–100.
    pub fn step_threshold(&mut self, delta: f64) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.metric.is_bool() {
            draft.threshold = 1.0 - draft.threshold;
        } else {
            draft.threshold = (draft.threshold + delta).clamp(0.0, 100.0);
        }
    }

    /// The debounce-hold stepper (±5s, clamped 0–600s).
    pub fn step_for(&mut self, delta: f64) {
        if let Some(draft) = self.draft.as_mut() {
            draft.for_seconds = (draft.for_seconds + delta).clamp(0.0, 600.0);
        }
    }

    /// The re-fire suppression stepper (±60s, clamped 0–24h).
    pub fn step_cooldown(&mut self, delta: f64) {
        if let Some(draft) = self.draft.as_mut() {
            draft.cooldown_seconds = (draft.cooldown_seconds + delta).clamp(0.0, 86_400.0);
        }
    }

    /// The severity cycle: warn → crit → warn.
    pub fn cycle_severity(&mut self) {
        if let Some(draft) = self.draft.as_mut() {
            draft.severity = if draft.severity.is_crit() {
                Severity::Warn
            } else {
                Severity::Crit
            };
        }
    }

    /// The notify toggle.
    pub fn toggle_notify(&mut self) {
        if let Some(draft) = self.draft.as_mut() {
            draft.desktop_notify = !draft.desktop_notify;
        }
    }

    /// The draft's threshold readout (`90%` / `TRUE` — integer-trimmed).
    pub(super) fn threshold_text(draft: &RuleDraft) -> String {
        if draft.metric.is_bool() {
            return if draft.threshold >= 0.5 {
                "TRUE"
            } else {
                "FALSE"
            }
            .to_owned();
        }
        let value = if draft.threshold == draft.threshold.trunc() {
            format!("{}", draft.threshold as i64)
        } else {
            format!("{:.1}", draft.threshold)
        };
        format!("{value}{}", draft.metric.unit())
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
    /// The draft over an existing rule view (metric/op/scope fixed; the
    /// message template rides through for the upsert round-trip).
    fn from_view(view: &RuleView) -> Self {
        Self {
            id: view.id.clone(),
            id_editable: false,
            metric: view.metric,
            op: view.op,
            scope: view.scope,
            threshold: view.threshold.as_f64(),
            for_seconds: view.for_seconds,
            cooldown_seconds: view.cooldown_seconds,
            severity: view.severity,
            desktop_notify: view.desktop_notify,
            enabled: view.enabled,
            label: String::new(),
            message: view.message.clone(),
        }
    }
}
