//! AL4 app-side contract tests: the pure bar toggle + Settings-draft sync,
//! the layout gate consumption, the `MetricSnapshot` mapping, and the bar
//! pill derivations (firing / cooldown / dormant). The widget-side grammar
//! lives in `widgets::alerts_bar`; the `Alt+A` key binding is pinned
//! end-to-end in `tests/ui_snapshots.rs`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::alerts_pills::{fmt_pill_value, pill_subject};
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

/// The zeroed snapshot degrades every rule's metric: CPU usage is the
/// only reading that exists (0.0 → 0 %), everything else is Unavailable
/// or carries no scoped rows — the SA3 Group A rows included (no network
/// sample, no I/O samples, no probe result yet) and the SA4 Group B rows
/// (the host-metrics bundle starts dormant; no process walk yet).
#[test]
fn build_metric_snapshot_degrades_the_zeroed_snapshot() {
    let app = app_with(ott_core::Config::default());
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
    // SA3: the Group A rows degrade the same way before any data lands —
    // no network sample (Unavailable), no I/O samples (no scoped rows),
    // no probe result (Unavailable latency).
    assert_eq!(
        mapped.get(Metric::NetUtilPct, None),
        Some(&MetricValue::Unavailable)
    );
    assert!(mapped.scopes_for(Metric::DiskBusyPct).next().is_none());
    assert_eq!(
        mapped.get(Metric::PingLatencyMs, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable)
    );
    // SA4: the Group B rows degrade the same way before any data lands —
    // the host-metrics bundle is dormant (no tick yet), no process walk
    // has run, and no partition carries an inode row.
    for metric in [
        Metric::CpuIowaitPct,
        Metric::LoadPerCore,
        Metric::CpuPressurePct,
        Metric::MemPressurePct,
        Metric::IoPressurePct,
        Metric::NetErrRate,
        Metric::ZombieProcCount,
        Metric::DStateProcCount,
    ] {
        assert_eq!(
            mapped.get(metric, None),
            Some(&MetricValue::Unavailable),
            "{metric:?} must stay dormant before its first window"
        );
    }
    assert!(mapped.scopes_for(Metric::DiskInodesPct).next().is_none());
}

/// A live-ish snapshot maps the real values: RAM/swap percents, the temp
/// sensor, one scoped disk row per partition label, the SA4 inode row +
/// Z/D counts, and the ping badge (empty ⇒ Unavailable, never a false
/// "up") under the configured target.
#[test]
fn build_metric_snapshot_maps_live_telemetry() {
    let mut app = app_with(ott_core::Config::default());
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
        inodes_pct: Some(75.0),
    }];
    // SA4: the cached process-walk counts (the provider's Z/D sample).
    app.proc_status = Some(ott_core::ProcStatusCounts {
        zombie: 2,
        d_state: 1,
    });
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
    // SA4: the inode row rides the partition's scope key; the Z/D counts
    // map as plain numeric rows.
    assert_eq!(
        mapped.get(Metric::DiskInodesPct, Some("sdb2")),
        Some(&MetricValue::F(75.0))
    );
    assert_eq!(
        mapped.get(Metric::ZombieProcCount, None),
        Some(&MetricValue::F(2.0))
    );
    assert_eq!(
        mapped.get(Metric::DStateProcCount, None),
        Some(&MetricValue::F(1.0))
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

/// SA3: `net_util_pct` = the busier direction's byte rate against the
/// detected link speed (125 MB/s down on a 1 Gb/s link = exactly 100 %);
/// unknown link speed reads Unavailable — dormant, never a false ratio
/// (Glances: no bit-rate alert without detected speed).
#[test]
fn net_util_pct_maps_the_busier_direction_against_link_speed() {
    let mut app = app_with(ott_core::Config::default());
    let snapshot = ott_core::SystemSnapshot::zeroed();
    let net = |up: f64, down: f64, link: Option<u64>| ott_core::NetworkSnapshot {
        interface: "eth0".to_owned(),
        up_bytes_per_sec: up,
        down_bytes_per_sec: down,
        link_speed_mbps: link,
        oper_state: Some("UP".to_owned()),
        session_rx_bytes: 0,
        session_tx_bytes: 0,
    };
    // 125 MB/s down = 1 Gbit/s on a 1 Gb/s link → 100 %; the 500 Mbit/s
    // up direction loses the max.
    app.network
        .push(&net(62_500_000.0, 125_000_000.0, Some(1_000)), 0);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::NetUtilPct, None),
        Some(&MetricValue::F(100.0))
    );
    // The up direction dominating: 250 MB/s = 2 Gbit/s → 200 %.
    app.network.push(&net(250_000_000.0, 0.0, Some(1_000)), 1);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::NetUtilPct, None),
        Some(&MetricValue::F(200.0))
    );
    // Link speed unknown (virtual interface): Unavailable even with rates.
    app.network.push(&net(250_000_000.0, 0.0, None), 2);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::NetUtilPct, None),
        Some(&MetricValue::Unavailable)
    );
}

