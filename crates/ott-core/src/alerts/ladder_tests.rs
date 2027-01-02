//! SA5: the bundled ladder's v2 additions (ALERTS_V2_SPEC §6) — each of
//! the nine new rules pinned as the exact TOML fragment `default_rules.toml`
//! must contain (parsed through the real loader path and compared to the
//! loaded rule field-for-field), plus the quiet-tier invariant: a rule
//! without desktop notify is always `warn` (the "careful = policy, not
//! severity" contract, §2). Split from `config_tests` under the T24 line
//! budget.

use super::config::{load_rules, DEFAULT_RULES_TOML};
use super::rule::{Rule, Severity};

/// The nine v2 additions, verbatim (id, metric, op, threshold, hold,
/// cooldown, severity, notify, scope — every bundled rule sets all of them).
const V2_FRAGMENTS: [&str; 9] = [
    r#"[[rule]]
id = "cpu_iowait_watch"
metric = "cpu_iowait_pct"
op = ">="
threshold = 30.0
for_seconds = 60.0
cooldown_seconds = 600.0
severity = "warn"
desktop_notify = false
scope = "global"
"#,
    r#"[[rule]]
id = "load_watch"
metric = "load_per_core"
op = ">="
threshold = 1.0
for_seconds = 120.0
cooldown_seconds = 600.0
severity = "warn"
desktop_notify = false
scope = "global"
"#,
    r#"[[rule]]
id = "net_util_watch"
metric = "net_util_pct"
op = ">="
threshold = 70.0
for_seconds = 60.0
cooldown_seconds = 300.0
severity = "warn"
desktop_notify = false
scope = "global"
"#,
    r#"[[rule]]
id = "disk_busy_watch"
metric = "disk_busy_pct"
op = ">="
threshold = 90.0
for_seconds = 120.0
cooldown_seconds = 600.0
severity = "warn"
desktop_notify = false
scope = "disk"
"#,
    r#"[[rule]]
id = "swap_usage_high"
metric = "swap_used_pct"
op = ">="
threshold = 80.0
for_seconds = 60.0
cooldown_seconds = 600.0
severity = "warn"
desktop_notify = true
scope = "global"
"#,
    r#"[[rule]]
id = "battery_low"
metric = "battery_soc_pct"
op = "<="
threshold = 15.0
for_seconds = 0.0
cooldown_seconds = 900.0
severity = "warn"
desktop_notify = true
scope = "global"
"#,
    r#"[[rule]]
id = "proc_zombie_high"
metric = "zombie_proc_count"
op = ">="
threshold = 5.0
for_seconds = 30.0
cooldown_seconds = 600.0
severity = "warn"
desktop_notify = false
scope = "global"
"#,
    r#"[[rule]]
id = "disk_usage_critical"
metric = "disk_used_pct"
op = ">="
threshold = 98.0
for_seconds = 30.0
cooldown_seconds = 3600.0
severity = "crit"
desktop_notify = true
scope = "disk"
"#,
    r#"[[rule]]
id = "d_state_stall"
metric = "d_state_proc_count"
op = ">="
threshold = 3.0
for_seconds = 30.0
cooldown_seconds = 300.0
severity = "crit"
desktop_notify = true
scope = "global"
"#,
];

/// The nine v2 additions match their pinned fragments field-for-field (and
/// validate cleanly) — a ladder edit that changes any field fails here.
#[test]
fn bundled_defaults_pin_the_v2_additions() {
    let loaded = load_rules(DEFAULT_RULES_TOML, None);
    assert!(
        loaded.warnings.is_empty(),
        "warnings: {:?}",
        loaded.warnings
    );
    for fragment in V2_FRAGMENTS {
        let want = fragment_rule(fragment);
        let got = loaded
            .rules
            .iter()
            .find(|r| r.id == want.id)
            .unwrap_or_else(|| panic!("rule '{}' missing from the ladder", want.id));
        assert_eq!(
            got, &want,
            "rule '{}' differs from its pinned fragment",
            want.id
        );
        assert!(want.validate().is_ok(), "rule '{}' must validate", want.id);
    }
}

/// The quiet-tier invariant: every no-notify bundled rule stays `warn` —
/// the careful tier is `severity = "warn"` + `desktop_notify = false`,
/// never a third severity (ALERTS_V2_SPEC §2/§6).
#[test]
fn quiet_tier_rules_stay_warn_without_notify() {
    let loaded = load_rules(DEFAULT_RULES_TOML, None);
    let quiet: Vec<_> = loaded.rules.iter().filter(|r| !r.desktop_notify).collect();
    let quiet_ids: Vec<&str> = quiet.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        quiet_ids,
        [
            "cpu_iowait_watch",
            "load_watch",
            "net_util_watch",
            "disk_busy_watch",
            "proc_zombie_high"
        ],
        "the quiet tier is exactly the five careful/quiet rules"
    );
    assert!(quiet.iter().all(|r| r.severity == Severity::Warn));
}

/// Parse one `[[rule]]` fragment through the same serde path the loader
/// uses (`toml::Value` → `Rule`, the `config.rs` deserialize contract).
fn fragment_rule(fragment: &str) -> Rule {
    // Document-level parse (`toml::from_str` — the loader's contract; the
    // `Value`-local `parse` is value-fragment semantics).
    let doc: toml::Value = toml::from_str(fragment).expect("fragment is valid TOML");
    let table = doc.as_table().expect("fragment is a TOML table");
    let rules = table
        .get("rule")
        .and_then(toml::Value::as_array)
        .expect("fragment carries a [[rule]] table");
    rules[0]
        .clone()
        .try_into()
        .expect("fragment deserializes to a Rule")
}
