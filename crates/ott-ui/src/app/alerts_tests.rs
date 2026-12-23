//! AL4 app-side contract tests: the pure bar toggle + Settings-draft sync,
//! the layout gate consumption, the `MetricSnapshot` mapping, and the bar
//! pill derivations (firing / cooldown / dormant). The widget-side grammar
//! lives in `widgets::alerts_bar`; the `Alt+A` key binding is pinned
//! end-to-end in `tests/ui_snapshots.rs`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::alerts::{fmt_pill_value, pill_subject};
use super::*;
use ott_core::alerts::{AlertEngine, Metric, MetricSnapshot, MetricValue};

/// Assemble a direct-mode app over the pre-seeded mock with `config`.
fn app_with(config: ott_core::Config) -> OverTheTopApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
        ott_core::MockTelemetryProvider::preseeded(),
    )));
    let probes = probes::ProbeSource::direct(&config);
    OverTheTopApp::assemble(provider, None, config, probes)
}

/// The E19 §12 red-path engine: the user overlay flips `disk_usage_high`
/// to crit with an instant hold, ticked past the boot warmup (synthetic
/// clock offsets — headless frames step in milliseconds, so real time
/// would never reach the 5s warmup or the 60s hold).
fn firing_engine() -> AlertEngine {
    let mut engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"disk_usage_high\"\nseverity = \"crit\"\nfor_seconds = 0.0\n",
    ));
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskUsedPct, "sdb2", MetricValue::F(93.9));
    engine.tick(&snap, Instant::now() + Duration::from_secs(120));
    engine
}

/// The cooldown engine: `network_down` (instant hold) fires on a down
/// probe and resolves on the next up probe — the resolved instance sits
/// in its 300s suppression window.
fn cooldown_engine() -> AlertEngine {
    let mut engine =
        AlertEngine::with_user(Some("[[rule]]\nid = \"network_down\"\nfor_seconds = 0.0\n"));
    let t0 = Instant::now() + Duration::from_secs(120);
    let mut down = MetricSnapshot::new();
    down.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(false));
    assert_eq!(engine.tick(&down, t0).len(), 1, "the down probe fires");
    let mut up = MetricSnapshot::new();
    up.set_scoped(Metric::PingUp, "8.8.8.8", MetricValue::B(true));
    assert_eq!(engine.tick(&up, t0 + Duration::from_secs(1)).len(), 1);
    engine
}

/// The pure toggle flips the gate and keeps the Settings draft in sync —
/// a later SAVE must never clobber the live toggle (the draft is built
/// over defaults, so the seed at assembly + this sync are the whole
/// persistence story).
#[test]
fn toggle_flips_the_gate_and_syncs_the_settings_draft() {
    let mut app = app_with(ott_core::Config::default());
    assert!(!app.alerts_bar_enabled());
    assert!(!app.overlays.settings.draft.alerts_bar_enabled);
    app.toggle_alerts_bar();
    assert!(app.alerts_bar_enabled());
    assert!(app.overlays.settings.draft.alerts_bar_enabled);
    app.toggle_alerts_bar();
    assert!(!app.alerts_bar_enabled());
    assert!(!app.overlays.settings.draft.alerts_bar_enabled);
}

/// The assembly seeds the draft from the live config (a bar-ON config
/// must survive a Settings SAVE).
#[test]
fn assembly_seeds_the_settings_draft_from_the_config() {
    let config = ott_core::Config {
        alerts_bar_enabled: true,
        ..ott_core::Config::default()
    };
    let app = app_with(config);
    assert!(app.alerts_bar_enabled());
    assert!(app.overlays.settings.draft.alerts_bar_enabled);
}

/// P0.2 consumption: the app's layout options carry the bar gate — the
/// gate flip reflows the lattice so every panel lands below the 30px band
/// (the 0px-gap identity itself is pinned by the P0.2 min-size sweep).
#[test]
fn layout_options_consume_the_bar_gate() {
    let size = egui::vec2(1440.0, 900.0);
    let mut app = app_with(ott_core::Config::default());
    assert!(!app.layout_options().top_bar_enabled);
    let off = layout::active_panels(size, app.layout_options());
    app.toggle_alerts_bar();
    assert!(app.layout_options().top_bar_enabled);
    let on = layout::active_panels(size, app.layout_options());
    assert!(
        on.iter().all(|(_, r)| r.min.y >= layout::TOP_BAR_HEIGHT),
        "every panel must sit below the reserved band"
    );
    assert_ne!(on, off, "the band must reflow the lattice");
}

