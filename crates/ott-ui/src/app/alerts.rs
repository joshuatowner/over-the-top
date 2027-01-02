//! T9/AL4: the alerts wiring for the dashboard — the per-frame engine tick
//! and sink dispatch, the [`MetricSnapshot`] construction (E19 §2.1), the
//! unified title bar's alert state + local clock readout, the snooze
//! bookkeeping and the `Alt+A` toggle + best-effort persistence. The
//! title-bar widget lives in [`crate::widgets::header`]; this module is the
//! app-side glue between the frame telemetry and the engine. Red
//! discipline: `#c40606` fires strictly inside the alert group's firing
//! state and the drawer's firing indicators — dashboard panels stay
//! borderless.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;

use super::alerts_pills::ping_latency_value;
use super::OverTheTopApp;
use crate::layout;
use crate::widgets::header;
use crate::widgets::net_status::BadgeOutcome;
use ott_core::alerts::{ActiveAlert, AlertEngine, AlertEvent, Metric, MetricSnapshot, MetricValue};

/// T9: the snooze window — a snoozed instance leaves the chip count and the
/// drawer's firing stack for 10 minutes (the re-fire suppression readout),
/// then re-joins honestly.
pub(super) const SNOOZE_SECS: u64 = 600;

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
        // alert identity is the device; DF1's `mount_point` field rides
        // the row for the hover/click keys only, never the alert scope).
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
        // SA4 Group B: the cheap global host metrics + the process-state
        // counts (helper — keeps this builder inside the line lint).
        self.set_group_b_metrics(&mut out);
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

    // ── T9/W1b: the title bar's local clock + snooze bookkeeping ───────────

    /// W1b: the right rail's local wall-clock readout — the W1a formatter
    /// (`h:mm AM/PM` / `HH:MM` per the persisted `clock_24h` gate) over the
    /// host's local timezone. The old session strip (UTC + `LINK` +
    /// `SESSION`) is retired from the bar.
    pub(super) fn clock_readout(&self) -> String {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        ott_core::clock::format_local_clock(secs, self.config.clock_24h)
    }

    /// The title bar's identity halves — the host identity's hostname
    /// ([`SystemInfoSnapshot::hostname`](ott_core::SystemInfoSnapshot::hostname))
    /// and username (`$USER` ladder), sampled once together through the
    /// never-block `try_lock` (the live poller may hold the provider; the
    /// next frame retries until it lands). Both empty while the identity is
    /// unavailable — the widget degrades honestly (hostname alone, then the
    /// brand wordmark), never a blank title.
    pub(super) fn host_hostname(&mut self) -> String {
        self.ensure_host_identity();
        self.overlays.host_hostname.clone().unwrap_or_default()
    }

    /// The title's `user` half — the same sampled identity as
    /// [`Self::host_hostname`].
    pub(super) fn host_username(&mut self) -> String {
        self.ensure_host_identity();
        self.overlays.host_username.clone().unwrap_or_default()
    }

    /// One never-block sample fills both identity halves (the provider
    /// lock is taken at most once per settle).
    fn ensure_host_identity(&mut self) {
        if self.overlays.host_hostname.is_none() {
            if let Ok(mut provider) = self.provider.try_lock() {
                let info = provider.system_info();
                self.overlays.host_hostname = Some(info.hostname.unwrap_or_default());
                self.overlays.host_username = Some(info.username.unwrap_or_default());
            }
        }
    }

    /// T9: the snooze prune — expired suppressions drop, so a snoozed
    /// instance re-joins the chip count + the drawer's firing stack
    /// honestly once its window closes.
    pub(super) fn prune_snoozed(&mut self) {
        let now = SystemTime::now();
        self.snoozed_alerts.retain(|_, until| *until > now);
    }

    /// T9: `true` while `key`'s snooze window is still open.
    fn snoozed(&self, key: &(String, Option<String>), now: SystemTime) -> bool {
        self.snoozed_alerts
            .get(key)
            .is_some_and(|until| *until > now)
    }

    /// T9: the visible (non-snoozed) firing stack — the chip count and the
    /// crit flag read it, so a snoozed instance never demands attention.
    pub(super) fn visible_active_alerts(&self) -> Vec<ActiveAlert> {
        let now = SystemTime::now();
        self.alert_engine
            .active_alerts()
            .into_iter()
            .filter(|a| !self.snoozed(&(a.rule_id.clone(), a.scope.clone()), now))
            .collect()
    }

    /// T9: the snoozed firing stack (still active in the engine, suppressed
    /// for the drawer's quiet rows).
    pub(super) fn snoozed_active_alerts(&self) -> Vec<ActiveAlert> {
        let now = SystemTime::now();
        self.alert_engine
            .active_alerts()
            .into_iter()
            .filter(|a| self.snoozed(&(a.rule_id.clone(), a.scope.clone()), now))
            .collect()
    }

    /// T9: snooze one firing instance for [`SNOOZE_SECS`] — the drawer's
    /// per-row control (the app owns the window; the engine stays pure).
    pub(super) fn snooze_alert(&mut self, key: &(String, Option<String>)) {
        let until = SystemTime::now() + Duration::from_secs(SNOOZE_SECS);
        self.snoozed_alerts.insert(key.clone(), until);
    }

    /// T9: the snooze countdown's `m:ss` readout for a (rule, scope) key.
    pub(super) fn snooze_remaining(&self, key: &(String, Option<String>)) -> String {
        let now = SystemTime::now();
        let Some(until) = self.snoozed_alerts.get(key) else {
            return "0:00".to_owned();
        };
        let secs = until.duration_since(now).map(|d| d.as_secs()).unwrap_or(0);
        format!("{}:{:02}", secs / 60, secs % 60)
    }

    // ── Toggle + persistence + seams ──────────────────────────────────────

    /// AL4/T9: the pure chrome toggle — flips the gate and keeps the
    /// Settings draft in sync (no IO: a later SAVE must not clobber the
    /// live toggle, and the unit tests never touch the platform config
    /// path).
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

    /// AL4: the live chrome gate — test seam for the `Alt+A` toggle
    /// contract (the config itself stays private).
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

    /// W3/P0.2: the active layout options — the gate reserves the
    /// [`layout::top_bar_reservation`] band (exactly 0px when off).
    pub(super) fn layout_options(&self) -> layout::LayoutOptions {
        layout::LayoutOptions {
            gpu_enabled: self.gpu_enabled,
            battery_enabled: self.battery_enabled,
            global_net_enabled: self.global_net_enabled,
            top_bar_enabled: self.config.alerts_bar_enabled,
        }
    }

    /// T9/AL4/W1b: the unified title bar surface — ON paints the Round 4
    /// Option C rail (the clickable `user@hostname` title + local clock +
    /// borderless alert group + gear/tuck); OFF paints the dim corner
    /// reopen chip. `Alt+A` toggles from either state (best-effort
    /// persisted); the rail clicks dispatch through [`header::HeaderHit`].
    pub(super) fn paint_title_bar(&mut self, ui: &mut egui::Ui) {
        if ui.input(|i| i.key_pressed(egui::Key::A) && i.modifiers.alt) {
            self.toggle_alerts_bar();
            self.persist_alerts_bar();
        }
        self.prune_snoozed();
        let visible = self.visible_active_alerts();
        let hit = if self.config.alerts_bar_enabled {
            let hostname = self.host_hostname();
            let username = self.host_username();
            let clock = self.clock_readout();
            let frame = header::HeaderFrame {
                count: visible.len(),
                clock: &clock,
                username: &username,
                hostname: &hostname,
            };
            header::paint_title_bar(ui, &frame)
        } else {
            header::paint_reopen_chip(ui, visible.len())
        };
        if let Some(hit) = hit {
            self.dispatch_header_hit(hit);
        }
    }

    /// T9/W1b: the rail hit dispatch — the gear opens the Settings shell
    /// (slot-contract guarded like the key bindings); the hostname title
    /// toggles the SysInfo shell through the same seam; tuck/reopen flip
    /// the gate (best-effort persisted); the alert group toggles the
    /// dropdown drawer. `pub(super)`: test seam for the dispatch contract
    /// (the header widget tests pin the hit side, `ui_snapshots` the
    /// end-to-end shell).
    pub(super) fn dispatch_header_hit(&mut self, hit: header::HeaderHit) {
        match hit {
            header::HeaderHit::Hostname => {
                // The hostname title opens/toggles the SysInfo shell — the
                // same slot contract as the `i` binding (a T35 modal, the
                // FU6 shell or the GN6 pop-out owns the slot while open)
                // and the same mutual exclusion with Settings.
                if self.overlays.process_detail.is_some()
                    || self.overlays.file_usage.is_some()
                    || self.overlays.global_net_open
                {
                    return;
                }
                self.overlays.sysinfo_open = !self.overlays.sysinfo_open;
                if self.overlays.sysinfo_open {
                    self.overlays.settings_open = false;
                }
            }
            header::HeaderHit::Gear => {
                // The T35 modal / FU6 shell / GN6 pop-out own the overlay
                // slot while open (the same guard as the `i`/`,` bindings).
                if self.overlays.process_detail.is_some()
                    || self.overlays.file_usage.is_some()
                    || self.overlays.global_net_open
                {
                    return;
                }
                self.overlays.settings_open = true;
                self.overlays.sysinfo_open = false;
            }
            header::HeaderHit::Tuck | header::HeaderHit::Reopen => {
                self.toggle_alerts_bar();
                self.persist_alerts_bar();
            }
            header::HeaderHit::Drawer => {
                // AL5/T9: the alert group toggles the drawer — it yields to
                // the overlay slot like the gear (the same guard).
                if self.any_shell_open() {
                    return;
                }
                self.alerts_drawer_open = !self.alerts_drawer_open;
            }
        }
    }
}

