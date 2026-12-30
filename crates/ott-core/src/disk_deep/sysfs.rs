//! Linux `/sys/block` scanner: physical-disk → partition grouping and
//! identity (DD1, E09 §3.1(a)).
//!
//! Pure `std::fs` text reads — zero shell, zero new crates. The scan and
//! classification logic is platform-agnostic std code (fixture-testable
//! anywhere); only the provider's real-path entry is
//! `cfg(target_os = "linux")` — non-Linux samples an empty inventory.
//!
//! Host-verified layout (kernel 7.3, Arch): `/sys/block` top level holds
//! whole-disk symlinks only; partitions are real directories nested under
//! their disk (`/sys/block/sda/sda1`, `/sys/block/nvme0n1/nvme0n1p1`).
//! `/sys/class/block` is the flat symlink farm over the same devices.

// The portable scan/classify helpers below are fixture-tested by
// `sysfs_tests` on every unix host; off-Linux they have no production
// caller (CG4's macOS port is the sibling `macos` IOKit walker; Windows
// stays stubbed — CG3 §3 caveat) — the scoped allow keeps `clippy -D
// warnings` green without gating the parsers out of the cross-platform
// test runs (PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Bus, DiskClass, DiskPartition, PhysicalDisk};

/// sysfs `size`/`start` attributes are always 512-B units, regardless of
/// the drive's physical sector size (E09 §7.3 — 4Kn included).
const SECTOR_BYTES: u64 = 512;

/// Physical-disk inventory backed by direct Linux `/sys/block` reads.
///
/// Zero shell, zero new crates. Non-Linux platforms [`scan_disks`]
/// returns an empty inventory cleanly — CG4 landed the macOS native
/// collector as a sibling provider ([`super::macos::MacOsDiskInventory`]);
/// this stub remains the Windows/other-platform fallback.
pub struct SysfsDiskInventory;

#[cfg(target_os = "linux")]
impl super::DiskInventoryProvider for SysfsDiskInventory {
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        scan(Path::new("/sys/block"))
    }
}

#[cfg(not(target_os = "linux"))]
impl super::DiskInventoryProvider for SysfsDiskInventory {
    fn scan_disks(&mut self) -> Vec<PhysicalDisk> {
        Vec::new()
    }
}

/// Scan a `/sys/block` root into the physical-disk inventory (DD1).
///
/// Disks pass the allow-list filter; partitions attach to their parent
/// disk (nested walk first, then loose top-level resolution with
/// canonical-parent + name-suffix fallback). Output is deterministic:
/// disks sorted by name, partitions by (`start_sector`, `name`). An
/// unreadable root yields an empty inventory, never a panic.
pub(super) fn scan(root: &Path) -> Vec<PhysicalDisk> {
    let mut disks: Vec<PhysicalDisk> = Vec::new();
    let mut loose: Vec<(String, PathBuf)> = Vec::new();
    for name in list_names(root) {
        let path = root.join(&name);
        if is_partition_dir(&path) {
            loose.push((name, path));
            continue;
        }
        if classify(&name).is_some() {
            disks.push(read_disk(&path, &name));
        }
    }
    attach_nested_partitions(&mut disks, root);
    attach_loose_partitions(&mut disks, &loose);
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    for disk in &mut disks {
        disk.partitions
            .sort_by(|a, b| (a.start_sector, &a.name).cmp(&(b.start_sector, &b.name)));
    }
    disks
}

/// Sorted top-level entry names of a block root; empty when unreadable
/// (no sysfs — container/chroot).
fn list_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Partition test (E09 §3.1(a)): only partitions carry the `partition`
/// attribute; disks, `queue/`, `holders/`, symlinked `device/` etc. never
/// do. Symlink targets are followed, matching sysfs semantics.
fn is_partition_dir(path: &Path) -> bool {
    path.join("partition").exists()
}

/// Read one whole disk: identity (via the `device` symlink), bus, class,
/// raw rotational, size and removable. Every attribute degrades to its
/// `None`/zero form when missing or unparsable — never a panic.
fn read_disk(path: &Path, name: &str) -> PhysicalDisk {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let bus = bus_of(name, &canonical);
    let rotational = read_rotational(path);
    let identity = read_identity(&path.join("device"));
    PhysicalDisk {
        name: name.to_owned(),
        vendor: identity.vendor,
        model: identity.model,
        serial: identity.serial,
        bus,
        disk_class: class_of(bus, rotational),
        size_bytes: read_size_bytes(path),
        rotational,
        removable: is_attribute_set(&path.join("removable")),
        partitions: Vec::new(),
    }
}

/// Attach partitions nested under each disk's sysfs directory — the
/// kernel's canonical layout on modern kernels (`/sys/block/sda/sda1`).
fn attach_nested_partitions(disks: &mut [PhysicalDisk], root: &Path) {
    for disk in disks.iter_mut() {
        let Ok(entries) = fs::read_dir(root.join(&disk.name)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_partition_dir(&path) {
                disk.partitions.push(read_partition(&path));
            }
        }
    }
}

