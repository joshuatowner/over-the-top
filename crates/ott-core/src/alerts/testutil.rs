//! Shared fixtures for the alerts tests: deterministic zero-warmup engine
//! builds and timeline stamps (the golden-timeline harness of E19 §10).

use std::time::{Duration, Instant};

use super::{AlertEngine, AlertEvent};

/// The bundled ladder's rule ids in file order (SA5): E19 §8's four
/// originals followed by the nine ALERTS_V2_SPEC §6 additions. The pinned
/// contract for the config/engine surface tests — a ladder edit that moves
/// or drops an id fails them.
///
/// W5: `disk_usage_high` (90% warn) removed — the single disk-usage alert
/// is now `disk_usage_critical` at 98%.
pub const BUNDLED_IDS: [&str; 12] = [
    "cpu_temp_high",
    "ram_usage_high",
    "network_down",
    "cpu_iowait_watch",
    "load_watch",
    "net_util_watch",
    "disk_busy_watch",
    "swap_usage_high",
    "battery_low",
    "proc_zombie_high",
    "disk_usage_critical",
    "d_state_stall",
];

/// A bundled-doc header with warmup disabled — most state-machine tests
/// want transitions on the first true sample (the warmup hold gets its own
/// dedicated test).
pub fn zero_warmup_bundled(rules: &str) -> String {
    format!("[engine]\nwarmup_seconds = 0.0\nhistory_size = 200\n\n{rules}")
}

/// Engine over `rules` with warmup/history from [`zero_warmup_bundled`].
pub fn engine_with(rules: &str) -> AlertEngine {
    AlertEngine::load(&zero_warmup_bundled(rules), None)
}

/// The canonical instant-fire fixture: `cpu_temp_c >= 90`, no debounce,
/// 300 s cooldown, crit (the red path).
pub const INSTANT_RULE: &str = r#"[[rule]]
id = "hot"
metric = "cpu_temp_c"
op = ">="
threshold = 90.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "crit"
"#;

/// A debounced numeric fixture (`ram_used_pct >= 90` held 10 s, 300 s
/// cooldown) — the E19 §5 flapping-example shape.
pub const DEBOUNCED_RULE: &str = r#"[[rule]]
id = "ram_high"
metric = "ram_used_pct"
op = ">="
threshold = 90.0
for_seconds = 10.0
cooldown_seconds = 300.0
severity = "warn"
"#;

/// A per-disk fixture (`disk_used_pct >= 90`, no debounce, disk scope).
pub const DISK_RULE: &str = r#"[[rule]]
id = "disk_full"
metric = "disk_used_pct"
op = ">="
threshold = 90.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "warn"
scope = "disk"
"#;

/// A ping-down fixture (`ping_up == false`, 30 s hold, host scope).
pub const PING_DOWN_RULE: &str = r#"[[rule]]
id = "net_down"
metric = "ping_up"
op = "=="
threshold = false
for_seconds = 30.0
cooldown_seconds = 300.0
severity = "crit"
scope = "host"
"#;

/// SA3: a link-utilization fixture (`net_util_pct >= 70`, no debounce,
/// global) — the Group A ratio-rule shape (Glances network 0.7 careful).
pub const NET_UTIL_RULE: &str = r#"[[rule]]
id = "net_busy"
metric = "net_util_pct"
op = ">="
threshold = 70.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "warn"
"#;

/// SA3: a disk-busy fixture (`disk_busy_pct >= 90`, no debounce, disk
/// scope) — the Group A per-device busy-rule shape (OTT-original).
pub const DISK_BUSY_RULE: &str = r#"[[rule]]
id = "busy"
metric = "disk_busy_pct"
op = ">="
threshold = 90.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "warn"
scope = "disk"
"#;

/// SA4: an iowait fixture (`cpu_iowait_pct >= 30`, no debounce, global)
/// — the Group B procfs-stat rule shape (Glances cpu iowait ladder).
pub const IOWAIT_RULE: &str = r#"[[rule]]
id = "iowait"
metric = "cpu_iowait_pct"
op = ">="
threshold = 30.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "warn"
"#;

/// SA4: a zombie-count fixture (`zombie_proc_count >= 5`, no debounce,
/// global) — the Group B process-state rule shape (Glances
/// `status_critical=Z,D`).
pub const ZOMBIE_RULE: &str = r#"[[rule]]
id = "zombies"
metric = "zombie_proc_count"
op = ">="
threshold = 5.0
for_seconds = 0.0
cooldown_seconds = 300.0
severity = "warn"
"#;

/// The timeline root — stamp every synthetic `now` off this base so the
/// engine's monotonic math stays deterministic.
pub fn base() -> Instant {
    Instant::now()
}

/// `base + seconds` — the synthetic tick stamp.
pub fn at(base: Instant, seconds: u64) -> Instant {
    base + Duration::from_secs(seconds)
}

/// Compact event-stream projection for exact-stream assertions (E19 §10:
/// "assert exact event streams").
pub fn summarize(events: &[AlertEvent]) -> Vec<String> {
    events
        .iter()
        .map(|event| match event {
            AlertEvent::Fired { rule_id, scope, .. } => {
                format!("fired:{rule_id}:{}", scope_key(scope))
            }
            AlertEvent::Resolved { rule_id, scope, .. } => {
                format!("resolved:{rule_id}:{}", scope_key(scope))
            }
        })
        .collect()
}

fn scope_key(scope: &Option<String>) -> String {
    scope.clone().unwrap_or_else(|| "global".to_string())
}
