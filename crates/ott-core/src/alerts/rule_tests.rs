//! AL1 schema tests: serde shapes, op semantics, validation, auto labels.

use super::rule::{Metric, Op, Rule, Scope, Severity, Threshold};
use super::AlertEngine;

fn rule_from_toml(text: &str) -> Rule {
    let value: toml::Value = toml::from_str(text).expect("valid rule TOML");
    value.try_into::<Rule>().expect("valid rule")
}

/// Wrapper so enum/threshold serde can be exercised from a valid TOML
/// document (a bare scalar is not a top-level table).
#[derive(serde::Deserialize)]
struct Field<T> {
    field: T,
}

fn parse_toml<T: for<'de> serde::Deserialize<'de>>(text: &str) -> T {
    toml::from_str::<Field<T>>(text).expect("valid TOML").field
}

#[test]
fn op_eval_f64_pins_all_six_ops() {
    assert!(Op::Ge.eval_f64(90.0, 90.0));
    assert!(!Op::Gt.eval_f64(90.0, 90.0));
    assert!(Op::Gt.eval_f64(90.1, 90.0));
    assert!(Op::Le.eval_f64(90.0, 90.0));
    assert!(!Op::Lt.eval_f64(90.0, 90.0));
    assert!(Op::Eq.eval_f64(90.0, 90.0));
    assert!(Op::Ne.eval_f64(89.9, 90.0));
    // A NaN value is never true — every comparison (including `!=`) is
    // false, so a garbage sensor reading can never fire a rule.
    let nan = f64::NAN;
    for op in [Op::Ge, Op::Gt, Op::Le, Op::Lt, Op::Eq, Op::Ne] {
        assert!(!op.eval_f64(nan, 90.0), "{op:?} fired on NaN");
    }
}

#[test]
fn op_eval_bool_eq_ne_only() {
    assert!(Op::Eq.eval_bool(false, false));
    assert!(!Op::Eq.eval_bool(true, false));
    assert!(Op::Ne.eval_bool(true, false));
    // Ordering ops on bools are unreachable for valid rules (validation
    // rejects them) but stay total: never true.
    for op in [Op::Ge, Op::Gt, Op::Le, Op::Lt] {
        assert!(!op.eval_bool(true, false), "{op:?} fired on bool");
    }
}

#[test]
fn op_and_severity_serde_literals() {
    let op = parse_toml::<Op>("field = \">=\"");
    assert_eq!(op, Op::Ge);
    assert_eq!(Op::Ne.as_str(), "!=");
    let severity = parse_toml::<Severity>("field = \"crit\"");
    assert_eq!(severity, Severity::Crit);
    assert!(severity.is_crit());
    assert!(!Severity::Warn.is_crit());
    assert_eq!(Severity::Warn.as_str(), "warn");
}

#[test]
fn scope_serde_and_default() {
    assert_eq!(parse_toml::<Scope>("field = \"disk\""), Scope::Disk);
    assert_eq!(Scope::default(), Scope::Global);
    assert_eq!(parse_toml::<Scope>("field = \"host\""), Scope::Host);
}

#[test]
fn threshold_accepts_int_float_and_bool() {
    assert_eq!(parse_toml::<Threshold>("field = 90"), Threshold::F(90.0));
    assert_eq!(parse_toml::<Threshold>("field = 90.5"), Threshold::F(90.5));
    assert_eq!(
        parse_toml::<Threshold>("field = false"),
        Threshold::B(false)
    );
    // A string threshold is a user mistake — a hard error, not a degrade.
    assert!(toml::from_str::<Field<Threshold>>("field = \"90\"").is_err());
}

#[test]
fn threshold_as_f64_maps_bools() {
    assert_eq!(Threshold::F(90.0).as_f64(), 90.0);
    assert_eq!(Threshold::B(true).as_f64(), 1.0);
    assert_eq!(Threshold::B(false).as_f64(), 0.0);
}

