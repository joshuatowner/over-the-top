//! SA4 line-budget split: the alerts pill-grammar free helpers — the
//! pill subject (E19 §12), the ping-latency row derivation (SA3), and
//! the readout formatting. Pure functions over the metric/badge types;
//! the engine-side wiring stays in `alerts.rs`.

use crate::widgets::net_status::{BadgeOutcome, BadgeState};
use ott_core::alerts::{Metric, MetricValue};
use ott_core::display_label;

/// AL4: the pill subject (E19 §12): the scope key uppercased (`sdb2` →
/// `SDB2`), else the metric's compact short name (`CPU_TEMP`, `PING`).
/// Q6: a disk scope's `mapper/` join prefix strips in the display — the
/// alert's scope key (rule identity) stays the internal label.
pub(super) fn pill_subject(scope: Option<&str>, metric: Metric) -> String {
    if let Some(scope) = scope {
        return display_label(scope).to_uppercase();
    }
    match metric {
        Metric::CpuUsagePct => "CPU_USAGE",
        Metric::CpuTempC => "CPU_TEMP",
        Metric::GpuUsagePct => "GPU_USAGE",
        Metric::GpuTempC => "GPU_TEMP",
        Metric::RamUsedPct => "RAM_USED",
        Metric::SwapUsedPct => "SWAP_USED",
        Metric::DiskUsedPct => "DISK_USED",
        Metric::DiskBusyPct => "DISK_BUSY",
        Metric::NetUtilPct => "NET_UTIL",
        Metric::PingUp => "PING",
        Metric::PingLatencyMs => "PING_LATENCY",
        Metric::BatterySocPct => "BATTERY_SOC",
        // SA4 Group B: the cheap global host metrics.
        Metric::CpuIowaitPct => "CPU_IOWAIT",
        Metric::LoadPerCore => "LOAD_PER_CORE",
        Metric::CpuPressurePct => "CPU_PRESSURE",
        Metric::MemPressurePct => "MEM_PRESSURE",
        Metric::IoPressurePct => "IO_PRESSURE",
        Metric::DiskInodesPct => "DISK_INODES",
        Metric::NetErrRate => "NET_ERR",
        Metric::ZombieProcCount => "ZOMBIE_PROCS",
        Metric::DStateProcCount => "D_STATE_PROCS",
    }
    .to_string()
}

/// SA3: the ping-latency row — the badge's carried measurement only on a
/// measured `Ok`; pending, measured error, and capability-unavailable all
/// read Unavailable (dormant — never a fabricated latency).
pub(super) fn ping_latency_value(ping: &BadgeState) -> MetricValue {
    match ping.outcome() {
        BadgeOutcome::Ok => ping
            .latency_ms()
            .map_or(MetricValue::Unavailable, MetricValue::F),
        BadgeOutcome::Pending | BadgeOutcome::Err | BadgeOutcome::Unavailable => {
            MetricValue::Unavailable
        }
    }
}

/// AL4: the pill readout grammar — integer-trimmed (`91.0` → `91`) and
/// one decimal for fractions (`93.9000015258789` — an f32 widening — →
/// `93.9`): the 12px pill is a glance surface, not a precision instrument.
pub(super) fn fmt_pill_value(value: f64) -> String {
    if value == value.trunc() && value.is_finite() {
        format!("{}", value as i64)
    } else {
        format!("{value:.1}")
    }
}
