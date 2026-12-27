//! AL5: the alerts drawer's app-side glue — the per-frame frame derivation
//! (the E19 §12 text grammar, like [`super::alerts`]' bar pills), the ACK
//! bookkeeping, the [`alerts_drawer::DrawerHit`] dispatch and the Settings
//! rule-editor hand-off. The drawer widget itself lives in
//! [`crate::widgets::alerts_drawer`]; this module owns every string it
//! paints and every side effect its hits trigger.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Pos2, Rect};

use super::alerts_pills::{fmt_pill_value, pill_subject};
use super::OverTheTopApp;
use crate::{layout, widgets::alerts_drawer};
use alerts_drawer::{ActiveKind, ActiveRow, DrawerHit, HistoryGlyph, HistoryRow, RuleRow};
use ott_core::alerts::{AlertEvent, MetricValue, Severity};

/// The drawer's per-frame owned data — the widget's [`DrawerFrame`] borrows
/// it for the paint pass; the hit dispatch reads the parallel key/id lists
/// back out of it (the frame carries display strings only). The derived
/// `Default` doubles as the test seam for the dispatch paths that never
/// read the frame data (test/reload/close/open-editor).
#[derive(Debug, Default)]
pub(super) struct DrawerData {
    /// The header right meta (`ENGINE OK · 4 RULES · SINK: NONE`).
    pub(super) engine_meta: String,
    /// The ACTIVE rows (firing crit first → cooldown → dormant).
    pub(super) active: Vec<ActiveRow>,
    /// Per ACTIVE row: the (rule id, scope) key — the ACK dispatch indexes
    /// into it (the row titles are display upper-case).
    pub(super) active_keys: Vec<(String, Option<String>)>,
    /// The ACTIVE column's bottom note (sink state + notify policy).
    pub(super) active_note: String,
    /// The RECENT HISTORY rows, newest first.
    pub(super) history: Vec<HistoryRow>,
    /// The history footnote (cap + UTC honesty).
    pub(super) history_note: String,
    /// The QUICK RULES rows (engine order).
    pub(super) rules: Vec<RuleRow>,
    /// Per QUICK RULES row: the rule's real (lower-case) id — the toggle
    /// dispatch feeds `set_enabled`.
    pub(super) rule_ids: Vec<String>,
    /// The quick-rules footnote — or the transient action feedback.
    pub(super) rules_note: String,
    /// The footer readout: history events held / ring capacity.
    pub(super) history_count: usize,
    pub(super) history_cap: usize,
}

impl OverTheTopApp {
    /// `true` when any detail shell / modal owns the overlay slot (the
    /// drawer yields to all of them — the T35 slot contract).
    pub(super) fn any_shell_open(&self) -> bool {
        self.overlays.process_detail.is_some()
            || self.overlays.file_usage.is_some()
            || self.overlays.global_net_open
            || self.overlays.sysinfo_open
            || self.overlays.settings_open
            || self.overlays.disk_detail.is_some()
    }

