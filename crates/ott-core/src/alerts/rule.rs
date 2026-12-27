//! AL1: the alerts rule schema (E19 §3/§4) — TOML serde, validation, and
//! the merge-friendly field defaults.
//!
//! One threshold per rule + a `severity` on the rule (Glances' tri-level
//! `careful/warning/critical` is deliberately **not** adopted — E19 §1.1:
//! simpler and composable; users write two rules if they want two levels).
//! Direction is expressed by choosing the `op` (`disk_free_pct <= 10`), so
//! Glances' `direction` flag is redundant (E19 §1.1).
//!
//! Validation follows the Glances v5 philosophy — **degraded, never fatal**
//! (E19 §3): a rule with an unknown metric/op/severity, an op/metric-kind
//! mismatch, a NaN threshold, a negative duration, a duplicate `id`, or an
//! unknown field is *skipped* by the loader with a warning; the engine keeps
//! running with the rest.

use serde::{Deserialize, Serialize};

/// A monitored metric (E19 §4 catalog — v1 + the SA3 Group A additions
/// ([`Metric::DiskBusyPct`] / [`Metric::NetUtilPct`], riding
/// already-collected telemetry) + the SA4 Group B additions (the cheap
/// zero-shell procfs/sysinfo collectors: iowait, load per core, PSI,
/// inodes, net errors+drops, Z/D process counts)).
///
/// Every metric already has a collector in ott-core / the v2 snapshot;
/// adding one is a single enum variant + one collector mapping. Boolean
/// metrics ([`Metric::is_bool`]) accept only `==` / `!=` with `true`/`false`
/// thresholds (E19 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Global CPU usage, 0–100 %.
    CpuUsagePct,
    /// CPU package temperature, °C. Dormant where no sensor (many CPUs/VMs).
    CpuTempC,
    /// GPU usage, 0–100 %. Dormant without a GPU.
    GpuUsagePct,
    /// GPU temperature, °C. Dormant without a sensor.
    GpuTempC,
    /// Physical RAM usage, 0–100 %.
    RamUsedPct,
    /// Swap usage, 0–100 %. Dormant when no swap.
    SwapUsedPct,
    /// Mounted-filesystem usage, 0–100 % (`scope = "disk"`, per mount).
    DiskUsedPct,
    /// Device I/O busy percent, 0–100 % (`scope = "disk"`, per device) —
    /// the 1 Hz disk-I/O tracker's `ms_doing_io` ratio (SA3 Group A;
    /// beyond Glances, which has no busy-% stat).
    DiskBusyPct,
    /// Network link utilization, 0–100 % — the busier direction's byte
    /// rate against the detected link speed (SA3 Group A). Dormant when
    /// the link speed is unknown (virtual interfaces), mirroring
    /// Glances' "no bit-rate alert without detected speed".
    NetUtilPct,
    /// Ping probe liveness (`scope = "host"`); `== false` means down.
    PingUp,
    /// Ping probe round-trip latency, ms (`scope = "host"`; optional).
    PingLatencyMs,
    /// Battery state of charge, 0–100 %. Dormant on desktops (E06 parity).
    BatterySocPct,
    /// CPU iowait, 0–100 % — the `/proc/stat` aggregate line's delta
    /// ticks (SA4 Group B). Dormant off-Linux.
    CpuIowaitPct,
    /// 1-minute load average per logical core (SA4 Group B — the
    /// normalized `load_per_core`, so one threshold works on every
    /// machine). Dimensionless; `None`-prone where the platform reports
    /// no load average (Windows).
    LoadPerCore,
    /// CPU pressure stall, 0–100 % — the kernel PSI `some avg10` of
    /// `/proc/pressure/cpu` (SA4 Group B). Dormant without PSI
    /// (kernel < 4.20 / no `CONFIG_PSI`) or off-Linux.
    CpuPressurePct,
    /// Memory pressure stall, 0–100 % — PSI `some avg10` of
    /// `/proc/pressure/memory` (SA4 Group B). Same dormancy as
    /// [`Metric::CpuPressurePct`].
    MemPressurePct,
    /// I/O pressure stall, 0–100 % — PSI `some avg10` of
    /// `/proc/pressure/io` (SA4 Group B). Same dormancy as
    /// [`Metric::CpuPressurePct`].
    IoPressurePct,
    /// Mounted-filesystem inode usage, 0–100 % (`scope = "disk"`, per
    /// mount — SA4 Group B, from the same statvfs as
    /// [`Metric::DiskUsedPct`]). Dormant when the filesystem reports no
    /// inodes or the sample fails.
    DiskInodesPct,
    /// Network errors + drops per second, summed across interfaces
    /// (SA4 Group B — the `/proc/net/dev` rate; Glances alerts on
    /// errors only, OTT adds drops). Dormant off-Linux / before the
    /// first valid window.
    NetErrRate,
    /// Zombie (`Z`) process count (SA4 Group B — Glances'
    /// `status_critical=Z,D` prior art). Dormant before the first
    /// process walk or off-Linux.
    ZombieProcCount,
    /// Uninterruptible-sleep (`D`) process count (SA4 Group B — the
    /// IO-stall prior art; sysinfo maps Linux `D` to
    /// `ProcessStatus::UninterruptibleDiskSleep`). Same dormancy as
    /// [`Metric::ZombieProcCount`].
    DStateProcCount,
}

