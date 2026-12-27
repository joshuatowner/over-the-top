//! AL4: the alerts wiring for the dashboard — the per-frame engine tick
//! and sink dispatch, the [`MetricSnapshot`] construction (E19 §2.1), the
//! bar frame derivation (E19 §12), the `Alt+A` toggle + best-effort
//! persistence. The bar widget itself lives in [`crate::widgets::alerts_bar`];
//! this module is the app-side glue between the frame telemetry and the
//! engine. Red discipline: `#c40606` fires strictly inside the bar/drawer
//! firing indicators — dashboard panels stay borderless.

use std::time::{Duration, Instant, SystemTime};

use eframe::egui;

use super::OverTheTopApp;
use crate::widgets::net_status::{BadgeOutcome, BadgeState};
use crate::{layout, widgets::alerts_bar};
use ott_core::alerts::{
    ActiveAlert, AlertEngine, AlertEvent, Metric, MetricSnapshot, MetricValue, Scope, Severity,
};

impl OverTheTopApp {
    /// AL4: the startup engine — the bundled defaults merged with the user
    /// `alerts.toml` overlay (E19 §3); a missing/unparseable overlay keeps
    /// the defaults (the loader degrades, never fatal).
    pub(super) fn build_alert_engine() -> AlertEngine {
        let user =
            ott_core::alerts::user_rules_path().and_then(|path| std::fs::read_to_string(path).ok());
        AlertEngine::with_user(user.as_deref())
    }

    /// AL4: the notification sink — the rate-limited desktop D-Bus
    /// notifier under the `desktop-notify` feature (its one-shot server
    /// probe degrades to a silent no-op on headless hosts),
    /// [`ott_core::alerts::NoopNotifier`] otherwise (the default build
    /// stays zero-D-Bus).
    pub(super) fn build_notifier() -> Box<dyn ott_core::alerts::AlertNotifier> {
        #[cfg(feature = "desktop-notify")]
        {
            Box::new(ott_core::alerts::RateLimitedNotifier::new(
                ott_core::alerts::DesktopNotifier::new(),
            ))
        }
        #[cfg(not(feature = "desktop-notify"))]
        {
            Box::new(ott_core::alerts::NoopNotifier)
        }
    }

    /// AL4: one engine tick per frame — build the metric snapshot from the
    /// frame's telemetry, advance the state machine, and deliver every
    /// `Fired` transition to the sink (E19 §7: only `Fired` delivers;
    /// `Resolved` is UI/sink-silent).
    pub(super) fn tick_alerts(&mut self, snapshot: &ott_core::SystemSnapshot) {
        let metric = self.build_metric_snapshot(snapshot);
        let events = self.alert_engine.tick(&metric, Instant::now());
        self.last_metric_snapshot = Some(metric);
        for event in &events {
            let AlertEvent::Fired { rule_id, .. } = event else {
                continue;
            };
            // The sink glue: `from_fired` renders off the rule's own
            // label/message — the events carry only the id.
            let Some(rule) = self.alert_engine.rule(rule_id) else {
                continue;
            };
            let spec = ott_core::alerts::NotificationSpec::from_fired(event, rule);
            let _ = self.notifier.send(&spec);
        }
    }

