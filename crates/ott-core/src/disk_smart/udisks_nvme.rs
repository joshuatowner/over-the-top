//! Pure matching helpers for the SA1 UDisks2 backend's NVMe fallback
//! join (live bug 2026-12-28: udisks2 2.12.1 answers
//! `Block.Drive == '/'` on an NVMe namespace whose drive object *does*
//! exist under `/org/freedesktop/UDisks2/drives/...` with
//! `org.freedesktop.UDisks2.NVMe.Controller`). Everything here is
//! bus-free — plain data in, plain data out — unit-tested in
//! `udisks_tests.rs`. The matching ladder never guesses across drives
//! (E10 §5 rule 1: honest per-field degrade, never a wrong-drive story).

use super::{ManagedObjects, DRIVE_IFACE, NVME_IFACE};

/// NVMe namespace kernel names (`nvme0n1`, `nvme1n2`): the only disks
/// whose `Block.Drive == '/'` answer may trigger the managed-objects
/// fallback. Loop/ram/ATA devices answer `/` legitimately (no drive
/// object) and must stay out; the `nvme0` controller char device is not
/// a block device, and partitions (`nvme0n1p1`) are not scanned.
pub(super) fn is_nvme_namespace(name: &str) -> bool {
    name.strip_prefix("nvme")
        .and_then(|rest| rest.split_once('n'))
        .is_some_and(|(ctrl, ns)| {
            !ctrl.is_empty()
                && ctrl.bytes().all(|b| b.is_ascii_digit())
                && !ns.is_empty()
                && ns.bytes().all(|b| b.is_ascii_digit())
        })
}

/// Trim a sysfs/D-Bus identity value; empty or whitespace/NUL-only →
/// `None` (an unreadable identity must never match anything). Live:
/// `/sys/block/<disk>/device/model` is whitespace-padded.
pub(super) fn trimmed_identity(raw: &str) -> Option<String> {
    let text = raw.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.to_owned())
}

/// One UDisks drive object carrying `NVMe.Controller`, with the
/// `Drive` identity the fallback join matches on.
#[derive(Debug)]
pub(super) struct NvmeCandidate {
    /// The drive object path (`/org/freedesktop/UDisks2/drives/...`).
    pub(super) path: String,
    /// `org.freedesktop.UDisks2.Drive.Serial` (trimmed, if exposed).
    pub(super) serial: Option<String>,
    /// `org.freedesktop.UDisks2.Drive.Model` (trimmed, if exposed).
    pub(super) model: Option<String>,
}

/// The fallback candidate set: every managed object carrying
/// `NVMe.Controller`, with its `Drive.Serial`/`Drive.Model` identity.
/// ATA drives and block-device objects are not candidates.
pub(super) fn nvme_candidates(managed: &ManagedObjects) -> Vec<NvmeCandidate> {
    managed
        .iter()
        .filter(|(_, ifaces)| ifaces.contains_key(NVME_IFACE))
        .filter_map(|(path, ifaces)| {
            let drive = ifaces.get(DRIVE_IFACE)?;
            let prop = |key: &str| {
                drive
                    .get(key)
                    .cloned()
                    .and_then(|value| String::try_from(value).ok())
                    .and_then(|s| trimmed_identity(&s))
            };
            Some(NvmeCandidate {
                path: path.as_str().to_owned(),
                serial: prop("Serial"),
                model: prop("Model"),
            })
        })
        .collect()
}

/// An identity candidate, trimmed; whitespace-only or empty → `None`
/// (an unreadable identity must never match anything).
fn ident(s: Option<&str>) -> Option<&str> {
    let t = s.map(str::trim)?;
    (!t.is_empty()).then_some(t)
}

/// The `Block.Drive == '/'` fallback join. Ladder (strongest identity
/// first, every step gated on uniqueness — never crosses drives):
///
/// 1. exact sysfs serial ↔ `Drive.Serial`;
/// 2. exact sysfs model ↔ `Drive.Model` (only when it picks one drive);
/// 3. a `Block.Id` entry containing a candidate's serial/model (only
///    when exactly one candidate is contained);
/// 4. the lone candidate — but only when there is exactly one
///    `NVMe.Controller` object in UDisks2 **and** the sysfs serial is
///    unreadable (a readable, unmatched serial means a different drive).
pub(super) fn match_nvme_drive(
    candidates: &[NvmeCandidate],
    sysfs_serial: Option<&str>,
    sysfs_model: Option<&str>,
    block_ids: &[String],
) -> Option<String> {
    let unique = |hits: Vec<&NvmeCandidate>| (hits.len() == 1).then(|| hits[0].path.clone());
    // 1. Exact serial — the strongest identity; a collision is a host bug.
    if let Some(serial) = ident(sysfs_serial) {
        let hits: Vec<&NvmeCandidate> = candidates
            .iter()
            .filter(|c| c.serial.as_deref().map(str::trim) == Some(serial))
            .collect();
        if let Some(path) = unique(hits) {
            return Some(path);
        }
    }
    // 2. Exact model — only when it identifies exactly one drive.
    if let Some(model) = ident(sysfs_model) {
        let hits: Vec<&NvmeCandidate> = candidates
            .iter()
            .filter(|c| c.model.as_deref().map(str::trim) == Some(model))
            .collect();
        if let Some(path) = unique(hits) {
            return Some(path);
        }
    }
    // 3. `Block.Id` containment (hosts embed the serial/model in Ids).
    let hits: Vec<&NvmeCandidate> = candidates
        .iter()
        .filter(|c| {
            block_ids.iter().any(|id| {
                [c.serial.as_deref(), c.model.as_deref()]
                    .into_iter()
                    .flatten()
                    .map(str::trim)
                    .filter(|needle| !needle.is_empty())
                    .any(|needle| id.contains(needle))
            })
        })
        .collect();
    if let Some(path) = unique(hits) {
        return Some(path);
    }
    // 4. Last resort: unreadable sysfs serial + exactly one NVMe drive
    //    object in UDisks2 → that drive is the namespace's.
    if ident(sysfs_serial).is_none() && candidates.len() == 1 {
        return Some(candidates[0].path.clone());
    }
    None
}

/// sysfs identity of a disk: `/sys/block/<disk>/device/{serial,model}`,
/// both trimmed (the model file is whitespace-padded — live-verified).
/// Unreadable files → `None`; the matcher then falls through honestly.
pub(super) fn sysfs_identity(disk: &str) -> (Option<String>, Option<String>) {
    let read = |file: &str| {
        std::fs::read_to_string(format!("/sys/block/{disk}/device/{file}"))
            .ok()
            .and_then(|raw| trimmed_identity(&raw))
    };
    (read("serial"), read("model"))
}