/// SA3: `disk_busy_pct` maps one scoped row per device the 1 Hz I/O
/// tracker has sampled (scope = the device name, the same key space as
/// `DiskUsedPct`); a tracker with only baselines (or nothing) stays
/// empty — dormant, never a false 0 %.
#[test]
fn disk_busy_pct_maps_one_row_per_sampled_device() {
    let mut app = app_with(ott_core::Config::default());
    let snapshot = ott_core::SystemSnapshot::zeroed();
    let row = |name: &str, ms_doing_io: u64| ott_core::DiskIoCounters {
        name: name.to_owned(),
        reads_completed: 0,
        sectors_read: 0,
        ms_doing_io,
        writes_completed: 0,
        sectors_written: 0,
    };
    // Both devices baseline at ts 0 — no sample yet, still empty.
    app.disk_io.observe(&row("sda", 0), 0);
    app.disk_io.observe(&row("nvme0n1", 0), 0);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert!(
        mapped.scopes_for(Metric::DiskBusyPct).next().is_none(),
        "baseline-only devices must stay out"
    );
    // ts 2: sda spent 1 500 ms of the 2 000 ms window busy (75 %),
    // nvme0n1 200 ms (10 %).
    app.disk_io.observe(&row("sda", 1_500), 2);
    app.disk_io.observe(&row("nvme0n1", 200), 2);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::DiskBusyPct, Some("sda")),
        Some(&MetricValue::F(75.0))
    );
    assert_eq!(
        mapped.get(Metric::DiskBusyPct, Some("nvme0n1")),
        Some(&MetricValue::F(10.0))
    );
}

/// SA3: `ping_latency_ms` rides the badge's carried measurement, scoped
/// by the configured target — a measured `Ok` reports its RTT; pending,
/// measured error, and capability-unavailable all read Unavailable
/// (dormant — never a fabricated latency).
#[test]
fn ping_latency_maps_the_probe_measurement() {
    let mut app = app_with(ott_core::Config::default());
    let snapshot = ott_core::SystemSnapshot::zeroed();
    // No probe result yet: Unavailable (never a false 0 ms).
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::PingLatencyMs, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable)
    );
    app.net_status
        .push_ping(&ott_core::PingResult::Ok { latency_ms: 12.4 }, 0);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::PingLatencyMs, Some("8.8.8.8")),
        Some(&MetricValue::F(12.4))
    );
    // A measured failure clears the measurement.
    app.net_status
        .push_ping(&ott_core::PingResult::Err("down".into()), 1);
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::PingLatencyMs, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable)
    );
    // UN1: the capability-unavailable state clears it too.
    app.net_status.push_ping(
        &ott_core::PingResult::Unavailable {
            reason: "permission denied".into(),
        },
        2,
    );
    let mapped = app.build_metric_snapshot(&snapshot);
    assert_eq!(
        mapped.get(Metric::PingLatencyMs, Some("8.8.8.8")),
        Some(&MetricValue::Unavailable)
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
    // SA4 Group B: the host-metrics subjects.
    assert_eq!(pill_subject(None, Metric::CpuIowaitPct), "CPU_IOWAIT");
    assert_eq!(pill_subject(None, Metric::DStateProcCount), "D_STATE_PROCS");
    assert_eq!(fmt_pill_value(91.0), "91");
    assert_eq!(fmt_pill_value(93.9), "93.9");
    assert_eq!(fmt_pill_value(0.0), "0");
    // The f32→f64 widening of a partition percent trims to one decimal.
    assert_eq!(fmt_pill_value(f64::from(93.9_f32)), "93.9");
}
