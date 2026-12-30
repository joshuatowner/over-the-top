//! DF4: the virtual/encrypted disk resolver — a mounted `dm-crypt`/LUKS/
//! LVM panel row (`dm-<N>` / `mapper/<name>`) → the backing physical
//! disk + partition its Deep-Dive opens (research §3.2 Option A).
//!
//! The DD1 allow-list drops `dm-*` from the physical inventory, so no
//! inventory disk claims an encrypted/LVM row and the click was a silent
//! dead end. The resolution walks back to physical ground with
//! unprivileged, zero-shell sysfs reads only:
//!
//! - [`slaves_of`] — `/sys/block/<dev>/slaves/*`: the world-readable
//!   symlink farm naming the underlying block devices, walked
//!   **transitively** (LVM-on-LUKS stacks two dm layers; mdraid stacks
//!   through `md*`) until an allow-listed physical device
//!   ([`super::sysfs::classify`]) answers. Several slaves (mdraid)
//!   resolve to the first sorted one.
//! - [`dm_uuid_kind`] — `/sys/block/<dev>/dm/uuid` carries the
//!   target-type prefix (`CRYPT-`/`LUKS2-` = encrypted, `LVM2-` = LVM):
//!   the honest tag without `cryptsetup`/`lvs`; unknown prefixes degrade
//!   to `None`, never a guess.
//! - [`dm_name_table`] — `/sys/block/dm-<N>/dm/name`: the mapper names,
//!   the join table `mapper/<name>` panel labels resolve through.
//!
//! The backing parent disk is returned **only when the inventory holds
//! it** (DF3's inventory-guarantee contract): an unresolvable label opens
//! nothing, never a guessed disk. The walk + tag + join are pure and
//! fixture-tested on every OS; only [`dm_backing`]'s real-root entry is
//! `cfg(target_os = "linux")` (the `sysfs.rs` discipline).

// Off-Linux the resolver has no production caller (`dm_backing` stubs to
// `None`) — the scoped allow keeps `clippy -D warnings` green without
// gating the helpers out of the cross-platform test runs (PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::Path;

use super::PhysicalDisk;

/// The `/sys/block` root (the DD1 scanner's root).
const SYS_BLOCK: &str = "/sys/block";

/// Device-inspection budget for the transitive slave walk (mirrors
/// `macos.rs`'s `MAX_ANCESTRY_HOPS`): real dm stacks are one to three
/// layers deep — the budget only bounds cycles and runaway stacks.
const MAX_WALK_HOPS: usize = 8;

/// The virtual-volume tag from a dm device's `dm/uuid` target prefix
/// (research §3.2: `CRYPT-`/`LUKS2-` = encrypted, `LVM2-` = LVM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualKind {
    /// dm-crypt / LUKS encrypted volume.
    Encrypted,
    /// LVM2 logical volume.
    Lvm,
}

impl VirtualKind {
    /// The chip word (the research's `LUKS · dm-2 → nvme0n1p3` grammar).
    pub fn label(self) -> &'static str {
        match self {
            Self::Encrypted => "LUKS",
            Self::Lvm => "LVM",
        }
    }
}

/// DF4: one resolved virtual-disk click — the backing physical disk the
/// Deep-Dive opens (inventory-guaranteed), the backing partition to
/// pre-select (`None` when the slave is a whole disk), and the dm/uuid
/// tag (`None` when the target is neither CRYPT/LUKS nor LVM2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmBacking {
    /// Backing physical disk name (`nvme0n1`, `sdd`).
    pub disk: String,
    /// Backing partition to pre-select (`nvme0n1p3`; `None` = whole disk).
    pub partition: Option<String>,
    /// Virtual-volume tag from the clicked device's `dm/uuid`.
    pub kind: Option<VirtualKind>,
}

/// DF4: resolve a clicked disk-panel label to the backing physical disk
/// of a mounted virtual/encrypted volume. Linux rows key on the sysinfo
/// device name — a dm-crypt/LUKS/LVM mount reads `dm-<N>` or
/// `mapper/<name>`, which the DD1 allow-list drops from the inventory,
/// so `parent_disk_for` never claimed them (the silent dead click). This
/// walks `/sys/block` back to physical ground (transitive `slaves/*`),
/// tags the target from `dm/uuid` and hands back the backing disk
/// **only when the inventory holds it** — the click then opens that
/// disk's Deep-Dive with its backing partition pre-selected. Off Linux
/// (or an unresolvable label) this is `None`: the click opens nothing,
/// never a guessed disk.
pub fn dm_backing(label: &str, inventory: &[PhysicalDisk]) -> Option<DmBacking> {
    #[cfg(target_os = "linux")]
    {
        resolve_backing(Path::new(SYS_BLOCK), label, inventory)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (label, inventory);
        None
    }
}

