//! WF1: rfkill switch state from `/sys/class/rfkill` (WIFI_FEASIBILITY
//! §1.4) — world-readable sysfs (`soft` 0644, `hard`/`type` 0444,
//! root:root, host-verified); **display only**: writing a kill switch is
//! a root action OTT never performs.
//!
//! A blocked radio is a user state, not a fault: the UI renders dim
//! `RADIO SOFT-BLOCKED` / `RADIO HARD-BLOCKED` chips, never `#c40606`
//! (WIFI_FEASIBILITY §0 rule 5). Off-Linux the sweep reads nothing and
//! returns an empty list (the whole Wi-Fi lane is Linux-gated anyway).

use std::path::Path;

use crate::net_wifi::types::{RfkillEntry, RfkillKind};

/// The live rfkill root (world-readable on Linux).
pub const RFKILL_ROOT: &str = "/sys/class/rfkill";

/// Map an `rfkill_type` value to a [`RfkillKind`].
fn kind_from(value: u8) -> RfkillKind {
    match value {
        1 => RfkillKind::Wifi,
        2 => RfkillKind::Bluetooth,
        other => RfkillKind::Other(other),
    }
}

/// Read one `0`/`1` sysfs flag file; `None` when unreadable or not a
/// bare `0`/`1` (defensive — a missing file never becomes `false`).
fn read_flag(root: &Path, name: &str) -> Option<bool> {
    let raw = std::fs::read_to_string(root.join(name)).ok()?;
    match raw.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

/// Read the `rfkillN` directory index from its name; `None` when the
/// directory is not named `rfkill<digits>`.
fn index_from(name: &str) -> Option<u32> {
    name.strip_prefix("rfkill")?.parse().ok()
}

/// One rfkill entry: type + soft/hard flags, or nothing when the
/// directory is unreadable/incomplete (dropped, never guessed).
fn read_entry(root: &Path, name: &str) -> Option<RfkillEntry> {
    let dir = root.join(name);
    if !dir.is_dir() {
        return None;
    }
    let kind = read_u8(&dir, "type").map(kind_from)?;
    Some(RfkillEntry {
        index: index_from(name)?,
        kind,
        soft_blocked: read_flag(&dir, "soft")?,
        hard_blocked: read_flag(&dir, "hard")?,
    })
}

/// Read one small numeric sysfs file as `u8`.
fn read_u8(root: &Path, name: &str) -> Option<u8> {
    let raw = std::fs::read_to_string(root.join(name)).ok()?;
    raw.trim().parse().ok()
}

/// The pure rfkill sweep seam: scans an `/sys/class/rfkill`-style
/// `root` for `rfkillN` directories. Missing/unreadable roots and
/// incomplete entries drop (an unreadable switch is absent here, never
/// a fabricated unblocked verdict the UI could act on). Entries sort
/// by index for deterministic renders.
pub fn rfkill_from(root: &Path) -> Vec<RfkillEntry> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };
    let mut rows: Vec<RfkillEntry> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            read_entry(root, &name)
        })
        .collect();
    rows.sort_by_key(|entry| entry.index);
    rows
}

/// The live rfkill sweep (empty off-Linux / on unreadable sysfs).
pub fn live_rfkill() -> Vec<RfkillEntry> {
    rfkill_from(Path::new(RFKILL_ROOT))
}
