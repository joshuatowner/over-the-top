//! AL1 config tests: the bundled-defaults contract (E19 §8) and the
//! merge-by-id matrix (E19 §3 — degraded, never fatal).

use super::config::{load_rules, DEFAULT_RULES_TOML};
use super::rule::{Metric, Op, Scope, Severity, Threshold};

fn ids(loaded: &super::config::LoadedRules) -> Vec<&str> {
    loaded.rules.iter().map(|r| r.id.as_str()).collect()
}

#[test]
fn bundled_defaults_pin_the_e19_section_8_table() {
    let loaded = load_rules(DEFAULT_RULES_TOML, None);
    assert!(
        loaded.warnings.is_empty(),
        "warnings: {:?}",
        loaded.warnings
    );
    assert_eq!(
        ids(&loaded),
        [
            "cpu_temp_high",
            "disk_usage_high",
            "ram_usage_high",
            "network_down"
        ]
    );
    pin_cpu_temp_default(&loaded.rules[0]);
    pin_disk_default(&loaded.rules[1]);
    pin_ram_default(&loaded.rules[2]);
    pin_network_down_default(&loaded.rules[3]);
}

fn pin_cpu_temp_default(rule: &super::rule::Rule) {
    assert_eq!(rule.metric, Metric::CpuTempC);
    assert_eq!(rule.op, Op::Ge);
    assert_eq!(rule.threshold, Threshold::F(90.0));
    assert_eq!(rule.for_seconds, 10.0);
    assert_eq!(rule.cooldown_seconds, 300.0);
    assert_eq!(rule.severity, Severity::Crit);
    assert!(rule.desktop_notify && rule.enabled);
    assert_eq!(rule.scope, Scope::Global);
}

fn pin_disk_default(rule: &super::rule::Rule) {
    assert_eq!(rule.metric, Metric::DiskUsedPct);
    assert_eq!(rule.op, Op::Ge);
    assert_eq!(rule.threshold, Threshold::F(90.0));
    assert_eq!((rule.for_seconds, rule.cooldown_seconds), (60.0, 3600.0));
    assert_eq!(rule.severity, Severity::Warn);
    assert_eq!(rule.scope, Scope::Disk);
}

fn pin_ram_default(rule: &super::rule::Rule) {
    assert_eq!(rule.metric, Metric::RamUsedPct);
    assert_eq!(rule.op, Op::Ge);
    assert_eq!(rule.threshold, Threshold::F(90.0));
    assert_eq!((rule.for_seconds, rule.cooldown_seconds), (30.0, 600.0));
    assert_eq!(rule.severity, Severity::Warn);
    assert_eq!(rule.scope, Scope::Global);
}

fn pin_network_down_default(rule: &super::rule::Rule) {
    assert_eq!(rule.metric, Metric::PingUp);
    assert_eq!((rule.op, rule.threshold), (Op::Eq, Threshold::B(false)));
    assert_eq!(rule.for_seconds, 30.0);
    assert_eq!(rule.cooldown_seconds, 300.0);
    assert_eq!(rule.severity, Severity::Crit);
    assert_eq!(rule.scope, Scope::Host);
}

#[test]
fn engine_settings_default_and_field_level_merge() {
    let loaded = load_rules(DEFAULT_RULES_TOML, None);
    assert_eq!(loaded.settings.warmup_seconds, 5.0);
    assert_eq!(loaded.settings.history_size, 200);

    // A user `[engine]` overrides field-by-field (history_size survives).
    let user = "[engine]\nwarmup_seconds = 1.5\n";
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert_eq!(loaded.settings.warmup_seconds, 1.5);
    assert_eq!(loaded.settings.history_size, 200);
    assert!(loaded.warnings.is_empty());
}

#[test]
fn user_overlay_replaces_only_the_listed_fields() {
    let user = r#"
        [[rule]]
        id = "cpu_temp_high"
        threshold = 85.0
        for_seconds = 5.0
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert!(loaded.warnings.is_empty());
    assert_eq!(loaded.rules.len(), 4, "overlay must not add or drop rules");
    let cpu = &loaded.rules[0];
    assert_eq!(cpu.id, "cpu_temp_high");
    assert_eq!(cpu.threshold, Threshold::F(85.0));
    assert_eq!(cpu.for_seconds, 5.0);
    // Everything else survives from the bundled default.
    assert_eq!(cpu.cooldown_seconds, 300.0);
    assert_eq!(cpu.severity, Severity::Crit);
    assert_eq!(cpu.metric, Metric::CpuTempC);
    assert_eq!(cpu.scope, Scope::Global);
    assert!(cpu.desktop_notify && cpu.enabled);
}

#[test]
fn user_can_silence_a_default_without_deleting_it() {
    let user = r#"
        [[rule]]
        id = "ram_usage_high"
        enabled = false
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert!(loaded.warnings.is_empty());
    let ram = loaded
        .rules
        .iter()
        .find(|r| r.id == "ram_usage_high")
        .expect("rule survives, silenced");
    assert!(!ram.enabled);
    assert_eq!(ram.threshold, Threshold::F(90.0), "other fields intact");
}

