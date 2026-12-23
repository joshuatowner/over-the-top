//! AL2: the platform-neutral notification description (E19 §6/§7) —
//! severity→urgency tone mapping plus the rule `message`-template
//! rendering the [`Rule::message`] schema deferred here: plain
//! `{placeholder}` substitution only, **no shell, no templating
//! engine** (E19 §7).

use crate::alerts::{AlertEvent, Rule, Severity};

/// Platform-neutral notification description (E19 §6/§7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSpec {
    /// Title — the rule's display label (E19 §7: `Title: {label}`).
    pub title: String,
    /// Body — the rendered `message` template, or the auto-generated
    /// `<metric> (<scope>) at <value><unit> <op> <threshold><unit> for
    /// <Ns>` line when the rule carries no template.
    pub body: String,
    /// The firing rule's severity — drives [`NotificationSpec::tone`].
    pub severity: Severity,
}

/// Urgency/persistence tone (E19 §7 — iStat Menus' temporary-vs-
/// persistent lesson mapped onto OTT severity).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationTone {
    /// `warn` — transient banner (XDG: `Urgency::Normal` + 8 s
    /// timeout); resource pressure is informational and self-dismissing.
    Transient,
    /// `crit` — persistent until dismissed (XDG: `Urgency::Critical` +
    /// `Timeout::Never` — the reliable persistence knob across servers;
    /// `Hint::Resident` is server-dependent and XDG-only, E19 §1.3).
    Persistent,
}

impl NotificationSpec {
    /// Build from a fired event plus the rule that produced it — the
    /// AL4 sink's glue: title = the rule's label ([`Rule::label_or_auto`]),
    /// body = the rendered `message` template or the auto line. Only
    /// `Fired` transitions deliver (E19 §7); a `Resolved` here is a
    /// caller bug and degrades to a label-only body, never panics.
    pub fn from_fired(event: &AlertEvent, rule: &Rule) -> Self {
        let title = rule.label_or_auto();
        let severity = event.severity();
        let body = match event {
            AlertEvent::Fired {
                value,
                threshold,
                for_seconds,
                ..
            } => {
                let scope = event.scope().unwrap_or("").to_string();
                match rule.message.as_deref() {
                    Some(template) => render_template(
                        template,
                        &RenderCtx {
                            value: fmt_num(*value),
                            threshold: fmt_num(*threshold),
                            unit: rule.metric.unit(),
                            scope: scope.clone(),
                            label: title.clone(),
                        },
                    ),
                    None => auto_body(rule, &scope, *value, *threshold, *for_seconds),
                }
            }
            AlertEvent::Resolved { .. } => title.clone(),
        };
        Self {
            title,
            body,
            severity,
        }
    }

    /// The canned settings test-alert spec (E19 §7 — iStat-style
    /// verification of the whole pipeline). Transient: a test must
    /// never leave a persistent notification on screen.
    pub fn test_alert() -> Self {
        Self {
            title: "Over-the-Top test alert".to_string(),
            body: "If you can see this, desktop notifications are working.".to_string(),
            severity: Severity::Warn,
        }
    }

    /// The E19 §7 severity→urgency mapping: `crit` ⇒ persistent /
    /// critical, `warn` ⇒ transient / normal.
    pub fn tone(&self) -> NotificationTone {
        if self.severity.is_crit() {
            NotificationTone::Persistent
        } else {
            NotificationTone::Transient
        }
    }
}

/// The substituted placeholder values for one template render.
struct RenderCtx {
    value: String,
    threshold: String,
    unit: &'static str,
    scope: String,
    label: String,
}

/// Plain `{placeholder}` substitution (E19 §3/§7): `{value}`
/// `{threshold}` `{unit}` `{scope}` `{label}`. Unknown placeholders
/// stay verbatim — the template is the user's text (honest degrade).
/// Bool metrics render as `1`/`0` (the E19 §6 event mapping).
fn render_template(template: &str, ctx: &RenderCtx) -> String {
    template
        .replace("{value}", &ctx.value)
        .replace("{threshold}", &ctx.threshold)
        .replace("{unit}", ctx.unit)
        .replace("{scope}", &ctx.scope)
        .replace("{label}", &ctx.label)
}

/// The template-less auto body (E19 §7's example shape):
/// `Disk usage (sda) at 91% >= 90% for 60s`.
fn auto_body(rule: &Rule, scope: &str, value: f64, threshold: f64, for_seconds: f64) -> String {
    let unit = rule.metric.unit();
    let scope = if scope.is_empty() {
        String::new()
    } else {
        format!(" ({scope})")
    };
    format!(
        "{}{scope} at {} {} {} for {}s",
        rule.metric.display_name(),
        with_unit(fmt_num(value), unit),
        rule.op.as_str(),
        with_unit(fmt_num(threshold), unit),
        fmt_num(for_seconds),
    )
}

/// Append a unit unless the metric carries none (bool state metrics).
fn with_unit(num: String, unit: &str) -> String {
    if unit.is_empty() {
        num
    } else {
        format!("{num}{unit}")
    }
}

/// Integer-trimmed float grammar shared with
/// [`Rule::threshold_text`] (`90` not `90.0`).
fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.is_finite() {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