/// Resolve loose top-level partitions (flat-kernel layouts) onto their
/// parent disks; names already attached by the nested walk are skipped.
fn attach_loose_partitions(disks: &mut [PhysicalDisk], loose: &[(String, PathBuf)]) {
    if loose.is_empty() {
        return;
    }
    let attached: HashSet<String> = disks
        .iter()
        .flat_map(|d| d.partitions.iter())
        .map(|p| p.name.clone())
        .collect();
    for (name, path) in loose {
        if attached.contains(name) {
            continue;
        }
        let Some(parent) = resolve_parent(name, path, disks) else {
            continue;
        };
        if let Some(disk) = disks.iter_mut().find(|d| d.name == parent) {
            disk.partitions.push(read_partition(path));
        }
    }
}

/// Parent-disk resolution for a loose partition (E09 §3.1(a)):
/// 1. canonical path — the kernel nests partitions under their disk's
///    directory, so the parent's basename is the disk name;
/// 2. name-suffix fallback — strip `p<N>` (nvme/mmcblk) or trailing
///    digits (sd/vd) when that names an inventoried disk.
///
/// Orphans (parent not in the inventory, e.g. `loop0p1`) are dropped.
pub(super) fn resolve_parent(name: &str, path: &Path, disks: &[PhysicalDisk]) -> Option<String> {
    let known = |candidate: &str| disks.iter().any(|d| d.name == candidate);
    if let Ok(real) = fs::canonicalize(path) {
        if let Some(base) = real.parent().and_then(|p| p.file_name()) {
            let base = base.to_string_lossy();
            if known(&base) {
                return Some(base.into_owned());
            }
        }
    }
    strip_partition_suffix(name)
        .filter(|parent| known(parent))
        .map(str::to_owned)
}

/// Read one partition directory: name from the directory entry, geometry
/// from `size`/`start` (garbage → 0) and the DF5 GPT `PARTNAME` from the
/// `uevent` blob (missing/blank → `None`).
fn read_partition(path: &Path) -> DiskPartition {
    DiskPartition {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size_bytes: read_size_bytes(path),
        start_sector: read_u64(&path.join("start")).unwrap_or(0),
        partname: super::uevent::read_partname(path),
        // DF5: the UDisks2 enrichment fills these post-scan (the
        // feature-gated `udisks` lane); the pure scan leaves them None.
        fs_type: None,
        fs_label: None,
    }
}

/// ATA/SATA identity trio from a resolved `device` directory (NVMe
/// exposes `model`/`serial` there too, just no `vendor`). Unresolvable
/// link or missing/empty files degrade to `None` per field.
#[derive(Debug, Default)]
struct Identity {
    vendor: Option<String>,
    model: Option<String>,
    serial: Option<String>,
}

fn read_identity(device_link: &Path) -> Identity {
    let Ok(dir) = fs::canonicalize(device_link) else {
        return Identity::default();
    };
    Identity {
        vendor: read_attr(&dir, "vendor"),
        model: read_attr(&dir, "model"),
        serial: read_attr(&dir, "serial"),
    }
}