#[test]
fn new_user_ids_append_after_the_defaults() {
    let user = r#"
        [[rule]]
        id = "gpu_toasty"
        metric = "gpu_temp_c"
        op = ">="
        threshold = 95.0
        severity = "crit"
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert!(loaded.warnings.is_empty());
    assert_eq!(
        ids(&loaded),
        [
            "cpu_temp_high",
            "disk_usage_high",
            "ram_usage_high",
            "network_down",
            "gpu_toasty"
        ]
    );
}

#[test]
fn duplicate_user_id_is_skipped_with_a_warning() {
    let user = r#"
        [[rule]]
        id = "extra"
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 80.0
        severity = "warn"

        [[rule]]
        id = "extra"
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 95.0
        severity = "crit"
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    let extra: Vec<_> = loaded.rules.iter().filter(|r| r.id == "extra").collect();
    assert_eq!(extra.len(), 1, "only the first 'extra' survives");
    assert_eq!(extra[0].threshold, Threshold::F(80.0));
    assert!(loaded
        .warnings
        .iter()
        .any(|w| w.contains("duplicate rule id 'extra'")));
}

#[test]
fn invalid_rules_are_skipped_and_the_rest_keep_running() {
    let user = r#"
        [[rule]]
        id = "bad_metric"
        metric = "quantum_flux"
        op = ">="
        threshold = 1.0
        severity = "crit"

        [[rule]]
        id = "bad_op_for_bool"
        metric = "ping_up"
        op = ">="
        threshold = false
        severity = "crit"

        [[rule]]
        id = "unknown_field"
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 80.0
        severity = "warn"
        fuzz = 1

        [[rule]]
        id = "no_severity"
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 80.0

        [[rule]]
        id = "fine"
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 80.0
        severity = "warn"
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert_eq!(
        ids(&loaded),
        [
            "cpu_temp_high",
            "disk_usage_high",
            "ram_usage_high",
            "network_down",
            "fine"
        ],
        "only the valid user rule survives alongside the defaults"
    );
    for expected in [
        "bad_metric",
        "bad_op_for_bool",
        "unknown_field",
        "no_severity",
    ] {
        assert!(
            loaded.warnings.iter().any(|w| w.contains(expected)),
            "missing warning for {expected}: {:?}",
            loaded.warnings
        );
    }
}

#[test]
fn rule_without_id_is_skipped() {
    let user = r#"
        [[rule]]
        metric = "cpu_usage_pct"
        op = ">="
        threshold = 80.0
        severity = "warn"
        "#;
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert_eq!(loaded.rules.len(), 4, "defaults untouched");
    assert!(loaded.warnings.iter().any(|w| w.contains("without id")));
}

#[test]
fn unparseable_user_toml_keeps_the_bundled_defaults() {
    let loaded = load_rules(DEFAULT_RULES_TOML, Some("this is not toml ="));
    assert_eq!(
        ids(&loaded),
        [
            "cpu_temp_high",
            "disk_usage_high",
            "ram_usage_high",
            "network_down"
        ]
    );
    assert!(loaded
        .warnings
        .iter()
        .any(|w| w.contains("user rules") && w.contains("TOML parse error")));
}

#[test]
fn malformed_engine_settings_degrade_to_defaults() {
    let user = "[engine]\nwarmup_seconds = \"fast\"\n";
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert_eq!(loaded.settings.warmup_seconds, 5.0);
    assert_eq!(loaded.settings.history_size, 200);
    assert!(loaded
        .warnings
        .iter()
        .any(|w| w.contains("engine settings") && w.contains("defaults applied")));
    assert_eq!(loaded.rules.len(), 4, "rules still load");
}

#[test]
fn broken_bundled_doc_degrades_to_an_empty_engine() {
    let loaded = load_rules("not toml at all", None);
    assert!(loaded.rules.is_empty());
    assert_eq!(loaded.settings, super::config::EngineSettings::default());
    assert!(loaded
        .warnings
        .iter()
        .any(|w| w.contains("bundled rules") && w.contains("TOML parse error")));
}

#[test]
fn unknown_top_level_key_warns_but_loads() {
    let user = "[alerts]\nfoo = 1\n\n[[rule]]\nid = \"x\"\nmetric = \"cpu_usage_pct\"\nop = \">=\"\nthreshold = 80.0\nseverity = \"warn\"\n";
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(user));
    assert!(loaded
        .warnings
        .iter()
        .any(|w| w.contains("unknown top-level key 'alerts'")));
    assert!(loaded.rules.iter().any(|r| r.id == "x"));
}

