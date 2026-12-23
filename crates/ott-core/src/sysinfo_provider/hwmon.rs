//! Linux sysfs hwmon temperature + cpufreq reads (no subprocesses).
//!
//! Split out of `mod.rs` to keep the provider module under the T24
//! 500-line file-size gate.

// Every fs read below sits behind `target_os = "linux"` (the non-Linux
// `read_cpu_temp`/`read_rated_max_freq_khz` stubs are pure constants), so
// the import is Linux-only — PK4.
#[cfg(target_os = "linux")]
use std::fs;

use crate::telemetry::TempReading;

/// Read the CPU package temperature from Linux sysfs `hwmon`.
///
/// Looks for a hwmon device whose `name` file indicates a CPU package sensor
/// (`k10temp`, `coretemp`, `zenpower`, …). Within a matching device, sensors
/// whose `temp*_label` identifies the package (`Tctl`, `Package`, `Tdie`) are
/// preferred; otherwise the first plausible `temp*_input` is used. Returns
/// [`TempReading::Unavailable`] when no such sensor exists or the platform
/// is not Linux.
#[cfg(target_os = "linux")]
pub(super) fn read_cpu_temp() -> TempReading {
    const CPU_HWMON_NAMES: &[&str] = &["k10temp", "coretemp", "zenpower", "k8temp", "cpu_thermal"];

    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return TempReading::Unavailable;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = fs::read_to_string(path.join("name"))
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if !CPU_HWMON_NAMES.iter().any(|n| name.contains(n)) {
            continue;
        }
        if let Some(celsius) = pick_cpu_temp(&path) {
            return TempReading::Celsius(celsius);
        }
    }
    TempReading::Unavailable
}

/// Preferred `temp*_label` substrings identifying the CPU package sensor.
#[cfg(target_os = "linux")]
const PREFERRED_TEMP_LABELS: &[&str] = &["tctl", "package", "tdie"];

/// Pick the best temperature (°C) from a hwmon device directory.
///
/// Two passes: first any `temp*_input` whose sibling `temp*_label` contains
/// `Tctl`/`Package`/`Tdie` (case-insensitive); then, as a fallback, the first
/// `temp*_input` with a plausible positive value. Returns `None` when the
/// directory holds no readable sensor.
#[cfg(target_os = "linux")]
pub(super) fn pick_cpu_temp(dir: &std::path::Path) -> Option<f32> {
    let Ok(sub) = fs::read_dir(dir) else {
        return None;
    };

    // Collect every `temp*_input` together with its optional `temp*_label`.
    // `readdir` order is not guaranteed, so sort by the `temp{N}` index for
    // deterministic "first sensor" fallback semantics.
    let mut sensors: Vec<(usize, std::path::PathBuf, Option<String>)> = Vec::new();
    for sub_entry in sub.flatten() {
        let file_name = sub_entry.file_name().to_string_lossy().into_owned();
        if file_name.starts_with("temp") && file_name.ends_with("_input") {
            let idx = file_name[4..file_name.len() - "_input".len()]
                .parse::<usize>()
                .unwrap_or(usize::MAX);
            let label_name = file_name.replacen("_input", "_label", 1);
            let label = fs::read_to_string(dir.join(label_name))
                .map(|s| s.trim().to_ascii_lowercase())
                .ok();
            sensors.push((idx, sub_entry.path(), label));
        }
    }
    sensors.sort_by_key(|(idx, _, _)| *idx);

    // Pass 1: package-labeled sensors (Tctl / Package / Tdie).
    for (_, input, label) in sensors.iter() {
        let Some(label) = label else { continue };
        if PREFERRED_TEMP_LABELS.iter().any(|p| label.contains(p)) {
            if let Some(c) = read_temp_celsius(input) {
                return Some(c);
            }
        }
    }

    // Pass 2: first plausible sensor, labeled or not.
    sensors
        .iter()
        .find_map(|(_, input, _)| read_temp_celsius(input))
}

/// Parse a sysfs temperature file (millidegrees Celsius) into °C, if plausible.
#[cfg(target_os = "linux")]
fn read_temp_celsius(path: &std::path::Path) -> Option<f32> {
    let raw = fs::read_to_string(path).ok()?;
    let millideg: i64 = raw.trim().parse().ok()?;
    if millideg > 0 {
        Some(millideg as f32 / 1000.0)
    } else {
        None
    }
}

/// Non-Linux platforms: no direct hwmon-style CPU temp source in scope for Phase 1.
#[cfg(not(target_os = "linux"))]
pub(super) fn read_cpu_temp() -> TempReading {
    TempReading::Unavailable
}

/// Rated max CPU frequency in kHz from sysfs `cpuinfo_max_freq` (max across
/// CPUs) — v1's speed-arc denominator (`lscpu` "CPU max MHz"). S2: also
/// shared with the `sysinfo_snapshot` module (re-exported from
/// `sysinfo_provider` at `pub(crate)`).
#[cfg(target_os = "linux")]
pub(crate) fn read_rated_max_freq_khz() -> Option<u64> {
    let entries = fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut max_khz = 0;
    for entry in entries.flatten() {
        let path = entry.path().join("cpufreq").join("cpuinfo_max_freq");
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(khz) = text.trim().parse::<u64>() {
                max_khz = max_khz.max(khz);
            }
        }
    }
    (max_khz > 0).then_some(max_khz)
}

/// Non-Linux platforms: no sysfs cpufreq; callers use current frequencies.
#[cfg(not(target_os = "linux"))]
pub(crate) fn read_rated_max_freq_khz() -> Option<u64> {
    None
}