    /// AL4: the per-frame [`MetricSnapshot`] (E19 §2.1 input contract) —
    /// every rule's metric mapped from the frame's telemetry;
    /// `Unavailable` wherever the reading is missing (the rule stays
    /// dormant — no false alarms on sensorless machines/desktops).
    pub(super) fn build_metric_snapshot(
        &self,
        snapshot: &ott_core::SystemSnapshot,
    ) -> MetricSnapshot {
        let mut out = MetricSnapshot::new();
        // CPU: the snapshot's usage is 0..=1 → percent; the temp sensor
        // reading degrades to Unavailable (no false CPU-temp alerts).
        out.set(
            Metric::CpuUsagePct,
            MetricValue::F(f64::from(snapshot.cpu.overall) * 100.0),
        );
        out.set(
            Metric::CpuTempC,
            snapshot
                .cpu
                .temp
                .celsius()
                .map_or(MetricValue::Unavailable, |c| MetricValue::F(f64::from(c))),
        );
        // GPU: the VRAM sample carries usage; no GPU temp sensor exists in
        // v1's snapshot (permanently dormant — no false GPU alerts).
        out.set(
            Metric::GpuUsagePct,
            self.gpu_snapshot
                .as_ref()
                .map_or(MetricValue::Unavailable, |gpu| {
                    MetricValue::F(f64::from(gpu.gpu_usage))
                }),
        );
        out.set(Metric::GpuTempC, MetricValue::Unavailable);
        // RAM / swap: percent of total (a zero total reads Unavailable —
        // the rule never fires on a bogus denominator).
        let mem = &snapshot.memory;
        out.set(
            Metric::RamUsedPct,
            if mem.total > 0 {
                MetricValue::F(mem.used as f64 / mem.total as f64 * 100.0)
            } else {
                MetricValue::Unavailable
            },
        );
        out.set(
            Metric::SwapUsedPct,
            if mem.swap_total > 0 {
                MetricValue::F(mem.swap_used as f64 / mem.swap_total as f64 * 100.0)
            } else {
                MetricValue::Unavailable
            },
        );
        // Disk: one scoped row per partition (scope = the device label —
        // `PartitionInfo` carries no mount field).
        for part in &self.disk_partitions {
            out.set_scoped(
                Metric::DiskUsedPct,
                &part.label,
                MetricValue::F(f64::from(part.usage_percent)),
            );
        }
        // SA3 Group A: the busy rows ride the 1 Hz I/O tracker's own device
        // set (scope = the device name — the same key space as the usage
        // rows); an unsampled tracker stays empty (dormant).
        for name in self.disk_io.devices() {
            if let Some(sample) = self.disk_io.latest(name) {
                out.set_scoped(Metric::DiskBusyPct, name, MetricValue::F(sample.busy_pct));
            }
        }
        // SA3 Group A: the link-utilization row — the busier direction's
        // rate against the detected link speed (helper: unknown link speed
        // reads Unavailable, Glances parity).
        out.set(Metric::NetUtilPct, self.net_util_value());
        // Ping: the badge is the probe's UI mirror — `Pending` (nothing
        // reported yet) and `Unavailable` (UN1: the probe could not run at
        // all) both read `Unavailable`, so the rule stays dormant instead
        // of firing a false up/down; the rule's scope key is the
        // configured target.
        let ping = self.net_status.ping();
        out.set_scoped(
            Metric::PingUp,
            &self.config.ping_target,
            match ping.outcome() {
                BadgeOutcome::Pending | BadgeOutcome::Unavailable => MetricValue::Unavailable,
                BadgeOutcome::Ok => MetricValue::B(true),
                BadgeOutcome::Err => MetricValue::B(false),
            },
        );
        // SA3: the latency row rides the badge's carried measurement,
        // scoped by the same target — every non-`Ok` outcome reads
        // Unavailable (dormant — never a fabricated latency).
        out.set_scoped(
            Metric::PingLatencyMs,
            &self.config.ping_target,
            ping_latency_value(ping),
        );
        // Battery: desktops read Unavailable (E06 parity — dormant).
        out.set(
            Metric::BatterySocPct,
            self.battery_snapshot
                .as_ref()
                .map_or(MetricValue::Unavailable, |b| {
                    MetricValue::F(f64::from(b.soc_pct))
                }),
        );
        out
    }