/// AL4: the user overlay path is `alerts.toml` — the sibling of the
/// platform `config.toml` (E19 §3). `None` only when the platform cannot
/// resolve a home directory.
#[test]
fn user_rules_path_is_the_config_sibling() {
    match crate::Config::default_config_path() {
        Some(cfg) => {
            let rules = super::config::user_rules_path().expect("config path implies rules path");
            assert_eq!(
                rules.file_name().and_then(|n| n.to_str()),
                Some("alerts.toml")
            );
            assert_eq!(rules.parent(), cfg.parent());
        }
        None => assert!(super::config::user_rules_path().is_none()),
    }
}

// ── AL5: the overlay upsert (the Settings rule editor's add/edit write) ───

/// A full numeric rule with every field set (the editor's APPLY shape).
fn sample_rule(id: &str, threshold: f64) -> super::rule::Rule {
    super::rule::Rule {
        id: id.to_owned(),
        metric: Metric::CpuUsagePct,
        op: Op::Ge,
        threshold: Threshold::F(threshold),
        for_seconds: 10.0,
        cooldown_seconds: 300.0,
        severity: Severity::Warn,
        desktop_notify: true,
        enabled: true,
        label: None,
        scope: Scope::Global,
        message: Some("CPU at {value}%".to_owned()),
    }
}

/// Upsert into a missing document produces a clean single-rule overlay
/// that the loader merges over the bundled defaults without warnings —
/// the written entry carries the full field set (the optional `label`
/// stays omitted: TOML has no null).
#[test]
fn upsert_into_missing_document_round_trips_through_the_loader() {
    let out = super::config::upsert_user_rule(None, &sample_rule("custom_1", 95.0))
        .expect("a missing document always upserts");
    assert!(out.contains("[[rule]]"), "got: {out}");
    assert!(out.contains("id = \"custom_1\""), "got: {out}");
    assert!(out.contains("threshold = 95.0"), "got: {out}");
    assert!(
        out.contains("message = \"CPU at {value}%\""),
        "the template round-trips, got: {out}"
    );
    assert!(
        !out.contains("label"),
        "None label stays omitted, got: {out}"
    );
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(&out));
    assert!(
        loaded.warnings.is_empty(),
        "warnings: {:?}",
        loaded.warnings
    );
    let rule = loaded
        .rules
        .iter()
        .find(|r| r.id == "custom_1")
        .expect("the new rule merges in");
    assert_eq!(rule.threshold, Threshold::F(95.0));
    assert_eq!(
        rule.message.as_deref(),
        Some("CPU at {value}%"),
        "the message template survives the round trip"
    );
    // The bundled defaults are untouched underneath.
    assert!(loaded.rules.iter().any(|r| r.id == "disk_usage_high"));
}

/// Upsert over an existing `id` replaces that entry in place (one entry,
/// the new value) and keeps every other rule + the `[engine]` table.
#[test]
fn upsert_replaces_by_id_and_preserves_the_rest() {
    let existing = "[engine]\nwarmup_seconds = 9.0\n\n\
        [[rule]]\nid = \"disk_usage_high\"\nthreshold = 80.0\n\n\
        [[rule]]\nid = \"custom_keep\"\nmetric = \"ram_used_pct\"\nop = \">=\"\nthreshold = 70.0\nseverity = \"warn\"\n";
    let out =
        super::config::upsert_user_rule(Some(existing), &sample_rule("disk_usage_high", 95.0))
            .expect("a parseable document upserts");
    let entries = out.matches("[[rule]]").count();
    assert_eq!(entries, 2, "replace-in-place keeps two entries, got: {out}");
    assert!(out.contains("warmup_seconds = 9.0"), "got: {out}");
    assert!(out.contains("custom_keep"), "got: {out}");
    let loaded = load_rules(DEFAULT_RULES_TOML, Some(&out));
    assert!(
        loaded.warnings.is_empty(),
        "warnings: {:?}",
        loaded.warnings
    );
    let disk = loaded
        .rules
        .iter()
        .find(|r| r.id == "disk_usage_high")
        .expect("the edited default survives");
    assert_eq!(disk.threshold, Threshold::F(95.0));
    // The untouched custom rule still merges (appended over the defaults).
    assert!(loaded.rules.iter().any(|r| r.id == "custom_keep"));
}

/// Degraded, never fatal — for the caller: an unparseable existing
/// document is an `Err` (the editor surfaces it and keeps the session
/// config), and a non-table `'rule'` key is refused the same way.
#[test]
fn upsert_refuses_unparseable_documents() {
    let err = super::config::upsert_user_rule(Some("this is not = = toml"), &sample_rule("x", 1.0))
        .expect_err("garbage must not be rewritten");
    assert!(err.contains("parse error"), "got: {err}");
    let err = super::config::upsert_user_rule(Some("rule = 5\n"), &sample_rule("x", 1.0))
        .expect_err("a scalar 'rule' key must be refused");
    assert!(err.contains("array of tables"), "got: {err}");
}
