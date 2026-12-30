//! DF5: UDisks2 metadata contract tests — the pure merge + the
//! timestamp-injected cache on every OS, the `udisks`-gated offline
//! extraction (hand-built `OwnedValue` maps — no bus needed) and the
//! live-host smoke (graceful degrade where `udisksd` is not running,
//! the `disk_smart` smoke pattern: the contract holds, no host story
//! is ever demanded).

use std::collections::HashMap;

use super::udisks::{apply_fs_meta, MetaCache, PartitionFsMeta, META_CACHE_MIN_S};
use super::{Bus, DiskClass, DiskPartition, PhysicalDisk};

/// A bare partition row (geometry zero — the merge never reads it).
fn part(name: &str) -> DiskPartition {
    DiskPartition {
        name: name.to_owned(),
        size_bytes: 0,
        start_sector: 0,
        partname: None,
        fs_type: None,
        fs_label: None,
    }
}

/// One bare disk carrying `parts`.
fn disk(name: &str, parts: Vec<DiskPartition>) -> PhysicalDisk {
    PhysicalDisk {
        name: name.to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: Bus::Unknown,
        disk_class: DiskClass::Unknown,
        size_bytes: 0,
        rotational: None,
        removable: false,
        partitions: parts,
    }
}

/// One metadata entry.
fn meta(id_type: Option<&str>, id_label: Option<&str>) -> PartitionFsMeta {
    PartitionFsMeta {
        id_type: id_type.map(str::to_owned),
        id_label: id_label.map(str::to_owned),
    }
}

#[test]
fn apply_fs_meta_fills_only_the_named_partitions() {
    let mut disks = vec![disk("sda", vec![part("sda1"), part("sda2"), part("sda3")])];
    let mut map: HashMap<String, PartitionFsMeta> = HashMap::new();
    map.insert(
        "sda2".to_owned(),
        meta(Some("ntfs"), Some("Games and Data")),
    );
    apply_fs_meta(&mut disks, &map);
    assert_eq!(disks[0].partitions[0].fs_type, None);
    assert_eq!(disks[0].partitions[0].fs_label, None);
    assert_eq!(disks[0].partitions[1].fs_type.as_deref(), Some("ntfs"));
    assert_eq!(
        disks[0].partitions[1].fs_label.as_deref(),
        Some("Games and Data")
    );
    // A half-entry fills per field; an empty map is a no-op; the merge
    // is idempotent (re-applying the same map changes nothing).
    map.clear();
    map.insert("sda3".to_owned(), meta(Some("ext4"), None));
    apply_fs_meta(&mut disks, &map);
    assert_eq!(disks[0].partitions[2].fs_type.as_deref(), Some("ext4"));
    assert_eq!(disks[0].partitions[2].fs_label, None);
    apply_fs_meta(&mut disks, &map);
    assert_eq!(disks[0].partitions[2].fs_type.as_deref(), Some("ext4"));
    apply_fs_meta(&mut disks, &HashMap::new());
    assert_eq!(disks[0].partitions[1].fs_type.as_deref(), Some("ntfs"));
}

#[test]
fn apply_fs_meta_never_clobbers_the_sysfs_partname() {
    // DF5's two sources are orthogonal: the merge fills `fs_type` /
    // `fs_label` only — the scan's GPT `PARTNAME` rides untouched.
    let mut p = part("sda1");
    p.partname = Some("Basic data partition".to_owned());
    let mut disks = vec![disk("sda", vec![p])];
    let mut map: HashMap<String, PartitionFsMeta> = HashMap::new();
    map.insert("sda1".to_owned(), meta(Some("ntfs"), None));
    apply_fs_meta(&mut disks, &map);
    assert_eq!(
        disks[0].partitions[0].partname.as_deref(),
        Some("Basic data partition")
    );
    assert_eq!(disks[0].partitions[0].fs_type.as_deref(), Some("ntfs"));
}

#[test]
fn meta_cache_serves_the_window_then_refetches() {
    assert_eq!(META_CACHE_MIN_S, 60, "the SA1 SMART window, mirrored");
    let mut cache = MetaCache::new(META_CACHE_MIN_S);
    let calls = std::cell::Cell::new(0);
    let fetch = || {
        calls.set(calls.get() + 1);
        let mut map: HashMap<String, PartitionFsMeta> = HashMap::new();
        map.insert("sda1".to_owned(), meta(Some("ntfs"), None));
        map
    };
    // First read fetches; anything inside the window is served cached.
    assert_eq!(cache.get(100, fetch).len(), 1);
    assert_eq!(calls.get(), 1);
    assert!(!cache.get(159, fetch).is_empty());
    assert_eq!(calls.get(), 1, "inside the window: no second D-Bus trip");
    // The window expires → exactly one refetch, re-stamped.
    assert_eq!(cache.get(160, fetch).len(), 1);
    assert_eq!(calls.get(), 2);
    // A backwards clock saturates to age 0 → stays cached (never a
    // D-Bus storm on a clock jump).
    assert!(!cache.get(50, fetch).is_empty());
    assert_eq!(calls.get(), 2);
}