/// The metric snapshot maps every rule's metric off the frame telemetry:
/// CPU usage/percent, the temp sensor, RAM/swap percents, one scoped disk
/// row per partition label, the ping badge (empty ⇒ Unavailable, never a
/// false "up") and the battery (desktop ⇒ Unavailable).
#[test]
fn build_metric_snapshot_maps_every_metric() {
    let mut app = app_with(ott_core::Config::default());
    let snapshot = ott_core::SystemSnapshot::zeroed();
    // The zeroed snapshot: no memory, no temp — everything Unavailable
    // except the CPU usage row (0.0 → 0%).
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::CpuUsagePct, None),
        Some(&MetricValue::F(0.0))
    );
    assert_eq!(
        mapped.get(Metric::CpuTempC, None),
        Some(&MetricValue::Unavailable)
    );
    assert_eq!(
        mapped.get(Metric::RamUsedPct, None),
        Some(&MetricValue::Unavailable)
    );
    assert_eq!(
        mapped.get(Metric::SwapUsedPct, None),
        Some(&MetricValue::Unavailable)
    );
    assert_eq!(
        mapped.get(Metric::PingUp, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable),
        "an unreported probe must never read as up"
    );
    assert_eq!(
        mapped.get(Metric::BatterySocPct, None),
        Some(&MetricValue::Unavailable)
    );
    assert!(mapped.scopes_for(Metric::DiskUsedPct).next().is_none());

    // A live-ish snapshot: RAM percent, scoped disk rows, the ping badge
    // value, and the scoped ping row keyed by the configured target.
    let mut live = ott_core::SystemSnapshot::zeroed();
    live.memory.total = 100;
    live.memory.used = 64;
    live.memory.swap_total = 50;
    live.memory.swap_used = 25;
    live.cpu.temp = ott_core::TempReading::Celsius(55.0);
    app.disk_partitions = vec![ott_core::PartitionInfo {
        label: "sdb2".to_owned(),
        fs_type: "fuseblk".to_owned(),
        capacity: 1000,
        usage: 939,
        usage_percent: 93.9,
    }];
    let mapped = app.build_metric_snapshot(&live);
    assert_eq!(
        mapped.get(Metric::RamUsedPct, None),
        Some(&MetricValue::F(64.0))
    );
    assert_eq!(
        mapped.get(Metric::SwapUsedPct, None),
        Some(&MetricValue::F(50.0))
    );
    assert_eq!(
        mapped.get(Metric::CpuTempC, None),
        Some(&MetricValue::F(55.0))
    );
    assert_eq!(
        mapped.get(Metric::DiskUsedPct, Some("sdb2")),
        // The partition's `usage_percent` is an f32 — the mapped f64 is
        // its exact widening, not the decimal literal.
        Some(&MetricValue::F(f64::from(93.9_f32)))
    );
    // The ping badge starts empty (the probe has not reported) → scoped
    // Unavailable row under the configured target.
    assert_eq!(
        mapped.get(Metric::PingUp, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable)
    );
}

/// UN1: an unavailable ICMP probe (socket could not open — closed
/// `ping_group_range`) reads the ping rule as `Unavailable`: dormant,
/// never a false "up" or "down" (the silent mock fallback is gone; the
/// badge carries the honest dim `—` instead).
#[test]
fn unavailable_ping_reads_the_rule_dormant() {
    let mut app = app_with(ott_core::Config::default());
    app.net_status.push_ping(
        &ott_core::PingResult::Unavailable {
            reason: "permission denied".into(),
        },
        0,
    );
    let snapshot = ott_core::SystemSnapshot::zeroed();
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::PingUp, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable),
        "an unavailable probe must stay dormant, never a false up/down"
    );
}

