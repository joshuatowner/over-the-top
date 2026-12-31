//! W3 SysInfo Var C refined — the grouped section + hero row data model.
//!
//! The U5 Var C mock's re-grouped four-section split (left column
//! HARDWARE + OS & KERNEL, right column GRAPHICS & DISPLAY + NETWORK &
//! STORAGE) over the same [`super::LedgerSection`] rows the Alt 3 ledger
//! carried: every snapshot field keeps its honest `Unavailable` degradation,
//! and the neofetch hero card's six key/value rows degrade to the em-dash
//! placeholder (`—`) instead — never a fabricated value.
//!
//! F6c (v0.13.9): the ten expansion rows (SYSTEM MODEL / CACHE / BATTERY /
//! TIMEZONE / SHELL / TERMINAL / VRAM TOTAL / INTERFACE / GATEWAY / MAC)
//! join the batch under the SYSINFO_EXPANSION §5 omission grammar — every
//! one is presence-conditional: `None` (or a blank string) means the row is
//! not built at all, never a dead `Unavailable` placeholder. Existing rows
//! keep their current grammar exactly — F6c adds rows, it does not restyle
//! them.

use ott_core::{BatteryState, SystemInfoSnapshot};

use crate::format;

use super::{
    bytes_or_unavailable, cores_label, max_freq_label, or_unavailable, os_label, LedgerSection,
};

/// The W3 grouped sections of a [`SystemInfoSnapshot`]: **HARDWARE**,
/// **OS & KERNEL**, **GRAPHICS & DISPLAY**, **NETWORK & STORAGE** — the
/// Var C mock's split, ordered so the two-column paint pairs the tall
/// hardware/identity column left with the short device column right (and
/// collapses to a single stacked column on narrow viewports, see
/// [`super::ledger::grid_columns`]).
pub fn grouped_sections(snap: &SystemInfoSnapshot) -> [LedgerSection; 4] {
    [
        LedgerSection {
            title: "HARDWARE",
            rows: hardware_rows(snap),
        },
        LedgerSection {
            title: "OS & KERNEL",
            rows: os_kernel_rows(snap),
        },
        LedgerSection {
            title: "GRAPHICS & DISPLAY",
            rows: graphics_rows(snap),
        },
        LedgerSection {
            title: "NETWORK & STORAGE",
            rows: network_storage_rows(snap),
        },
    ]
}

/// HARDWARE: the board/BIOS/system-model identity run, the processor
/// identity, the memory totals and the F6c conditionals — SYSTEM MODEL
/// after BIOS, CACHE after CORES, BATTERY after SWAP TOTAL (the spec §3
/// placement; each new row omits itself on `None`).
fn hardware_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = vec![
        (
            "BOARD".into(),
            or_unavailable(snap.board_vendor_model.as_deref()),
        ),
        ("BIOS".into(), or_unavailable(snap.bios_version.as_deref())),
    ];
    push_if(&mut rows, "SYSTEM MODEL", snap.system_model.as_deref());
    rows.push((
        "BOOT MODE".into(),
        or_unavailable(snap.boot_mode.as_deref()),
    ));
    rows.push((
        "CPU MODEL".into(),
        or_unavailable(snap.cpu_brand.as_deref()),
    ));
    rows.push(("ARCH".into(), or_unavailable(snap.cpu_arch.as_deref())));
    rows.push(("CORES".into(), cores_label(snap)));
    if let Some(cache) = cache_label(snap) {
        rows.push(("CACHE".into(), cache));
    }
    rows.push(("MAX FREQUENCY".into(), max_freq_label(snap)));
    rows.push((
        "RAM TOTAL".into(),
        bytes_or_unavailable(snap.total_ram_bytes),
    ));
    rows.push((
        "SWAP TOTAL".into(),
        bytes_or_unavailable(snap.total_swap_bytes),
    ));
    if let Some(battery) = battery_label(snap) {
        rows.push(("BATTERY".into(), battery));
    }
    rows
}

/// OS & KERNEL: the identity rows the old SYSTEM section owned plus the
/// F6c identity triad after DESKTOP — TIMEZONE, SHELL, TERMINAL — each
/// omitted when its source is absent (headless / desktop launch).
fn os_kernel_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = vec![
        ("OS".into(), or_unavailable(os_label(snap).as_deref())),
        (
            "KERNEL".into(),
            or_unavailable(snap.kernel_version.as_deref()),
        ),
        ("HOSTNAME".into(), or_unavailable(snap.hostname.as_deref())),
        ("UPTIME".into(), format::format_uptime(snap.uptime_secs)),
        (
            "DESKTOP".into(),
            or_unavailable(snap.desktop_session.as_deref()),
        ),
    ];
    push_if(&mut rows, "TIMEZONE", snap.timezone.as_deref());
    push_if(&mut rows, "SHELL", snap.shell.as_deref());
    push_if(&mut rows, "TERMINAL", snap.terminal.as_deref());
    rows
}