    /// SA3: the network-utilization value — the busier direction's byte
    /// rate against the detected link speed (`bps·8 ÷ (Mb/s·10⁶) × 100`,
    /// the Glances ratio shape); unknown or zero link speed (virtual
    /// interfaces, no sample yet) reads Unavailable — dormant, exactly
    /// like Glances' "no bit-rate alert without detected speed".
    fn net_util_value(&self) -> MetricValue {
        let Some(mbps) = self.network.link_info().0.filter(|mbps| *mbps > 0) else {
            return MetricValue::Unavailable;
        };
        let (up, down) = self.network.rates();
        MetricValue::F(up.max(down) * 8.0 / (mbps as f64 * 1e6) * 100.0)
    }

    // ── Bar frame derivation (E19 §12) ────────────────────────────────────

    /// AL4: the bar's ticker pills — firing (crit first, then warn), then
    /// cooldown (the latest `Resolved` per instance while the suppression
    /// window is open), then dormant (enabled global rules whose metric
    /// reads `Unavailable`). The app owns the text grammar; the widget
    /// lays out and paints.
    pub(super) fn build_bar_pills(&self) -> Vec<alerts_bar::BarPill> {
        let mut pills = Vec::new();
        let now = SystemTime::now();
        let firing = self.alert_engine.active_alerts();
        for severity in [Severity::Crit, Severity::Warn] {
            for alert in firing.iter().filter(|a| a.severity == severity) {
                pills.push(alerts_bar::BarPill {
                    kind: if severity == Severity::Crit {
                        alerts_bar::PillKind::FiringCrit
                    } else {
                        alerts_bar::PillKind::FiringWarn
                    },
                    label: self.firing_pill_label(alert, now),
                });
            }
        }
        pills.extend(self.cooldown_pills(&firing, now));
        pills.extend(self.dormant_pills());
        pills
    }

    /// AL4: the firing pill grammar (E19 §12 / the refined mock):
    /// `CRIT SDB2 94% · 04:12` — severity + subject (the scope uppercased,
    /// else the metric's short name) + the live readout (bool metrics
    /// carry no value) + the firing age.
    fn firing_pill_label(&self, alert: &ActiveAlert, now: SystemTime) -> String {
        let severity = if alert.severity == Severity::Crit {
            "CRIT"
        } else {
            "WARN"
        };
        let subject = pill_subject(alert.scope.as_deref(), alert.metric);
        let readout = if alert.metric.is_bool() {
            String::new()
        } else {
            format!(" {}{}", fmt_pill_value(alert.value), alert.metric.unit())
        };
        let age = now.duration_since(alert.started_at).unwrap_or_default();
        format!(
            "{severity} {subject}{readout} · {:02}:{:02}",
            age.as_secs() / 60,
            age.as_secs() % 60
        )
    }