#[test]
fn minimal_rule_fills_schema_defaults() {
    let rule = rule_from_toml(
        r#"
        id = "hot"
        metric = "cpu_temp_c"
        op = ">="
        threshold = 90.0
        severity = "crit"
        "#,
    );
    assert_eq!(rule.for_seconds, 0.0);
    assert_eq!(rule.cooldown_seconds, 300.0);
    assert!(rule.desktop_notify);
    assert!(rule.enabled);
    assert_eq!(rule.scope, Scope::Global);
    assert_eq!(rule.label, None);
    assert_eq!(rule.message, None);
    assert!(rule.validate().is_ok());
}

#[test]
fn validate_rejects_bad_rules() {
    let base = |id: &str| Rule {
        id: id.to_string(),
        metric: Metric::CpuTempC,
        op: Op::Ge,
        threshold: Threshold::F(90.0),
        for_seconds: 10.0,
        cooldown_seconds: 300.0,
        severity: Severity::Crit,
        desktop_notify: true,
        enabled: true,
        label: None,
        scope: Scope::Global,
        message: None,
    };
    let mut rule = base("ok");
    assert!(rule.validate().is_ok());

    rule.id = "  ".to_string();
    assert!(rule.validate().is_err(), "empty id must reject");
    rule = base("ok");
    rule.for_seconds = -1.0;
    assert!(rule.validate().is_err(), "negative for_seconds must reject");
    rule = base("ok");
    rule.cooldown_seconds = f64::NAN;
    assert!(rule.validate().is_err(), "NaN cooldown must reject");
    rule = base("ok");
    rule.threshold = Threshold::F(f64::NAN);
    assert!(rule.validate().is_err(), "NaN threshold must reject");

    // Bool metric: only ==/!= with true/false thresholds.
    rule = base("ok");
    rule.metric = Metric::PingUp;
    rule.op = Op::Eq;
    rule.threshold = Threshold::B(false);
    assert!(rule.validate().is_ok(), "ping_up == false is valid");
    rule.op = Op::Ge;
    assert!(rule.validate().is_err(), "bool metric rejects >=");
    rule = base("ok");
    rule.metric = Metric::PingUp;
    rule.threshold = Threshold::F(0.0);
    assert!(
        rule.validate().is_err(),
        "bool metric rejects float threshold"
    );

    // Numeric metric rejects a bool threshold.
    rule = base("ok");
    rule.threshold = Threshold::B(true);
    assert!(
        rule.validate().is_err(),
        "numeric metric rejects bool threshold"
    );
}

#[test]
fn auto_label_uses_metric_and_severity() {
    let mut rule = rule_from_toml(
        r#"
        id = "disk_full"
        metric = "disk_used_pct"
        op = ">="
        threshold = 90.0
        severity = "warn"
        "#,
    );
    assert_eq!(rule.label_or_auto(), "Disk usage warning");
    rule.severity = Severity::Crit;
    assert_eq!(rule.label_or_auto(), "Disk usage critical");
    rule.label = Some("  ".to_string());
    assert_eq!(
        rule.label_or_auto(),
        "Disk usage critical",
        "blank label falls back"
    );
    rule.label = Some("Disk nearly full".to_string());
    assert_eq!(rule.label_or_auto(), "Disk nearly full");
}

#[test]
fn threshold_text_formats_views() {
    let mut rule = rule_from_toml(
        r#"
        id = "hot"
        metric = "cpu_temp_c"
        op = ">="
        threshold = 90.0
        severity = "crit"
        "#,
    );
    assert_eq!(rule.threshold_text(), "90");
    rule.threshold = Threshold::F(90.5);
    assert_eq!(rule.threshold_text(), "90.5");
    rule.threshold = Threshold::B(false);
    assert_eq!(rule.threshold_text(), "false");
}

#[test]
fn rule_toml_roundtrip() {
    let rule = rule_from_toml(
        r#"
        id = "net_down"
        metric = "ping_up"
        op = "=="
        threshold = false
        for_seconds = 30.0
        cooldown_seconds = 300.0
        severity = "crit"
        desktop_notify = true
        scope = "host"
        label = "Network down"
        "#,
    );
    let text = toml::to_string(&rule).expect("serialize");
    let back: Rule = toml::from_str(&text).expect("roundtrip");
    assert_eq!(back, rule);
}