impl Metric {
    /// `true` for state (bool) metrics — they accept only `==` / `!=` with
    /// `true`/`false` thresholds (E19 §3 compatibility rule).
    pub fn is_bool(self) -> bool {
        matches!(self, Metric::PingUp)
    }

    /// Human-readable name for auto-generated labels (E19 §7:
    /// `Disk usage critical`) and the future rule editor.
    pub fn display_name(self) -> &'static str {
        match self {
            Metric::CpuUsagePct => "CPU usage",
            Metric::CpuTempC => "CPU temperature",
            Metric::GpuUsagePct => "GPU usage",
            Metric::GpuTempC => "GPU temperature",
            Metric::RamUsedPct => "RAM usage",
            Metric::SwapUsedPct => "Swap usage",
            Metric::DiskUsedPct => "Disk usage",
            Metric::DiskBusyPct => "Disk busy",
            Metric::NetUtilPct => "Network utilization",
            Metric::PingUp => "Ping connectivity",
            Metric::PingLatencyMs => "Ping latency",
            Metric::BatterySocPct => "Battery charge",
            Metric::CpuIowaitPct => "CPU iowait",
            Metric::LoadPerCore => "Load per core",
            Metric::CpuPressurePct => "CPU pressure",
            Metric::MemPressurePct => "Memory pressure",
            Metric::IoPressurePct => "I/O pressure",
            Metric::DiskInodesPct => "Disk inodes",
            Metric::NetErrRate => "Network errors",
            Metric::ZombieProcCount => "Zombie processes",
            Metric::DStateProcCount => "D-state processes",
        }
    }

    /// Natural unit for notification messages (`{unit}` placeholder,
    /// E19 §3/§7); bool state metrics carry no unit (`""`).
    pub fn unit(self) -> &'static str {
        match self {
            Metric::CpuTempC | Metric::GpuTempC => "°C",
            Metric::CpuUsagePct
            | Metric::GpuUsagePct
            | Metric::RamUsedPct
            | Metric::SwapUsedPct
            | Metric::DiskUsedPct
            | Metric::DiskBusyPct
            | Metric::NetUtilPct
            | Metric::BatterySocPct
            | Metric::CpuIowaitPct
            | Metric::CpuPressurePct
            | Metric::MemPressurePct
            | Metric::IoPressurePct
            | Metric::DiskInodesPct => "%",
            Metric::PingLatencyMs => "ms",
            Metric::NetErrRate => "/s",
            Metric::PingUp
            | Metric::LoadPerCore
            | Metric::ZombieProcCount
            | Metric::DStateProcCount => "",
        }
    }
}

/// Comparison operator (E19 §4). Serialized as the literal TOML strings
/// `>=`, `>`, `<=`, `<`, `==`, `!=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Op {
    /// `value >= threshold`.
    #[serde(rename = ">=")]
    Ge,
    /// `value > threshold`.
    #[serde(rename = ">")]
    Gt,
    /// `value <= threshold`.
    #[serde(rename = "<=")]
    Le,
    /// `value < threshold`.
    #[serde(rename = "<")]
    Lt,
    /// `value == threshold`.
    #[serde(rename = "==")]
    Eq,
    /// `value != threshold`.
    #[serde(rename = "!=")]
    Ne,
}

