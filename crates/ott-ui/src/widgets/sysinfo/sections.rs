//! W3 SysInfo Var C refined — the grouped section + hero row data model.
//!
//! The U5 Var C mock's re-grouped four-section split (left column
//! HARDWARE + OS & KERNEL, right column GRAPHICS & DISPLAY + NETWORK &
//! STORAGE) over the same [`super::LedgerSection`] rows the Alt 3 ledger
//! carried: every snapshot field keeps its honest `Unavailable` degradation,
//! and the neofetch hero card's six key/value rows degrade to the em-dash
//! placeholder (`—`) instead — never a fabricated value.

use ott_core::SystemInfoSnapshot;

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
            rows: vec![
                (
                    "BOARD".into(),
                    or_unavailable(snap.board_vendor_model.as_deref()),
                ),
                ("BIOS".into(), or_unavailable(snap.bios_version.as_deref())),
                (
                    "BOOT MODE".into(),
                    or_unavailable(snap.boot_mode.as_deref()),
                ),
                (
                    "CPU MODEL".into(),
                    or_unavailable(snap.cpu_brand.as_deref()),
                ),
                ("ARCH".into(), or_unavailable(snap.cpu_arch.as_deref())),
                ("CORES".into(), cores_label(snap)),
                ("MAX FREQUENCY".into(), max_freq_label(snap)),
                (
                    "RAM TOTAL".into(),
                    bytes_or_unavailable(snap.total_ram_bytes),
                ),
                (
                    "SWAP TOTAL".into(),
                    bytes_or_unavailable(snap.total_swap_bytes),
                ),
            ],
        },
        LedgerSection {
            title: "OS & KERNEL",
            rows: vec![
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
            ],
        },
        LedgerSection {
            title: "GRAPHICS & DISPLAY",
            rows: vec![
                (
                    "GPU MODEL".into(),
                    or_unavailable(snap.gpu_model.as_deref()),
                ),
                (
                    "GPU DRIVER".into(),
                    or_unavailable(snap.gpu_driver.as_deref()),
                ),
                (
                    "DISPLAY".into(),
                    or_unavailable(snap.display_res.as_deref()),
                ),
            ],
        },
        LedgerSection {
            title: "NETWORK & STORAGE",
            rows: network_storage_rows(snap),
        },
    ]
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

/// LOCAL IP plus one row per mounted disk (`NAME → capacity · fs · kind`) —
/// the Var C mock's NETWORK & STORAGE cell over the real snapshot fields.
fn network_storage_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows = vec![("LOCAL IP".into(), or_unavailable(snap.local_ip.as_deref()))];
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