/// DF4: the root-parameterized resolution — [`dm_backing`] passes the
/// real `/sys/block`; the fixture tests (unix) pass a hand-authored tree
/// (the `sysfs::scan` root discipline). Every step degrades to `None`
/// (never a guessed disk): an unknown label form, slaves gone or over
/// the hop budget, or the inventory not holding the backing disk.
pub(super) fn resolve_backing(
    root: &Path,
    label: &str,
    inventory: &[PhysicalDisk],
) -> Option<DmBacking> {
    // `mapper/<name>` labels need the dm/name join table; `dm-<N>`
    // labels name their own device (no enumeration).
    let named: Vec<(String, String)> = if label.starts_with("mapper/") {
        dm_name_table(root)
    } else {
        Vec::new()
    };
    let device = dm_device_of_label(label, &named)?;
    let kind = dm_uuid_kind(&read_dm_attr(root, &device, "uuid"));
    let backing = walk_to_physical(&device, |dev| slaves_of(root, dev))?;
    let (disk, partition) = backing_parent(&backing)?;
    inventory
        .iter()
        .any(|d| d.name == disk)
        .then_some(DmBacking {
            disk,
            partition,
            kind,
        })
}

/// DF4: the `dm-<digits>`/`mapper/<name>` panel label → dm device name.
/// `dm-<digits>` names its own device; `mapper/<name>` joins the dm/name
/// table; anything else is not a virtual row (`None` — the caller's
/// name-suffix path already claimed the rest).
pub(super) fn dm_device_of_label(label: &str, named: &[(String, String)]) -> Option<String> {
    if let Some(rest) = label.strip_prefix("dm-") {
        return (!rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            .then(|| label.to_owned());
    }
    let mapper = label.strip_prefix("mapper/")?;
    named
        .iter()
        .find(|(_, name)| name == mapper)
        .map(|(device, _)| device.clone())
}

/// DF4: the transitive slave walk — BFS from `start` through `slaves_of`
/// until an allow-listed physical device ([`super::sysfs::classify`])
/// answers; `None` when the stack bottoms out (slaves gone), cycles
/// (visited set) or the hop budget expires. Slave order is the caller's
/// (the live reader sorts, so mdraid resolution stays deterministic).
pub(super) fn walk_to_physical<F>(start: &str, slaves_of: F) -> Option<String>
where
    F: Fn(&str) -> Vec<String>,
{
    let mut visited = HashSet::new();
    visited.insert(start.to_owned());
    let mut queue = VecDeque::new();
    queue.push_back(start.to_owned());
    for _ in 0..MAX_WALK_HOPS {
        let device = queue.pop_front()?;
        if super::sysfs::classify(&device).is_some() {
            return Some(device);
        }
        for slave in slaves_of(&device) {
            if visited.insert(slave.clone()) {
                queue.push_back(slave);
            }
        }
    }
    None
}

/// DF4: backing device → (disk, partition): a partition strips to its
/// family-aware parent (`nvme0n1p3` → `nvme0n1`, `sda1` → `sda` — the
/// DD1 rule); a whole disk is its own parent with no pre-selection.
/// Non-allow-listed devices never resolve (the walk only returns
/// allow-listed ones — belt-and-braces).
pub(super) fn backing_parent(device: &str) -> Option<(String, Option<String>)> {
    super::sysfs::classify(device)?;
    match super::sysfs::strip_partition_suffix(device) {
        Some(parent) => Some((parent.to_owned(), Some(device.to_owned()))),
        None => Some((device.to_owned(), None)),
    }
}

/// DF4: the dm/uuid target tag — `CRYPT-`/`LUKS2-` →
/// [`VirtualKind::Encrypted`], `LVM2-` → [`VirtualKind::Lvm`] (case-
/// insensitive); anything else (`MULTI-`, garbage, empty) degrades to
/// `None` — never a guessed tag.
pub(super) fn dm_uuid_kind(uuid: &str) -> Option<VirtualKind> {
    let upper = uuid.trim().to_ascii_uppercase();
    if upper.starts_with("CRYPT-") || upper.starts_with("LUKS2-") {
        Some(VirtualKind::Encrypted)
    } else if upper.starts_with("LVM2-") {
        Some(VirtualKind::Lvm)
    } else {
        None
    }
}

// --- DF4 live sysfs reads (portable `std::fs` — the fixture tree feeds
// them the same shapes; only `dm_backing`'s root is platform-gated). ----

/// One dm device's `dm/` attribute (uuid/name), trimmed; empty when
/// unreadable (the per-field degrade).
fn read_dm_attr(root: &Path, device: &str, file: &str) -> String {
    fs::read_to_string(root.join(device).join("dm").join(file))
        .map(|value| value.trim().to_owned())
        .unwrap_or_default()
}

/// One dm device's slave names, sorted (deterministic mdraid
/// resolution); empty when the farm is unreadable (the walk then
/// bottoms out honestly).
fn slaves_of(root: &Path, device: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root.join(device).join("slaves"))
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

/// Every `(dm-<N>, mapper-name)` pair under the root — the
/// `mapper/<name>` label join table (dm/name is world-readable).
fn dm_name_table(root: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut named: Vec<(String, String)> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("dm-"))
        .filter_map(|name| {
            let mapper = read_dm_attr(root, &name, "name");
            (!mapper.is_empty()).then_some((name, mapper))
        })
        .collect();
    named.sort();
    named
}