impl Op {
    /// The literal TOML spelling of this operator.
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Ge => ">=",
            Op::Gt => ">",
            Op::Le => "<=",
            Op::Lt => "<",
            Op::Eq => "==",
            Op::Ne => "!=",
        }
    }

    /// Numeric comparison. A NaN *value* is never true (every comparison —
    /// including `!=` — yields `false`), so a garbage sensor reading can
    /// never fire a rule.
    pub fn eval_f64(self, value: f64, threshold: f64) -> bool {
        if value.is_nan() {
            return false;
        }
        match self {
            Op::Ge => value >= threshold,
            Op::Gt => value > threshold,
            Op::Le => value <= threshold,
            Op::Lt => value < threshold,
            Op::Eq => value == threshold,
            Op::Ne => value != threshold,
        }
    }

    /// Boolean comparison (bool metrics only accept `Eq`/`Ne` — enforced at
    /// validation time, so the other arms are unreachable for valid rules
    /// but stay total here).
    pub fn eval_bool(self, value: bool, threshold: bool) -> bool {
        match self {
            Op::Ge | Op::Gt | Op::Le | Op::Lt => false,
            Op::Eq => value == threshold,
            Op::Ne => value != threshold,
        }
    }
}

/// Rule severity (E19 §3): `warn` ⇒ transient/informational pressure,
/// `crit` ⇒ persistent, must-not-be-missed (iStat Menus' temporary-vs-
/// persistent lesson; the HUD maps `crit` to the reserved `#c40606` red).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Resource pressure — informational, self-dismissing.
    Warn,
    /// Hardware/availability risk — persistent until dismissed.
    Crit,
}

impl Severity {
    /// The literal TOML spelling (`"warn"` / `"crit"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Warn => "warn",
            Severity::Crit => "crit",
        }
    }

    /// `true` for the critical severity (the only red-eligible tone).
    pub fn is_crit(self) -> bool {
        matches!(self, Severity::Crit)
    }
}

/// Rule instantiation scope (E19 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Exactly one instance (the default).
    #[default]
    Global,
    /// One instance per discovered disk/mount, keyed by device name.
    Disk,
    /// One instance per ping target.
    Host,
}

/// A rule threshold: a float for numeric metrics, a bool for state metrics
/// (`ping_up == false`). Deserialized from either TOML shape; the kind
/// compatibility with [`Metric`] is checked by [`Rule::validate`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Threshold {
    /// Numeric threshold (NaN is rejected at validation time).
    F(f64),
    /// Boolean threshold for [`Metric::is_bool`] metrics.
    B(bool),
}

impl Threshold {
    /// The threshold as an `f64` for event/view-model payloads (bool
    /// metrics map `true` → 1.0, `false` → 0.0 — E19 §6 events carry
    /// `threshold: f64`).
    pub fn as_f64(self) -> f64 {
        match self {
            Threshold::F(v) => v,
            Threshold::B(b) => f64::from(b),
        }
    }

    /// The threshold formatted for views/messages (`90` / `90.5` / `true` —
    /// integer-trimmed; the AL5 rule editor + notification bodies share it).
    pub fn text(self) -> String {
        match self {
            Threshold::F(v) => {
                if v == v.trunc() && v.is_finite() {
                    format!("{}", v as i64)
                } else {
                    format!("{v}")
                }
            }
            Threshold::B(b) => b.to_string(),
        }
    }
}

impl Serialize for Threshold {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Threshold::F(v) => serializer.serialize_f64(*v),
            Threshold::B(b) => serializer.serialize_bool(*b),
        }
    }
}

/// Accepts TOML integers, floats, and bools; anything else is a hard error
/// (a string threshold is a user mistake, not a degrade case).
struct ThresholdVisitor;

impl serde::de::Visitor<'_> for ThresholdVisitor {
    type Value = Threshold;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a number or a boolean threshold")
    }

    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Threshold, E> {
        Ok(Threshold::F(v as f64))
    }

    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Threshold, E> {
        Ok(Threshold::F(v as f64))
    }

    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Threshold, E> {
        Ok(Threshold::F(v))
    }

    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Threshold, E> {
        Ok(Threshold::B(v))
    }
}

impl<'de> Deserialize<'de> for Threshold {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Threshold, D::Error> {
        deserializer.deserialize_any(ThresholdVisitor)
    }
}