/// SA3: the Group A variants serialize snake_case, carry display names +
/// units, and validate as plain numeric metrics (no bool restriction).
#[test]
fn group_a_metrics_serialize_label_and_unit() {
    assert_eq!(
        parse_toml::<Metric>("field = \"net_util_pct\""),
        Metric::NetUtilPct
    );
    assert_eq!(
        parse_toml::<Metric>("field = \"disk_busy_pct\""),
        Metric::DiskBusyPct
    );
    assert_eq!(Metric::NetUtilPct.display_name(), "Network utilization");
    assert_eq!(Metric::DiskBusyPct.display_name(), "Disk busy");
    assert_eq!(Metric::NetUtilPct.unit(), "%");
    assert_eq!(Metric::DiskBusyPct.unit(), "%");
    assert!(!Metric::NetUtilPct.is_bool());
    assert!(!Metric::DiskBusyPct.is_bool());
    // A rule over a new metric parses, validates, and auto-labels.
    let rule = rule_from_toml(
        r#"
        id = "net_busy"
        metric = "net_util_pct"
        op = ">="
        threshold = 70.0
        severity = "warn"
        "#,
    );
    assert!(rule.validate().is_ok());
    assert_eq!(rule.label_or_auto(), "Network utilization warning");
}

/// SA4: the Group B variants serialize snake_case (the spec's proposed
/// rule ids), carry display names + units, and validate as plain numeric
/// metrics (no bool restriction).
#[test]
fn group_b_metrics_serialize_label_and_unit() {
    let cases = [
        ("cpu_iowait_pct", Metric::CpuIowaitPct, "CPU iowait", "%"),
        ("load_per_core", Metric::LoadPerCore, "Load per core", ""),
        (
            "cpu_pressure_pct",
            Metric::CpuPressurePct,
            "CPU pressure",
            "%",
        ),
        (
            "mem_pressure_pct",
            Metric::MemPressurePct,
            "Memory pressure",
            "%",
        ),
        (
            "io_pressure_pct",
            Metric::IoPressurePct,
            "I/O pressure",
            "%",
        ),
        ("disk_inodes_pct", Metric::DiskInodesPct, "Disk inodes", "%"),
        ("net_err_rate", Metric::NetErrRate, "Network errors", "/s"),
        (
            "zombie_proc_count",
            Metric::ZombieProcCount,
            "Zombie processes",
            "",
        ),
        (
            "d_state_proc_count",
            Metric::DStateProcCount,
            "D-state processes",
            "",
        ),
    ];
    for (toml_name, metric, display, unit) in cases {
        assert_eq!(
            parse_toml::<Metric>(&format!("field = \"{toml_name}\"")),
            metric,
            "{toml_name} must deserialize"
        );
        assert_eq!(metric.display_name(), display);
        assert_eq!(metric.unit(), unit);
        assert!(!metric.is_bool());
    }
    // A rule over a Group B metric parses, validates, and auto-labels.
    let rule = rule_from_toml(
        r#"
        id = "iowait_watch"
        metric = "cpu_iowait_pct"
        op = ">="
        threshold = 30.0
        severity = "warn"
        "#,
    );
    assert!(rule.validate().is_ok());
    assert_eq!(rule.label_or_auto(), "CPU iowait warning");
}

#[test]
fn engine_load_reports_skipped_rule_warnings() {
    // Smoke: the engine surfaces loader warnings for a bad user rule
    // (the full merge matrix lives in `config_tests`).
    let user = r#"
        [[rule]]
        id = "bad_metric"
        metric = "quantum_flux"
        op = ">="
        threshold = 1.0
        severity = "crit"
        "#;
    let engine = AlertEngine::load(super::config::DEFAULT_RULES_TOML, Some(user));
    assert!(engine
        .warnings()
        .iter()
        .any(|w| w.contains("bad_metric") && w.contains("skipped")));
    assert!(engine.rules_view().iter().all(|v| v.id != "bad_metric"));
}