/// GRAPHICS & DISPLAY: the device rows with the F6c VRAM TOTAL between
/// GPU DRIVER and DISPLAY; the collector filters 0 at the source, and a
/// stray 0 still omits the row (the §5 grammar).
fn graphics_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = vec![
        (
            "GPU MODEL".into(),
            or_unavailable(snap.gpu_model.as_deref()),
        ),
        (
            "GPU DRIVER".into(),
            or_unavailable(snap.gpu_driver.as_deref()),
        ),
    ];
    if let Some(bytes) = snap.gpu_vram_total_bytes.filter(|&b| b > 0) {
        rows.push(("VRAM TOTAL".into(), format::format_binary_bytes(bytes)));
    }
    rows.push((
        "DISPLAY".into(),
        or_unavailable(snap.display_res.as_deref()),
    ));
    rows
}

/// The neofetch hero card rows (`OS`, `KERNEL`, `UPTIME`, `CPU`, `GPU`,
/// `MEMORY`) strictly from real snapshot fields; every unreadable field
/// degrades to the em-dash placeholder (the W3 honest-degradation rule —
/// zero fabricated values).
pub fn hero_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    vec![
        (
            "OS".into(),
            os_label(snap).unwrap_or_else(format::em_dashes),
        ),
        ("KERNEL".into(), hero_text(snap.kernel_version.as_deref())),
        (
            "UPTIME".into(),
            match snap.uptime_secs {
                Some(secs) => format::format_uptime(Some(secs)),
                None => format::em_dashes(),
            },
        ),
        ("CPU".into(), hero_text(snap.cpu_brand.as_deref())),
        ("GPU".into(), hero_text(snap.gpu_model.as_deref())),
        (
            "MEMORY".into(),
            if snap.total_ram_bytes == 0 {
                format::em_dashes()
            } else {
                format::format_binary_bytes(snap.total_ram_bytes)
            },
        ),
    ]
}

/// A hero row value: trimmed non-empty → owned, else the em-dash placeholder.
fn hero_text(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(format::em_dashes)
}

/// LOCAL IP (existing grammar untouched) plus the F6c network trio —
/// INTERFACE, GATEWAY, MAC — ahead of one row per mounted disk
/// (`NAME → capacity · fs · kind`): the Var C mock's NETWORK & STORAGE
/// cell over the real snapshot fields.
fn network_storage_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows = vec![("LOCAL IP".into(), or_unavailable(snap.local_ip.as_deref()))];
    push_if(&mut rows, "INTERFACE", snap.primary_interface.as_deref());
    push_if(&mut rows, "GATEWAY", snap.default_gateway.as_deref());
    push_if(&mut rows, "MAC", snap.mac_address.as_deref());
    for disk in &snap.disks {
        let mut value = format::format_disk_bytes(disk.total_bytes);
        if !disk.fs_type.is_empty() {
            value.push_str(&format!(" · {}", disk.fs_type));
        }
        if let Some(kind) = &disk.kind {
            value.push_str(&format!(" · {kind}"));
        }
        rows.push((disk.name.to_uppercase(), value));
    }
    rows
}

/// F6c §5 omission grammar: push the row only for a trimmed non-empty
/// value — `None` (or a blank string) omits the row entirely, never a dead
/// `Unavailable` placeholder.
fn push_if(rows: &mut Vec<(String, String)>, key: &str, value: Option<&str>) {
    if let Some(value) = value.map(str::trim).filter(|s| !s.is_empty()) {
        rows.push((key.to_owned(), value.to_owned()));
    }
}

/// F6c CACHE row: the present L2/L3 levels joined with ` · `
/// (`L2 4.00 MiB · L3 32.0 MiB`, the binary format per CONTENT_SPEC §6);
/// `None` when neither level is reported — the row omits itself.
fn cache_label(snap: &SystemInfoSnapshot) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if let Some(l2) = snap.cpu_cache_l2_bytes.filter(|&b| b > 0) {
        parts.push(format!("L2 {}", format::format_binary_bytes(l2)));
    }
    if let Some(l3) = snap.cpu_cache_l3_bytes.filter(|&b| b > 0) {
        parts.push(format!("L3 {}", format::format_binary_bytes(l3)));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// F6c BATTERY row (CONTENT_SPEC §6): `46% · DISCHARGING · 14.2 W` — the
/// state word carries the direction, so the signed wattage rides as a
/// magnitude; the power segment drops when the driver exposes none.
/// `None` without an internal supply — the row omits itself (the E06 §4
/// auto-hide grammar, the desktop collapse rule).
fn battery_label(snap: &SystemInfoSnapshot) -> Option<String> {
    let battery = snap.battery.as_ref()?;
    let mut value = format!("{}% · {}", battery.soc_pct, state_word(battery.state));
    if let Some(watts) = battery.power_w.filter(|w| w.is_finite()) {
        value.push_str(&format!(" · {:.1} W", watts.abs()));
    }
    Some(value)
}

/// `BatteryState` → the HUD caps word (the battery rail's grammar —
/// CHARGING / DISCHARGING / FULL / UNKNOWN).
fn state_word(state: BatteryState) -> &'static str {
    match state {
        BatteryState::Charging => "CHARGING",
        BatteryState::Discharging => "DISCHARGING",
        BatteryState::Full => "FULL",
        BatteryState::Unknown => "UNKNOWN",
    }
}