/// The hostname-title dispatch contract: the hit the header widget emits
/// routes to the SysInfo shell seam (open/toggle with the same slot guards
/// as the `i` chip), and the host identity's hostname feeds the title.
/// Inline here (not `alerts_tests.rs`) because that file sits at the
/// 500-line gate.
#[cfg(test)]
mod dispatch_tests {
    use crate::app::alerts_tests::app_with;
    use crate::widgets::header::HeaderHit;

    /// The title hit toggles the SysInfo shell — and opening it closes the
    /// mutually exclusive Settings shell (the `i`-binding contract).
    #[test]
    fn hostname_hit_toggles_the_sysinfo_shell() {
        let mut app = app_with(ott_core::Config::default());
        assert!(!app.overlays.sysinfo_open, "the shell starts closed");
        app.dispatch_header_hit(HeaderHit::Hostname);
        assert!(app.overlays.sysinfo_open, "the title opens the shell");
        app.dispatch_header_hit(HeaderHit::Hostname);
        assert!(!app.overlays.sysinfo_open, "a second click toggles it shut");
        app.overlays.settings_open = true;
        app.dispatch_header_hit(HeaderHit::Hostname);
        assert!(
            app.overlays.sysinfo_open && !app.overlays.settings_open,
            "opening the SysInfo shell closes Settings"
        );
    }

    /// The title hit yields to the overlay slot (the T35/FU6/GN6 guard) —
    /// the same contract as the `i` chip.
    #[test]
    fn hostname_hit_yields_to_the_overlay_slot() {
        let mut app = app_with(ott_core::Config::default());
        app.overlays.global_net_open = true;
        app.dispatch_header_hit(HeaderHit::Hostname);
        assert!(
            !app.overlays.sysinfo_open,
            "the GN6 pop-out owns the slot while open"
        );
    }

    /// The title's identity halves read the provider's host identity (the
    /// mock machine's `ott` / `ott-demo`) and cache across frames.
    #[test]
    fn host_identity_reads_the_provider() {
        let mut app = app_with(ott_core::Config::default());
        assert_eq!(app.host_hostname(), "ott-demo");
        assert_eq!(app.host_hostname(), "ott-demo", "the sample caches");
        assert_eq!(app.host_username(), "ott");
        assert_eq!(app.host_username(), "ott", "the sample caches");
    }
}