// ── The `udisks`-gated lane (Linux + feature only) ──────────────────────────

/// Offline extraction: hand-built `GetManagedObjects` replies — only
/// `/block_devices/` objects join, blank/missing/wrong-typed properties
/// degrade per field, drive & manager objects are ignored.
#[cfg(all(feature = "udisks", target_os = "linux"))]
#[test]
fn block_fs_meta_reads_block_devices_only() {
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use super::udisks::block_fs_meta;

    type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;
    let block_iface = "org.freedesktop.UDisks2.Block".to_owned();
    let props = |id_type: Option<&str>, id_label: Option<&str>| {
        let mut m: HashMap<String, OwnedValue> = HashMap::new();
        if let Some(t) = id_type {
            m.insert(
                "IdType".to_owned(),
                OwnedValue::try_from(Value::from(t)).unwrap(),
            );
        }
        if let Some(l) = id_label {
            m.insert(
                "IdLabel".to_owned(),
                OwnedValue::try_from(Value::from(l)).unwrap(),
            );
        }
        m
    };
    let root = "/org/freedesktop/UDisks2/block_devices/";
    let rows: Vec<(String, String, HashMap<String, OwnedValue>)> = vec![
        (
            format!("{root}sda3"),
            block_iface.clone(),
            props(Some("ntfs"), Some("  Games and Data  ")),
        ),
        (
            format!("{root}sdb1"),
            block_iface.clone(),
            props(Some(""), Some("  ")),
        ),
        (
            format!("{root}sdc1"),
            block_iface.clone(),
            props(None, Some("DATA")),
        ),
        // Ignored: a drive object and the Manager (no block_devices
        // prefix — the extraction skips them).
        (
            "/org/freedesktop/UDisks2/drives/WDC_X".to_owned(),
            "org.freedesktop.UDisks2.Drive".to_owned(),
            props(Some("ntfs"), None),
        ),
        (
            "/org/freedesktop/UDisks2/Manager".to_owned(),
            block_iface,
            HashMap::new(),
        ),
    ];
    let mut managed: Managed = HashMap::new();
    for (path, iface, props) in rows {
        let mut ifaces: HashMap<String, HashMap<String, OwnedValue>> = HashMap::new();
        ifaces.insert(iface, props);
        managed.insert(OwnedObjectPath::try_from(path.as_str()).unwrap(), ifaces);
    }

    let meta = block_fs_meta(&managed);
    assert_eq!(meta.len(), 3, "drives/Manager objects never join");
    assert_eq!(meta["sda3"].id_type.as_deref(), Some("ntfs"));
    assert_eq!(meta["sda3"].id_label.as_deref(), Some("Games and Data"));
    // Blank IdType/IdLabel degrade to `None` (never a blank story).
    assert_eq!(meta["sdb1"].id_type, None);
    assert_eq!(meta["sdb1"].id_label, None);
    // Missing key → `None` for that field only.
    assert_eq!(meta["sdc1"].id_type, None);
    assert_eq!(meta["sdc1"].id_label.as_deref(), Some("DATA"));
}

/// Live-host smoke: scan + enrich the real inventory. Where `udisksd`
/// is not running (containers/chroots/CI) every field honestly stays
/// `None` and the contract still holds — the test never demands a
/// specific host story.
#[cfg(all(feature = "udisks", target_os = "linux"))]
#[test]
fn live_host_smoke() {
    use super::{DiskInventoryProvider as _, SystemDiskInventory};

    let disks = super::udisks::enrich_inventory(SystemDiskInventory.scan_disks());
    if disks.is_empty() {
        eprintln!("smoke: no sysfs block inventory — nothing to smoke");
        return;
    }
    let mut enriched = 0;
    for disk in &disks {
        for part in &disk.partitions {
            if part.fs_type.is_some() || part.fs_label.is_some() {
                enriched += 1;
            }
            eprintln!(
                "smoke {}/{}: partname={:?} fs={:?} label={:?}",
                disk.name, part.name, part.partname, part.fs_type, part.fs_label
            );
        }
    }
    eprintln!("smoke: {enriched} partitions carry UDisks2 metadata");
}
