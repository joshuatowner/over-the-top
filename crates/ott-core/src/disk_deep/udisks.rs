//! DF5: unmounted partition metadata — the optional cached UDisks2
//! `Block.IdType`/`Block.IdLabel` enrichment (research §3.3: UDisks2 is
//! the only unprivileged fs-type source for *unmounted* partitions —
//! `blkid`/`file -s` need block-device reads, UDisks2's read-only props
//! are open to everyone while `udisks2` runs).
//!
//! Contract:
//!
//! - **One round trip:** a single `GetManagedObjects` call over the
//!   UDisks2 root answers every block-device object with all its
//!   properties; each `/block_devices/<name>` object-path basename is
//!   the DD1 kernel-name join key (`sda3`, `nvme0n1p1`).
//! - **≥60 s cache:** the deep-dive shell re-samples the inventory per
//!   frame while `IdType`/`IdLabel` only change on reformat — the
//!   process-wide cache mirrors the SA1 SMART window (E10 §3.1(d)). A
//!   bus failure stamps too (empty map): a bus-down host retries at
//!   most once per window and a late `udisksd` start self-heals within
//!   it — the D-Bus surface is never touched per frame.
//! - **Per-field degrade** (E09 §5 rule 1): no `udisks` feature / bus
//!   down / no entry / blank property → `None`. Mounted partitions keep
//!   the kernel's live mount-table fs ([`PartitionUsage::fs_type`]),
//!   which outranks the enrichment at render time.
//!
//! The pure merge ([`apply_fs_meta`]) and the timestamp-injected
//! [`MetaCache`] compile and unit-test on every OS; only the D-Bus lane
//! is gated on the `udisks` feature + Linux (the `zbus` dep is
//! target-gated in Cargo.toml — the default build stays zero-D-Bus).

// Off the `udisks` lane the pure parts have no production caller (the
// feature-gated `enrich_inventory` is the only one) — the scoped allow
// keeps `clippy -D warnings` green on every build without gating the
// merge/cache contract out of the cross-platform test runs (the
// `sysfs`/`mounts` PK4 discipline).
#![cfg_attr(not(all(feature = "udisks", target_os = "linux")), allow(dead_code))]

use std::collections::HashMap;

// The D-Bus lane's zbus surface (Linux + `udisks` feature only — the
// dep is target-gated, so the imports must be too).
#[cfg(all(feature = "udisks", target_os = "linux"))]
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use super::PhysicalDisk;

/// One partition's UDisks2 filesystem identity (pure data — the merge
/// and the D-Bus extraction share it).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PartitionFsMeta {
    /// `Block.IdType` — the fs UUID scheme (`ext4`, `ntfs`, `BitLocker`).
    pub(super) id_type: Option<String>,
    /// `Block.IdLabel` — the filesystem volume label (blank → `None`).
    pub(super) id_label: Option<String>,
}

/// Pure merge: fills `fs_type`/`fs_label` on every partition `meta`
/// names. Partitions the map does not carry — and an empty map — keep
/// their `None`s: per-field degrade, never fabricated (E09 §5 rule 1).
pub(super) fn apply_fs_meta(disks: &mut [PhysicalDisk], meta: &HashMap<String, PartitionFsMeta>) {
    for disk in disks {
        for part in &mut disk.partitions {
            if let Some(m) = meta.get(&part.name) {
                part.fs_type.clone_from(&m.id_type);
                part.fs_label.clone_from(&m.id_label);
            }
        }
    }
}

/// Minimum seconds between UDisks2 metadata fetches — mirrors the SA1
/// SMART cache window (E10 §3.1(d)).
pub(super) const META_CACHE_MIN_S: u64 = 60;

/// The ≥60 s metadata cache with caller-supplied timestamps (the
/// [`CachedSmartBackend`](crate::disk_smart::CachedSmartBackend)
/// discipline — no wall-clock dependency inside, so the tests stay
/// synthetic). A failure stamps too: the bus-down host retries at most
/// once per window instead of per frame.
#[derive(Debug, Default)]
pub(super) struct MetaCache {
    min_interval_s: u64,
    entry: Option<(u64, HashMap<String, PartitionFsMeta>)>,
}

impl MetaCache {
    /// New cache with an explicit window (production keeps
    /// [`META_CACHE_MIN_S`]; tests use short windows).
    pub(super) const fn new(min_interval_s: u64) -> Self {
        Self {
            min_interval_s,
            entry: None,
        }
    }

    /// Read at `now`: the cached map while it is younger than the
    /// window, otherwise exactly one `fetch` that re-stamps the cache.
    pub(super) fn get(
        &mut self,
        now: u64,
        fetch: impl FnOnce() -> HashMap<String, PartitionFsMeta>,
    ) -> HashMap<String, PartitionFsMeta> {
        if let Some((fetched, meta)) = &self.entry {
            // A backwards clock saturates to age 0 → stays cached (a
            // clock jump must never trigger a D-Bus storm).
            if now.saturating_sub(*fetched) < self.min_interval_s {
                return meta.clone();
            }
        }
        let meta = fetch();
        self.entry = Some((now, meta.clone()));
        meta
    }
}