/// The firing derivation: the seeded crit engine yields the count + the
/// red pill with the E19 §12 grammar (`CRIT <SCOPE> <VALUE><UNIT> · mm:ss`).
#[test]
fn firing_engine_derives_the_crit_pill_and_count() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(firing_engine());
    assert_eq!(app.alert_engine.active_alerts().len(), 1);
    let pills = app.build_bar_pills();
    assert_eq!(pills.len(), 1);
    assert_eq!(
        pills[0].kind,
        crate::widgets::alerts_bar::PillKind::FiringCrit
    );
    assert!(
        pills[0].label.starts_with("CRIT SDB2 93.9% · "),
        "got {:?}",
        pills[0].label
    );
    // The trailing age reads `mm:ss` (the seeded instance fired moments ago).
    let (_, age) = pills[0].label.split_once(" · ").expect("age segment");
    assert_eq!(age.len(), 5, "mm:ss age, got {age:?}");
    assert!(age.chars().all(|c| c.is_ascii_digit() || c == ':'));
}

/// The cooldown derivation: the resolved instance's suppression window
/// yields the `COOLDOWN <SUBJECT> · m:ss` pill (the firing pill owns any
/// instance that fired again).
#[test]
fn cooldown_pill_derives_from_the_latest_resolved() {
    let mut app = app_with(ott_core::Config::default());
    app.seed_alerts_preview(cooldown_engine());
    assert!(app.alert_engine.active_alerts().is_empty());
    let pills = app.build_bar_pills();
    let cooldowns: Vec<_> = pills
        .iter()
        .filter(|p| p.kind == crate::widgets::alerts_bar::PillKind::Cooldown)
        .collect();
    assert_eq!(cooldowns.len(), 1, "pills: {:?}", pills);
    assert!(cooldowns[0].label.starts_with("COOLDOWN PING · "));
}

/// The dormant derivation: on the sensorless zeroed snapshot the global
/// CPU-temp/RAM rules read `Unavailable` → `DORMANT` pills, and a user
/// battery rule (no battery sample on a desktop) joins them. Scoped rules
/// (disk/host) stay out of the bar's dormant story (AL5's drawer).
#[test]
fn dormant_pill_derives_from_unavailable_global_metrics() {
    let mut app = app_with(ott_core::Config::default());
    let engine = AlertEngine::with_user(Some(
        "[[rule]]\nid = \"battery_low\"\nmetric = \"battery_soc_pct\"\nop = \"<=\"\nthreshold = 20.0\nseverity = \"warn\"\n",
    ));
    app.seed_alerts_preview(engine);
    // One tick on the zeroed snapshot fills `last_metric_snapshot`
    // (temp Unavailable, RAM total 0, no battery, probe unreported).
    app.tick_alerts(&ott_core::SystemSnapshot::zeroed());
    let pills = app.build_bar_pills();
    let labels: Vec<&str> = pills
        .iter()
        .filter(|p| p.kind == crate::widgets::alerts_bar::PillKind::Dormant)
        .map(|p| p.label.as_str())
        .collect();
    assert!(labels.contains(&"DORMANT CPU_TEMP"), "{labels:?}");
    assert!(labels.contains(&"DORMANT RAM_USED"), "{labels:?}");
    assert!(labels.contains(&"DORMANT BATTERY_SOC"), "{labels:?}");
    // Nothing fires on the zeroed snapshot (the engine stays dormant).
    assert!(app.alert_engine.active_alerts().is_empty());
    // A metric that reads available drops its dormant pill: the live mock
    // carries a CPU temp sensor, so `CPU_TEMP` leaves the list.
    app.take_frame_snapshot();
    let labels: Vec<String> = app
        .build_bar_pills()
        .into_iter()
        .filter(|p| p.kind == crate::widgets::alerts_bar::PillKind::Dormant)
        .map(|p| p.label)
        .collect();
    assert!(
        !labels.iter().any(|l| l == "DORMANT CPU_TEMP"),
        "{labels:?}"
    );
}

/// The pill grammar helpers: the subject (scope uppercased, else the
/// metric short name) and the integer-trimmed value readout.
#[test]
fn pill_grammar_helpers() {
    assert_eq!(pill_subject(Some("sdb2"), Metric::DiskUsedPct), "SDB2");
    assert_eq!(pill_subject(None, Metric::CpuTempC), "CPU_TEMP");
    assert_eq!(pill_subject(None, Metric::PingUp), "PING");
    assert_eq!(fmt_pill_value(91.0), "91");
    assert_eq!(fmt_pill_value(93.9), "93.9");
    assert_eq!(fmt_pill_value(0.0), "0");
    // The f32→f64 widening of a partition percent trims to one decimal.
    assert_eq!(fmt_pill_value(f64::from(93.9_f32)), "93.9");
}
