//! AL2 tests: the notification spec/tone contract (E19 §7 severity
//! mapping + template rendering) and the always-compiled sinks.

use std::time::SystemTime;

use super::sinks::{MockNotifier, NoopNotifier};
use super::spec::{NotificationSpec, NotificationTone};
use super::{AlertNotifier, NotifyError};
use crate::alerts::{AlertEvent, Metric, Op, Rule, Scope, Severity, Threshold};

fn rule(severity: Severity, label: Option<&str>, message: Option<&str>) -> Rule {
    Rule {
        id: "test_rule".to_string(),
        metric: Metric::DiskUsedPct,
        op: Op::Ge,
        threshold: Threshold::F(90.0),
        for_seconds: 60.0,
        cooldown_seconds: 3600.0,
        severity,
        desktop_notify: true,
        enabled: true,
        label: label.map(str::to_string),
        scope: Scope::Disk,
        message: message.map(str::to_string),
    }
}

fn fired(scope: Option<&str>, severity: Severity, value: f64, threshold: f64) -> AlertEvent {
    AlertEvent::Fired {
        rule_id: "test_rule".to_string(),
        scope: scope.map(str::to_string),
        severity,
        metric: Metric::DiskUsedPct,
        value,
        threshold,
        for_seconds: 60.0,
        at: SystemTime::now(),
    }
}

/// E19 §7: `crit` ⇒ persistent/critical urgency, `warn` ⇒ transient/
/// normal — the iStat temporary-vs-persistent mapping.
#[test]
fn tone_maps_severity() {
    let crit = NotificationSpec {
        title: "t".into(),
        body: "b".into(),
        severity: Severity::Crit,
    };
    let warn = NotificationSpec {
        title: "t".into(),
        body: "b".into(),
        severity: Severity::Warn,
    };
    assert_eq!(crit.tone(), NotificationTone::Persistent);
    assert_eq!(warn.tone(), NotificationTone::Transient);
}

/// `from_fired`: title = the rule label, body = the rendered template
/// with every E19 §3 placeholder substituted (integer-trimmed grammar).
#[test]
fn from_fired_renders_template() {
    let rule = rule(
        Severity::Crit,
        Some("Disk critical"),
        Some("Disk {scope} at {value}{unit} ({threshold}{unit}) — {label}"),
    );
    let spec = NotificationSpec::from_fired(&fired(Some("sda"), Severity::Crit, 91.0, 90.0), &rule);
    assert_eq!(spec.title, "Disk critical");
    assert_eq!(spec.body, "Disk sda at 91% (90%) — Disk critical");
    assert_eq!(spec.severity, Severity::Crit);
}

/// Template-less rules get the E19 §7 auto line (scope in parens).
#[test]
fn from_fired_auto_body_scoped() {
    let rule = rule(Severity::Warn, None, None);
    let spec = NotificationSpec::from_fired(&fired(Some("sda"), Severity::Warn, 91.5, 90.0), &rule);
    assert_eq!(spec.title, "Disk usage warning");
    assert_eq!(spec.body, "Disk usage (sda) at 91.5% >= 90% for 60s");
}

/// Global scope omits the scope parens entirely.
#[test]
fn from_fired_auto_body_global() {
    let mut rule = rule(Severity::Warn, None, None);
    rule.metric = Metric::RamUsedPct;
    rule.scope = Scope::Global;
    let spec = NotificationSpec::from_fired(&fired(None, Severity::Warn, 91.0, 90.0), &rule);
    assert_eq!(spec.body, "RAM usage at 91% >= 90% for 60s");
}

/// Bool metrics carry no unit and render `1`/`0` (E19 §6 mapping) —
/// no stray double spaces.
#[test]
fn from_fired_bool_metric_no_unit() {
    let mut rule = rule(Severity::Crit, None, None);
    rule.metric = Metric::PingUp;
    rule.op = Op::Eq;
    rule.threshold = Threshold::B(false);
    rule.for_seconds = 30.0;
    let event = AlertEvent::Fired {
        rule_id: "test_rule".to_string(),
        scope: Some("host1".to_string()),
        severity: Severity::Crit,
        metric: Metric::PingUp,
        value: 0.0,
        threshold: 0.0,
        for_seconds: 30.0,
        at: SystemTime::now(),
    };
    let spec = NotificationSpec::from_fired(&event, &rule);
    assert_eq!(spec.body, "Ping connectivity (host1) at 0 == 0 for 30s");
}