/// Read one sysfs text attribute: trimmed, empty → `None` (NVMe pads
/// `model`/`serial` with spaces; some bridges report empty strings).
fn read_attr(dir: &Path, file: &str) -> Option<String> {
    let value = fs::read_to_string(dir.join(file)).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

/// Raw `queue/rotational`: `1` → true, `0` → false, anything else (or
/// missing) → `None`. Partitions have no `queue/` — disks only.
///
/// `pub(crate)` so FU2's `file_usage` scanner reuses the exact DD1 parse
/// for its HDD serial-mode auto-degrade (FU1 §3: "DD1 already parses
/// exactly this — reuse it, no new reader").
pub(crate) fn read_rotational(disk_path: &Path) -> Option<bool> {
    let value = fs::read_to_string(disk_path.join("queue").join("rotational"))
        .ok()?
        .trim()
        .to_owned();
    match value.as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// sysfs boolean attribute == `1` (`removable`); missing → false.
fn is_attribute_set(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|s| s.trim() == "1")
        .unwrap_or(false)
}

/// `size` attribute × 512 (saturating — 4Kn drives still report 512-B
/// units; garbage/missing → 0).
fn read_size_bytes(dir: &Path) -> u64 {
    read_u64(&dir.join("size"))
        .unwrap_or(0)
        .saturating_mul(SECTOR_BYTES)
}

/// Unsigned sysfs integer; missing/unparsable → `None`.
fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Device-name family behind the DD1 allow-list (E09 §3.1(a) filters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    /// `nvme<N>n<M>[p<K>]`
    Nvme,
    /// `sd<letters>[<digits>]`
    Sd,
    /// `vd<letters>[<digits>]`
    Vd,
    /// `mmcblk<N>[p<K>]` (rejects `mmcblk0rpmb` and friends)
    Mmcblk,
}

/// Allow-list classification: `Some` family for `nvme*n*`, `sd*`, `vd*`,
/// `mmcblk*` (and their partitions); `None` for everything else —
/// `loop*`/`ram*`/`zram*` (snap noise), `sr*` (optical), `dm-*`/`md*`
/// (logical volumes), `fd*`, and non-device names.
pub(super) fn classify(name: &str) -> Option<Family> {
    if let Some(rest) = name.strip_prefix("nvme") {
        return is_nvme_namespace(rest).then_some(Family::Nvme);
    }
    if let Some(rest) = name.strip_prefix("mmcblk") {
        return is_mmcblk_suffix(rest).then_some(Family::Mmcblk);
    }
    if let Some(rest) = name.strip_prefix("sd") {
        return is_letter_tail(rest).then_some(Family::Sd);
    }
    if let Some(rest) = name.strip_prefix("vd") {
        return is_letter_tail(rest).then_some(Family::Vd);
    }
    None
}

/// `nvme<N>n<M>[p<K>]` — controller digits, `n`, namespace digits,
/// optional partition suffix. Rejects `nvme0`, `nvme0n`, `nvme0c0w1`.
fn is_nvme_namespace(rest: &str) -> bool {
    let ctrl = leading_digits(rest);
    if ctrl == 0 || ctrl == rest.len() {
        return false;
    }
    let Some(after_ctrl) = rest[ctrl..].strip_prefix('n') else {
        return false;
    };
    let ns = leading_digits(after_ctrl);
    if ns == 0 {
        return false;
    }
    is_optional_partition_suffix(&after_ctrl[ns..])
}

/// `mmcblk<N>[p<K>]` — host digits with an optional partition suffix.
fn is_mmcblk_suffix(rest: &str) -> bool {
    let host = leading_digits(rest);
    if host == 0 {
        return false;
    }
    is_optional_partition_suffix(&rest[host..])
}

/// `sd*`/`vd*` tail: non-empty ASCII alphanumerics containing at least
/// one letter (`a`, `a1`, `aa`, `b12` — never `1` or `""`).
fn is_letter_tail(tail: &str) -> bool {
    !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_alphanumeric())
        && tail.bytes().any(|b| b.is_ascii_alphabetic())
}

/// Empty (whole-device) or `p<digits>` (partition) tail; anything else
/// (`rpmb`, bare `p`, junk) rejects.
fn is_optional_partition_suffix(tail: &str) -> bool {
    if tail.is_empty() {
        return true;
    }
    let Some(part) = tail.strip_prefix('p') else {
        return false;
    };
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
}

/// Count of leading ASCII digit bytes.
fn leading_digits(s: &str) -> usize {
    s.bytes().take_while(|b| b.is_ascii_digit()).count()
}

/// Strip the partition suffix from a device name (family-aware, E09
/// §3.1(a) fallback): `nvme0n1p1` → `nvme0n1`, `mmcblk0p2` → `mmcblk0`,
/// `sda12` → `sda`, `vdb2` → `vdb`; whole-device names → `None`.
pub(super) fn strip_partition_suffix(name: &str) -> Option<&str> {
    match classify(name)? {
        Family::Nvme | Family::Mmcblk => {
            let (disk, part) = name.split_at(name.rfind('p')?);
            (!disk.is_empty() && !part.is_empty() && part[1..].bytes().all(|b| b.is_ascii_digit()))
                .then_some(disk)
        }
        Family::Sd | Family::Vd => {
            let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
            (!trimmed.is_empty() && trimmed.len() < name.len()).then_some(trimmed)
        }
    }
}

/// Bus from the device-name family plus, for `sd*`, the canonical device
/// path: a libata `ata<N>` component proves SATA; SAS HBAs, USB bridges
/// and pvscsi stay [`Bus::Unknown`] rather than guessing (E09 §5
/// per-field degrade; wwid refinement is DD3 scope).
pub(super) fn bus_of(name: &str, canonical: &Path) -> Bus {
    match classify(name) {
        Some(Family::Nvme) => Bus::Nvme,
        Some(Family::Mmcblk) => Bus::Mmc,
        Some(Family::Vd) => Bus::Virtio,
        Some(Family::Sd) if is_libata_path(canonical) => Bus::Sata,
        _ => Bus::Unknown,
    }
}

/// Whether a canonical device path carries a libata `ata<N>` component
/// (e.g. `.../ata2/host1/target1:0:0/1:0:0:0/block/sda`).
fn is_libata_path(path: &Path) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        let Some(rest) = name.strip_prefix("ata") else {
            return false;
        };
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
    })
}

/// Derived class (E09 §2): NVMe namespaces are always solid state;
/// everything else follows `queue/rotational`, `None` → [`DiskClass::Unknown`].
pub(super) fn class_of(bus: Bus, rotational: Option<bool>) -> DiskClass {
    if bus == Bus::Nvme {
        return DiskClass::NvmeSsd;
    }
    match rotational {
        Some(true) => DiskClass::Hdd,
        Some(false) => DiskClass::Ssd,
        None => DiskClass::Unknown,
    }
}