    /// AL4: the cooldown pills — the latest `Resolved` event per
    /// (rule, scope) while its suppression window is still open
    /// (E19 §5.4); instances that fired again are skipped (the firing
    /// pill owns them). The remaining window reads `m:ss`.
    fn cooldown_pills(&self, firing: &[ActiveAlert], now: SystemTime) -> Vec<alerts_bar::BarPill> {
        let history = self.alert_engine.recent_history();
        // The ring is chronological: the last write per key wins.
        let mut latest: Vec<(&str, Option<&str>, SystemTime)> = Vec::new();
        for event in &history {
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
        let mut pills = Vec::new();
        for (rule_id, scope, at) in latest {
            let Some(rule) = self.alert_engine.rule(rule_id) else {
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
            // The refined mock's grammar: the cooldown/dormant pills carry
            // the metric short name (the rule-state story), while the
            // firing pills carry the live instance's scope.
            pills.push(alerts_bar::BarPill {
                kind: alerts_bar::PillKind::Cooldown,
                label: format!(
                    "COOLDOWN {} · {}:{:02}",
                    pill_subject(None, rule.metric),
                    secs / 60,
                    secs % 60
                ),
            });
        }
        pills
    }

    /// AL4: the dormant pills — enabled global rules whose metric reads
    /// `Unavailable` in the last built snapshot (E19 §5.6: no sensor ⇒ the
    /// rule never fires; the bar says so honestly). Scoped rules stay in
    /// AL5's drawer territory — the bar keeps the global story only.
    fn dormant_pills(&self) -> Vec<alerts_bar::BarPill> {
        let Some(snapshot) = self.last_metric_snapshot.as_ref() else {
            return Vec::new();
        };
        let mut pills = Vec::new();
        for view in self.alert_engine.rules_view() {
            if view.scope != Scope::Global || view.firing || !view.enabled {
                continue;
            }
            let dormant = snapshot
                .get(view.metric, None)
                .is_some_and(|value| *value == MetricValue::Unavailable);
            if dormant {
                pills.push(alerts_bar::BarPill {
                    kind: alerts_bar::PillKind::Dormant,
                    label: format!("DORMANT {}", pill_subject(None, view.metric)),
                });
            }
        }
        pills
    }

    // ── Toggle + persistence + seams ──────────────────────────────────────

    /// AL4: the pure bar toggle — flips the gate and keeps the Settings
    /// draft in sync (no IO: a later SAVE must not clobber the live
    /// toggle, and the unit tests never touch the platform config path).
    pub(super) fn toggle_alerts_bar(&mut self) {
        self.config.alerts_bar_enabled = !self.config.alerts_bar_enabled;
        self.overlays.settings.draft.alerts_bar_enabled = self.config.alerts_bar_enabled;
    }

    /// AL4: best-effort persistence — saves the live config (with the
    /// gate) to the platform path. A missing home dir or read-only FS
    /// simply skips the save; the toggle still applies for the session.
    pub(super) fn persist_alerts_bar(&self) {
        if let Some(path) = ott_core::Config::default_config_path() {
            let _ = self.config.save(&path);
        }
    }

    /// AL4: the live bar gate — test seam for the `Alt+A` toggle contract
    /// (the config itself stays private).
    pub fn alerts_bar_enabled(&self) -> bool {
        self.config.alerts_bar_enabled
    }

    /// AL5: the drawer gate — test seam for the count-chip toggle contract
    /// (the field itself stays private).
    pub fn alerts_drawer_open(&self) -> bool {
        self.alerts_drawer_open
    }

    /// AL4: deterministic alerts seam for the v3 preview harness —
    /// installs a pre-ticked engine (fired past the boot warmup with
    /// synthetic clock offsets) so the seeded firing state renders without
    /// waiting on real time (headless runs step frames in milliseconds).
    pub fn seed_alerts_preview(&mut self, engine: AlertEngine) {
        self.alert_engine = engine;
    }

    // ── Paint integration ─────────────────────────────────────────────────

    /// W3/P0.2: the active layout options — the bar gate reserves the
    /// [`layout::top_bar_reservation`] band (exactly 0px when off).
    pub(super) fn layout_options(&self) -> layout::LayoutOptions {
        layout::LayoutOptions {
            gpu_enabled: self.gpu_enabled,
            battery_enabled: self.battery_enabled,
            global_net_enabled: self.global_net_enabled,
            top_bar_enabled: self.config.alerts_bar_enabled,
        }
    }

    /// AL4: the alerts bar surface — ON paints the refined band (tag +
    /// count + ticker pills + the `i`/gear/`×` cluster); OFF paints the
    /// dim corner reopen chip. `Alt+A` toggles from either state
    /// (best-effort persisted); the chip clicks dispatch through
    /// [`alerts_bar::BarHit`].
    pub(super) fn paint_alerts_bar(&mut self, ui: &mut egui::Ui) {
        if ui.input(|i| i.key_pressed(egui::Key::A) && i.modifiers.alt) {
            self.toggle_alerts_bar();
            self.persist_alerts_bar();
        }
        let hit = if self.config.alerts_bar_enabled {
            let pills = self.build_bar_pills();
            let frame = alerts_bar::BarFrame {
                count: self.alert_engine.active_alerts().len(),
                pills: &pills,
            };
            alerts_bar::paint_bar(ui, &frame)
        } else {
            alerts_bar::paint_reopen_chip(ui, self.alert_engine.active_alerts().len())
        };
        if let Some(hit) = hit {
            self.dispatch_bar_hit(hit);
        }
    }

    /// AL4: the bar chip dispatch — `i`/gear open the two detail shells
    /// (mutually exclusive, slot-contract guarded like the key bindings);
    /// `×`/reopen flip the gate (best-effort persisted).
    fn dispatch_bar_hit(&mut self, hit: alerts_bar::BarHit) {
        match hit {
            alerts_bar::BarHit::Info | alerts_bar::BarHit::Gear => {
                // The T35 modal / FU6 shell / GN6 pop-out own the overlay
                // slot while open (the same guard as the `i`/`,` bindings).
                if self.overlays.process_detail.is_some()
                    || self.overlays.file_usage.is_some()
                    || self.overlays.global_net_open
                {
                    return;
                }
                let sysinfo = hit == alerts_bar::BarHit::Info;
                self.overlays.sysinfo_open = sysinfo;
                self.overlays.settings_open = !sysinfo;
            }
            alerts_bar::BarHit::Close | alerts_bar::BarHit::Reopen => {
                self.toggle_alerts_bar();
                self.persist_alerts_bar();
            }
            alerts_bar::BarHit::Drawer => {
                // AL5: the count chip toggles the drawer — it yields to the
                // overlay slot like the `i`/gear chips (the same guard).
                if self.any_shell_open() {
                    return;
                }
                self.alerts_drawer_open = !self.alerts_drawer_open;
            }
        }
    }
}

/// AL4: the pill subject (E19 §12): the scope key uppercased (`sdb2` →
/// `SDB2`), else the metric's compact short name (`CPU_TEMP`, `PING`).
pub(super) fn pill_subject(scope: Option<&str>, metric: Metric) -> String {
    if let Some(scope) = scope {
        return scope.to_uppercase();
    }
    match metric {
        Metric::CpuUsagePct => "CPU_USAGE",
        Metric::CpuTempC => "CPU_TEMP",
        Metric::GpuUsagePct => "GPU_USAGE",
        Metric::GpuTempC => "GPU_TEMP",
        Metric::RamUsedPct => "RAM_USED",
        Metric::SwapUsedPct => "SWAP_USED",
        Metric::DiskUsedPct => "DISK_USED",
        Metric::DiskBusyPct => "DISK_BUSY",
        Metric::NetUtilPct => "NET_UTIL",
        Metric::PingUp => "PING",
        Metric::PingLatencyMs => "PING_LATENCY",
        Metric::BatterySocPct => "BATTERY_SOC",
    }
    .to_string()
}

/// SA3: the ping-latency row — the badge's carried measurement only on a
/// measured `Ok`; pending, measured error, and capability-unavailable all
/// read Unavailable (dormant — never a fabricated latency).
fn ping_latency_value(ping: &BadgeState) -> MetricValue {
    match ping.outcome() {
        BadgeOutcome::Ok => ping
            .latency_ms()
            .map_or(MetricValue::Unavailable, MetricValue::F),
        BadgeOutcome::Pending | BadgeOutcome::Err | BadgeOutcome::Unavailable => {
            MetricValue::Unavailable
        }
    }
}

/// AL4: the pill readout grammar — integer-trimmed (`91.0` → `91`) and
/// one decimal for fractions (`93.9000015258789` — an f32 widening — →
/// `93.9`): the 12px pill is a glance surface, not a precision instrument.
pub(super) fn fmt_pill_value(value: f64) -> String {
    if value == value.trunc() && value.is_finite() {
        format!("{}", value as i64)
    } else {
        format!("{value:.1}")
    }
}