/// Unknown placeholders stay verbatim — the template is the user's
/// text (honest degrade, E19 §3 philosophy).
#[test]
fn unknown_placeholder_verbatim() {
    let rule = rule(Severity::Warn, None, Some("{value} {nope} {unit}"));
    let spec = NotificationSpec::from_fired(&fired(None, Severity::Warn, 91.0, 90.0), &rule);
    assert_eq!(spec.body, "91 {nope} %");
}

/// A `Resolved` event must never panic (the sink only delivers `Fired`);
/// it degrades to a label-only body.
#[test]
fn resolved_degrades_to_label() {
    let rule = rule(Severity::Warn, Some("RAM warning"), None);
    let event = AlertEvent::Resolved {
        rule_id: "test_rule".to_string(),
        scope: None,
        severity: Severity::Warn,
        duration: std::time::Duration::from_secs(5),
        at: SystemTime::now(),
    };
    let spec = NotificationSpec::from_fired(&event, &rule);
    assert_eq!(spec.body, "RAM warning");
}

/// The canned settings test alert (E19 §7): transient — a test must
/// never leave a persistent notification on screen.
#[test]
fn test_alert_is_transient() {
    let spec = NotificationSpec::test_alert();
    assert_eq!(spec.tone(), NotificationTone::Transient);
    assert_eq!(spec.severity, Severity::Warn);
    assert!(!spec.title.is_empty() && !spec.body.is_empty());
}

/// `NoopNotifier`: never available, never fails, never delivers.
#[test]
fn noop_is_silent_fallback() {
    let noop = NoopNotifier;
    assert!(!noop.available());
    assert_eq!(noop.send(&NotificationSpec::test_alert()), Ok(()));
    assert_eq!(noop.send_test_alert(), Ok(()));
}

/// `MockNotifier` records every delivered spec in order.
#[test]
fn mock_records_specs() {
    let mock = MockNotifier::new();
    assert!(mock.available());
    let a = NotificationSpec::test_alert();
    let b = NotificationSpec {
        title: "b".into(),
        body: "b".into(),
        severity: Severity::Crit,
    };
    mock.send(&a).unwrap();
    mock.send(&b).unwrap();
    assert_eq!(mock.sent_count(), 2);
    assert_eq!(mock.sent(), vec![a.clone(), b.clone()]);
    assert_eq!(mock.last(), Some(b));
    mock.clear();
    assert_eq!(mock.sent_count(), 0);
    assert_eq!(mock.last(), None);
}

/// Availability is a runtime knob (headless simulation).
#[test]
fn mock_availability_knob() {
    let mock = MockNotifier::with_available(false);
    assert!(!mock.available());
    mock.set_available(true);
    assert!(mock.available());
}

/// Failure injection backs the sink's error-logging path (E19 §7:
/// `send` errors are logged, never propagated into the engine).
#[test]
fn mock_failure_injection() {
    let mock = MockNotifier::new();
    mock.fail_with(Some(NotifyError::Backend("boom".into())));
    assert_eq!(
        mock.send(&NotificationSpec::test_alert()),
        Err(NotifyError::Backend("boom".into()))
    );
    assert_eq!(mock.sent_count(), 0);
    mock.clear();
    assert_eq!(mock.send(&NotificationSpec::test_alert()), Ok(()));
}

/// The trait's default `send_test_alert` delivers the canned spec —
/// the settings button works on every sink for free.
#[test]
fn mock_test_alert_default_impl() {
    let mock = MockNotifier::new();
    mock.send_test_alert().unwrap();
    assert_eq!(mock.last(), Some(NotificationSpec::test_alert()));
}