/// One alert rule (E19 §3 schema).
///
/// `id` is the required, unique merge key; `enabled`/`desktop_notify`
/// default to `true`, `scope` to `"global"`, `label`/`message` are optional
/// (the label auto-generates from the metric + severity when absent).
/// Unknown fields make the whole rule fail deserialization — the loader
/// skips it with a warning (E19 §1.1 layering rule).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Required, unique, merge key (E19 §3).
    pub id: String,
    /// The monitored metric (E19 §4 catalog).
    pub metric: Metric,
    /// Comparison operator — carries the direction (E19 §4).
    pub op: Op,
    /// Threshold; float for numeric metrics, bool for state metrics.
    pub threshold: Threshold,
    /// Debounce: the condition must stay true *continuously* for this long
    /// before firing (any false sample resets the timer — no sliding-window
    /// averaging in v1, E19 §3). `0` fires on the first true sample.
    #[serde(default)]
    pub for_seconds: f64,
    /// Re-fire suppression after a resolve (E19 §5.4 anti-flap gate).
    #[serde(default = "default_cooldown_seconds")]
    pub cooldown_seconds: f64,
    /// `"warn"` | `"crit"` — the notification urgency + HUD tone.
    pub severity: Severity,
    /// Deliver this rule's transitions to the desktop notifier (AL2 sink).
    #[serde(default = "default_yes")]
    pub desktop_notify: bool,
    /// Disabled rules are never evaluated (and their firing instances are
    /// retired — E19 §3 silencing contract).
    #[serde(default = "default_yes")]
    pub enabled: bool,
    /// Optional display label; auto-generated from metric + severity when
    /// absent (E19 §3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `"global"` (default) | `"disk"` | `"host"` instantiation scope
    /// (E19 §3.1).
    #[serde(default)]
    pub scope: Scope,
    /// Optional plain-text message template with `{value}` `{threshold}`
    /// `{unit}` `{scope}` `{label}` placeholders — rendered by
    /// [`NotificationSpec::from_fired`](crate::alerts::NotificationSpec::from_fired)
    /// (AL2), plain string substitution only, no shell, no templating
    /// engine (E19 §7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

fn default_cooldown_seconds() -> f64 {
    300.0
}

fn default_yes() -> bool {
    true
}

impl Rule {
    /// E19 §3 field validation — `Err(reason)` marks the rule for skipping
    /// (degraded, never fatal).
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("empty id".to_string());
        }
        if self.for_seconds.is_nan() || self.for_seconds < 0.0 {
            return Err(format!("negative/NaN for_seconds {}", self.for_seconds));
        }
        if self.cooldown_seconds.is_nan() || self.cooldown_seconds < 0.0 {
            return Err(format!(
                "negative/NaN cooldown_seconds {}",
                self.cooldown_seconds
            ));
        }
        match (self.metric.is_bool(), self.threshold) {
            (true, Threshold::B(_)) | (false, Threshold::F(_)) => {}
            (true, Threshold::F(_)) => {
                return Err("bool metric requires a true/false threshold".to_string())
            }
            (false, Threshold::B(_)) => {
                return Err("numeric metric requires a numeric threshold".to_string())
            }
        }
        if let Threshold::F(v) = self.threshold {
            if v.is_nan() {
                return Err("NaN threshold".to_string());
            }
        }
        if self.metric.is_bool() && !matches!(self.op, Op::Eq | Op::Ne) {
            return Err(format!(
                "bool metric '{}' accepts only == / != (got '{}')",
                self.metric_display(),
                self.op.as_str()
            ));
        }
        Ok(())
    }

    /// The display label: the rule's own `label` when set, else the
    /// auto-generated `<metric display name> <severity word>` (E19 §7 —
    /// e.g. `Disk usage critical`).
    pub fn label_or_auto(&self) -> String {
        if let Some(label) = self.label.as_deref() {
            if !label.trim().is_empty() {
                return label.to_string();
            }
        }
        let word = if self.severity.is_crit() {
            "critical"
        } else {
            "warning"
        };
        format!("{} {}", self.metric.display_name(), word)
    }

    /// The threshold formatted for views/messages (`90` / `true`).
    pub fn threshold_text(&self) -> String {
        self.threshold.text()
    }

    /// Stable metric-name helper for warning/error messages.
    fn metric_display(&self) -> String {
        self.metric.display_name().to_string()
    }
}