    /// AL5: the alerts drawer surface — painted right after the bar. The
    /// open drawer allocates a click-away absorber from the bar band's
    /// bottom edge to the screen bottom (no dimming — the bar band stays
    /// interactive), then paints the [`alerts_drawer`] widget and dispatches
    /// its hits. Self-heal: any open shell or the bar turning off closes it.
    /// `panels` is the live layout's panel rects — the drawer's left edge
    /// seats on their nearest boundary (AD-4).
    pub(super) fn paint_alerts_drawer(
        &mut self,
        ui: &mut egui::Ui,
        panels: &[(layout::Panel, Rect)],
    ) {
        if self.alerts_drawer_open && (!self.config.alerts_bar_enabled || self.any_shell_open()) {
            self.alerts_drawer_open = false;
        }
        if !self.alerts_drawer_open {
            return;
        }
        // `Esc` closes the drawer — but only while no shell owns the slot
        // (the shells' own `Esc` handling stays untouched).
        if !self.any_shell_open() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.alerts_drawer_open = false;
            return;
        }
        let screen = ui.max_rect();
        // The click-away absorber: everything below the bar band swallows
        // clicks while the drawer is open (the drawer's own widgets are
        // allocated after it, so they win the hit test).
        let absorber =
            Rect::from_min_max(Pos2::new(screen.min.x, layout::TOP_BAR_HEIGHT), screen.max);
        ui.allocate_rect(absorber, egui::Sense::click());
        self.prune_acked_alerts();
        let data = self.build_drawer_data();
        let frame = alerts_drawer::DrawerFrame {
            engine_meta: &data.engine_meta,
            active: &data.active,
            active_note: &data.active_note,
            history: &data.history,
            history_note: &data.history_note,
            rules: &data.rules,
            rules_note: &data.rules_note,
            history_count: data.history_count,
            history_cap: data.history_cap,
        };
        if let Some(hit) = alerts_drawer::paint_drawer(ui, &frame, panels) {
            self.dispatch_drawer_hit(hit, &data);
        }
    }

    /// AL5: the ACK bookkeeping prune — keys whose instance resolved (or
    /// was disabled/removed) drop out, so a re-fire shows unacked again.
    pub(super) fn prune_acked_alerts(&mut self) {
        let active: std::collections::HashSet<(String, Option<String>)> = self
            .alert_engine
            .active_alerts()
            .iter()
            .map(|a| (a.rule_id.clone(), a.scope.clone()))
            .collect();
        self.acked_alerts.retain(|key| active.contains(key));
    }

    /// AL5: the drawer frame derivation (E19 §12 grammar) — firing (crit
    /// first, ACK'd instances de-escalated), cooldown, dormant; the history
    /// ring newest-first with UTC stamps; the live rule ledger.
    pub(super) fn build_drawer_data(&self) -> DrawerData {
        let now = SystemTime::now();
        let engine = &self.alert_engine;
        let firing = engine.active_alerts();
        let history = engine.recent_history();
        let (mut active, active_keys) = self.build_firing_rows(&firing, now);
        let (cooldown_rows, cooldown_ids) = self.build_cooldown_rows(&firing, &history, now);
        active.extend(cooldown_rows);
        active.extend(self.build_dormant_rows(engine, &cooldown_ids));
        let history_rows = build_history_rows(&history);
        let rule_ids: Vec<String> = engine.rules_view().iter().map(|v| v.id.clone()).collect();
        let rules: Vec<RuleRow> = engine
            .rules_view()
            .iter()
            .map(|view| RuleRow {
                id: view.id.to_uppercase(),
                condition: view.condition_text(),
                enabled: view.enabled,
            })
            .collect();
        let sink_ready = self.notifier.available();
        const DEFAULT_NOTE: &str = "USER FILE MERGES BY ID ·\nTOGGLES SAVE INSTANTLY";
        let rules_note = self.drawer_rule_note.clone();
        DrawerData {
            engine_meta: format!(
                "ENGINE {} · {} RULES · SINK: {}",
                if engine.warnings().is_empty() {
                    "OK"
                } else {
                    "DEGRADED"
                },
                rules.len(),
                if sink_ready { "XDG DBUS" } else { "NONE" },
            ),
            active,
            active_keys,
            active_note: format!(
                "DESKTOP SINK: {} — {}\n1 NOTIFICATION PER FIRE · NO REPEATS",
                if sink_ready { "XDG DBUS" } else { "NONE" },
                if sink_ready { "READY" } else { "IN-APP ONLY" },
            ),
            history: history_rows,
            history_note: format!(
                "NEWEST FIRST · CAPPED {} · TIMES UTC\nIN-MEMORY — RESETS ON RESTART",
                engine.history_cap()
            ),
            rules,
            rule_ids,
            rules_note: rules_note.unwrap_or_else(|| DEFAULT_NOTE.into()),
            history_count: history.len(),
            history_cap: engine.history_cap(),
        }
    }

    /// The firing rows (crit first → warn; ACK'd instances de-escalate to
    /// the quiet `FiringAcked` kind) + their (rule, scope) ACK keys.
    fn build_firing_rows(
        &self,
        firing: &[ott_core::alerts::ActiveAlert],
        now: SystemTime,
    ) -> (Vec<ActiveRow>, Vec<(String, Option<String>)>) {
        let engine = &self.alert_engine;
        let (mut active, mut keys) = (Vec::new(), Vec::new());
        for severity in [Severity::Crit, Severity::Warn] {
            for alert in firing.iter().filter(|a| a.severity == severity) {
                let acked = self
                    .acked_alerts
                    .contains(&(alert.rule_id.clone(), alert.scope.clone()));
                let kind = if acked {
                    ActiveKind::FiringAcked
                } else if severity.is_crit() {
                    ActiveKind::FiringCrit
                } else {
                    ActiveKind::FiringWarn
                };
                let subject = pill_subject(alert.scope.as_deref(), alert.metric);
                let detail = if alert.metric.is_bool() {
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
                };
                let age = now.duration_since(alert.started_at).unwrap_or_default();
                let status_meta = engine
                    .rule(&alert.rule_id)
                    .map(|rule| {
                        format!(
                            "· FOR {}S · {}",
                            fmt_pill_value(rule.for_seconds),
                            severity.as_str().to_uppercase()
                        )
                    })
                    .unwrap_or_default();
                active.push(ActiveRow {
                    kind,
                    title: alert.rule_id.to_uppercase(),
                    detail,
                    status: format!("FIRING {:02}:{:02}", age.as_secs() / 60, age.as_secs() % 60),
                    status_meta,
                });
                keys.push((alert.rule_id.clone(), alert.scope.clone()));
            }
        }
        (active, keys)
    }

    /// The cooldown rows: the latest `Resolved` per (rule, scope) while its
    /// suppression window is still open and it has not fired again (the
    /// bar's cooldown grammar, per-instance) + the rows' rule ids (the
    /// dormant pass skips them).
    fn build_cooldown_rows<'a>(
        &self,
        firing: &[ott_core::alerts::ActiveAlert],
        history: &'a [AlertEvent],
        now: SystemTime,
    ) -> (Vec<ActiveRow>, Vec<&'a str>) {
        let engine = &self.alert_engine;
        let mut latest: Vec<(&str, Option<&str>, SystemTime)> = Vec::new();
        for event in history {
            let AlertEvent::Resolved {
                rule_id, scope, at, ..
            } = event
            else {
                continue;
            };
            match latest
                .iter_mut()
                .find(|(id, sc, _)| *id == rule_id && *sc == scope.as_deref())
            {
                Some(entry) => entry.2 = *at,
                None => latest.push((rule_id, scope.as_deref(), *at)),
            }
        }
        let mut rows = Vec::new();
        let mut ids = Vec::new();
        for (rule_id, scope, at) in latest {
            let Some(rule) = engine.rule(rule_id) else {
                continue;
            };
            if firing
                .iter()
                .any(|a| a.rule_id == rule_id && a.scope.as_deref() == scope)
            {
                continue;
            }
            let until = at + Duration::from_secs_f64(rule.cooldown_seconds.max(0.0));
            let Some(remaining) = until.duration_since(now).ok() else {
                continue;
            };
            let secs = remaining.as_secs();
            let resolved_ago = now.duration_since(at).unwrap_or_default().as_secs();
            rows.push(ActiveRow {
                kind: ActiveKind::Cooldown,
                title: rule_id.to_uppercase(),
                detail: format!(
                    "{} · RESOLVED {resolved_ago}S AGO",
                    pill_subject(scope, rule.metric)
                ),
                status: format!(
                    "COOLDOWN {}:{:02} · RE-FIRE SUPPRESSED",
                    secs / 60,
                    secs % 60
                ),
                status_meta: String::new(),
            });
            ids.push(rule_id);
        }
        (rows, ids)
    }

    /// The dormant rows: enabled global rules whose metric reads
    /// Unavailable in the last built snapshot (the bar's dormant story,
    /// per-row; scoped rules with no live instance simply carry no row —
    /// honesty).
    fn build_dormant_rows(
        &self,
        engine: &ott_core::alerts::AlertEngine,
        cooldown_ids: &[&str],
    ) -> Vec<ActiveRow> {
        let Some(snapshot) = self.last_metric_snapshot.as_ref() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for view in engine.rules_view() {
            if view.scope != ott_core::alerts::Scope::Global
                || !view.enabled
                || view.firing
                || cooldown_ids.contains(&view.id.as_str())
            {
                continue;
            }
            let dormant = snapshot
                .get(view.metric, None)
                .is_some_and(|value| *value == MetricValue::Unavailable);
            if dormant {
                rows.push(ActiveRow {
                    kind: ActiveKind::Dormant,
                    title: view.id.to_uppercase(),
                    detail: format!("{} · METRIC UNAVAILABLE", pill_subject(None, view.metric)),
                    status: "STATE DORMANT — NEVER FIRES".to_owned(),
                    status_meta: String::new(),
                });
            }
        }
        rows
    }

    /// AL5: the drawer hit dispatch — ACK bookkeeping, instant engine
    /// toggles, the sink test + the rules reload (with honest feedback in
    /// the quick-rules note slot) and the Settings rule-editor hand-off.
    pub(super) fn dispatch_drawer_hit(&mut self, hit: DrawerHit, data: &DrawerData) {
        match hit {
            DrawerHit::Close => self.alerts_drawer_open = false,
            DrawerHit::Ack(i) => {
                if let Some(key) = data.active_keys.get(i) {
                    self.acked_alerts.insert(key.clone());
                }
            }
            DrawerHit::RuleToggle(i) => {
                if let (Some(row), Some(id)) = (data.rules.get(i), data.rule_ids.get(i)) {
                    self.alert_engine.set_enabled(id, !row.enabled);
                }
            }
            DrawerHit::TestAlert => {
                self.drawer_rule_note = Some(self.run_test_alert());
            }
            DrawerHit::ReloadRules => {
                self.drawer_rule_note = Some(self.run_reload_rules());
            }
            DrawerHit::OpenEditor => {
                // The footer link hands off to the Settings rule-editor
                // section (the drawer yields its slot like every shell).
                self.alerts_drawer_open = false;
                self.overlays.sysinfo_open = false;
                self.overlays.settings.rules_mode = true;
                self.overlays.settings_open = true;
            }
        }
    }

    /// AL5: the whole-pipeline sink verification (E19 §7 — iStat-style):
    /// the drawer's `SEND TEST ALERT` and the Settings rule editor share
    /// it; the returned line lands in the caller's feedback slot.
    pub(super) fn run_test_alert(&self) -> String {
        if !self.notifier.available() {
            return "NO DESKTOP SINK · TEST ALERT NOT DELIVERED".to_owned();
        }
        match self.notifier.send_test_alert() {
            Ok(()) => "TEST ALERT SENT — CHECK YOUR DESKTOP".to_owned(),
            Err(err) => format!("TEST ALERT FAILED — {err}"),
        }
    }

    /// AL5: the rules reload (E19 §3.2 — re-merge the user `alerts.toml`
    /// over the bundled defaults, live instances rehomed): shared by the
    /// drawer's `RELOAD RULES` and the Settings rule editor.
    pub(super) fn run_reload_rules(&mut self) -> String {
        let user =
            ott_core::alerts::user_rules_path().and_then(|path| std::fs::read_to_string(path).ok());
        self.alert_engine.reload(user.as_deref());
        let warnings = self.alert_engine.warnings().len();
        if warnings == 0 {
            format!(
                "RULES RELOADED · {} RULES",
                self.alert_engine.rules_view().len()
            )
        } else {
            format!("RULES RELOADED · {warnings} WARNINGS")
        }
    }

    /// AL5: the Settings rule editor's action dispatch — the widget stays
    /// pure (it reports [`RuleAction`](crate::widgets::settings::RuleAction)s;
    /// the app owns the engine calls and the `alerts.toml` IO).
    pub(super) fn apply_rule_action(&mut self, action: crate::widgets::settings::RuleAction) {
        use crate::widgets::settings::RuleAction;
        match action {
            RuleAction::SetEnabled(id, enabled) => {
                self.alert_engine.set_enabled(&id, enabled);
            }
            RuleAction::Upsert(rule) => {
                // Persist to the user `alerts.toml` (degraded, never
                // fatal: an unwritable path applies for the session only)
                // and re-merge live.
                let path = ott_core::alerts::user_rules_path();
                let existing = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
                match ott_core::alerts::upsert_user_rule(existing.as_deref(), &rule) {
                    Ok(text) => {
                        let saved = path
                            .as_ref()
                            .is_some_and(|p| std::fs::write(p, &text).is_ok());
                        self.alert_engine.reload(Some(&text));
                        self.overlays.settings.rule_status = Some(if saved {
                            format!("RULE '{}' SAVED TO ALERTS.TOML", rule.id)
                        } else {
                            format!(
                                "RULE '{}' APPLIED — ALERTS.TOML NOT WRITABLE (SESSION ONLY)",
                                rule.id
                            )
                        });
                    }
                    Err(err) => {
                        self.overlays.settings.rule_status = Some(err.to_uppercase());
                    }
                }
            }
            RuleAction::TestAlert => {
                self.overlays.settings.rule_status = Some(self.run_test_alert());
            }
            RuleAction::Reload => {
                self.overlays.settings.rule_status = Some(self.run_reload_rules());
            }
        }
    }
}

/// AL5: the history ring rows, newest first (the app reverses the ring —
/// the engine's ring is chronological) with UTC stamps + the sharp-glyph
/// kinds (filled red = fired crit, filled sub = fired warn, hollow =
/// resolved).
fn build_history_rows(history: &[AlertEvent]) -> Vec<HistoryRow> {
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
