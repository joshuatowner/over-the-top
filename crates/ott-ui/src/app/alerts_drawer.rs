//! P3 (v0.13.10 Part 2): the alerts drawer's app-side glue — the per-frame
//! event-feed derivation (the E19 §12 text grammar, the row builders in
//! [`super::alerts_rows`]), the ACK bookkeeping and the
//! [`alerts_drawer::DrawerHit`] dispatch. The drawer widget itself lives in
//! [`crate::widgets::alerts_drawer`] (the floating Var 4B card); this module
//! owns every string it paints and every side effect its hits trigger.
//!
//! Var 4B retires the Quick Rules column, the action buttons and the
//! sink/engine plumbing from the drawer — rules live in Settings only (the
//! `CONFIGURE RULES →` link hands off).

use std::time::SystemTime;

use eframe::egui::{self, Pos2, Rect};

use super::alerts_rows::{build_history_rows, firing_detail};
use super::OverTheTopApp;
use crate::{layout, widgets::alerts_drawer};
use alerts_drawer::{ActiveKind, ActiveRow, DrawerHit, HistoryRow};
use ott_core::alerts::Severity;

/// The drawer's per-frame owned data — the widget's [`DrawerFrame`] borrows
/// it for the paint pass; the hit dispatch reads the parallel key list back
/// out of it (the frame carries display strings only). The derived
/// `Default` doubles as the test seam for the dispatch paths that never
/// read the frame data (close / open-editor).
#[derive(Debug, Default)]
pub(super) struct DrawerData {
    /// The visible firing count — the header's count chip.
    pub(super) count: usize,
    /// The firing rows (crit first → warn), each carrying its badge kind.
    pub(super) active: Vec<ActiveRow>,
    /// Per ACTIVE row: the (rule id, scope) key — the ACK dispatch indexes
    /// into it (the row titles are display upper-case).
    pub(super) active_keys: Vec<(String, Option<String>)>,
    /// The RECENTLY CLEARED rows, newest first.
    pub(super) history: Vec<HistoryRow>,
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

    /// P3: the alerts drawer surface — painted right after the bar. The
    /// open drawer allocates a click-away absorber from the bar band's
    /// bottom edge to the screen bottom (no dimming — the bar band stays
    /// interactive), then paints the [`alerts_drawer`] card and dispatches
    /// its hits. Self-heal: any open shell or the bar turning off closes
    /// it.
    pub(super) fn paint_alerts_drawer(&mut self, ui: &mut egui::Ui) {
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
            count: data.count,
            active: &data.active,
            history: &data.history,
        };
        if let Some(hit) = alerts_drawer::paint_drawer(ui, &frame) {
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

    /// P3: the drawer frame derivation (E19 §12 grammar) — firing (crit
    /// first, ACK'd instances de-escalated to the dim badge) over the
    /// newest-first history ring. The Quick Rules / cooldown / dormant
    /// stories are retired from the drawer (Settings owns the rules).
    pub(super) fn build_drawer_data(&self) -> DrawerData {
        let now = SystemTime::now();
        let engine = &self.alert_engine;
        let firing = engine.active_alerts();
        let (active, active_keys) = self.build_firing_rows(&firing, now);
        DrawerData {
            count: firing.len(),
            active,
            active_keys,
            history: build_history_rows(&engine.recent_history()),
        }
    }

    /// The firing rows (crit first → warn; ACK'd instances de-escalate to
    /// the dim `FiringAcked` kind) + their (rule, scope) ACK keys, each row
    /// carrying its `MM:SS` firing duration.
    fn build_firing_rows(
        &self,
        firing: &[ott_core::alerts::ActiveAlert],
        now: SystemTime,
    ) -> (Vec<ActiveRow>, Vec<(String, Option<String>)>) {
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
                let age = now.duration_since(alert.started_at).unwrap_or_default();
                active.push(ActiveRow {
                    kind,
                    title: alert.rule_id.to_uppercase(),
                    detail: firing_detail(alert),
                    duration: format!("{:02}:{:02}", age.as_secs() / 60, age.as_secs() % 60),
                });
                keys.push((alert.rule_id.clone(), alert.scope.clone()));
            }
        }
        (active, keys)
    }

    /// P3: the drawer hit dispatch — the ACK bookkeeping and the Settings
    /// rule-editor hand-off (the Quick Rules / sink / reload plumbing died
    /// with Var 4B; Settings owns those actions).
    pub(super) fn dispatch_drawer_hit(&mut self, hit: DrawerHit, data: &DrawerData) {
        match hit {
            DrawerHit::Close => self.alerts_drawer_open = false,
            DrawerHit::Ack(i) => {
                if let Some(key) = data.active_keys.get(i) {
                    self.acked_alerts.insert(key.clone());
                }
            }
            DrawerHit::OpenEditor => {
                // The footer link hands off to the Settings rule-editor
                // section (the drawer yields its slot like every shell).
                self.alerts_drawer_open = false;
                self.overlays.sysinfo_open = false;
                self.overlays.settings.set_rules_mode(true);
                self.overlays.settings_open = true;
            }
        }
    }

    /// AL5: the whole-pipeline sink verification (E19 §7 — iStat-style):
    /// the Settings rule editor's test action shares it; the returned line
    /// lands in the caller's feedback slot.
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
    /// Settings rule editor.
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