// ── The D-Bus lane (Linux + `udisks` feature only) ──────────────────────────

/// UDisks2 system-bus destination, object root and interfaces (mirror
/// the `disk_smart::udisks` constants — the SA1 client's grammar).
#[cfg(all(feature = "udisks", target_os = "linux"))]
const UDISKS_DEST: &str = "org.freedesktop.UDisks2";
#[cfg(all(feature = "udisks", target_os = "linux"))]
const UDISKS_ROOT: &str = "/org/freedesktop/UDisks2";
#[cfg(all(feature = "udisks", target_os = "linux"))]
const BLOCK_IFACE: &str = "org.freedesktop.UDisks2.Block";
#[cfg(all(feature = "udisks", target_os = "linux"))]
const OBJECT_MANAGER_IFACE: &str = "org.freedesktop.DBus.ObjectManager";

/// `GetManagedObjects` reply shape (`a{oa{sa{sv}}}`): object path →
/// interface → property → value (the SA1 client's alias).
#[cfg(all(feature = "udisks", target_os = "linux"))]
type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// The process-wide metadata cache: one UDisks2 fetch per ≥60 s window
/// for the whole process (the host's partitions are
/// provider-independent — the `udisks_smart_snapshot` precedent).
#[cfg(all(feature = "udisks", target_os = "linux"))]
static META_CACHE: std::sync::Mutex<MetaCache> =
    std::sync::Mutex::new(MetaCache::new(META_CACHE_MIN_S));

/// Enrich one inventory with the cached UDisks2 `IdType`/`IdLabel` map
/// and hand it back (the provider's `sample_disk_inventory` seam). An
/// empty inventory short-circuits — no D-Bus trip.
#[cfg(all(feature = "udisks", target_os = "linux"))]
pub(crate) fn enrich_inventory(mut disks: Vec<PhysicalDisk>) -> Vec<PhysicalDisk> {
    if disks.is_empty() {
        return disks;
    }
    let mut guard = META_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let meta = guard.get(now_s(), collect_fs_meta);
    drop(guard);
    apply_fs_meta(&mut disks, &meta);
    disks
}

/// Epoch seconds (the `udisks_smart_snapshot` stamp grammar).
#[cfg(all(feature = "udisks", target_os = "linux"))]
fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// One `GetManagedObjects` round trip → the metadata map; empty on any
/// bus/UDisks failure (the honest degrade — the cache stamps it for the
/// window, and a late `udisksd` start self-heals).
#[cfg(all(feature = "udisks", target_os = "linux"))]
fn collect_fs_meta() -> HashMap<String, PartitionFsMeta> {
    let Some(managed) = managed_objects() else {
        return HashMap::new();
    };
    block_fs_meta(&managed)
}

/// The SA1 client's `GetManagedObjects` call, verbatim.
#[cfg(all(feature = "udisks", target_os = "linux"))]
fn managed_objects() -> Option<ManagedObjects> {
    let conn = zbus::blocking::Connection::system().ok()?;
    let mgr =
        zbus::blocking::Proxy::new(&conn, UDISKS_DEST, UDISKS_ROOT, OBJECT_MANAGER_IFACE).ok()?;
    mgr.call("GetManagedObjects", &()).ok()
}

/// Pure extraction from the managed-objects map: `/block_devices/<name>`
/// object paths → DD1 join-key basenames → `Block.IdType`/`Block.IdLabel`
/// (trimmed, blank → `None`). Drive/Manager objects are ignored; the
/// D-Bus path charset's `_` escaping (`dm_2d0`) can never match an
/// inventory name, so it harmlessly rides along as an unused key.
#[cfg(all(feature = "udisks", target_os = "linux"))]
pub(super) fn block_fs_meta(managed: &ManagedObjects) -> HashMap<String, PartitionFsMeta> {
    let mut meta: HashMap<String, PartitionFsMeta> = HashMap::new();
    for (path, interfaces) in managed {
        let path = path.as_str();
        let Some((prefix, name)) = path.rsplit_once('/') else {
            continue;
        };
        if !prefix.ends_with("/block_devices") || name.is_empty() {
            continue;
        }
        let Some(block) = interfaces.get(BLOCK_IFACE) else {
            continue;
        };
        let entry = meta.entry(name.to_owned()).or_default();
        entry.id_type = string_prop(block, "IdType");
        entry.id_label = string_prop(block, "IdLabel");
    }
    meta
}

/// Trimmed non-blank string property (missing key / wrong type / blank
/// → `None` — the `trimmed_identity` grammar, inlined).
#[cfg(all(feature = "udisks", target_os = "linux"))]
fn string_prop(block: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    block
        .get(key)
        .cloned()
        .and_then(|value| String::try_from(value).ok())
        .and_then(|s| {
            let trimmed = s.trim_matches(|c: char| c == '\0' || c.is_whitespace());
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        })
}
