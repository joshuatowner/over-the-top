//! DD1 fixture-tree tests: real `std::fs` reads against hand-authored
//! `/sys/block` trees mirroring the host-verified kernel 7.3 layout
//! (top-level disk symlinks, partitions nested under their disk's
//! directory, `device` identity symlinks, libata paths for SATA
//! detection). Every test builds a unique temp root; the root is removed
//! on drop.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::sysfs::{self, scan};
use super::{Bus, DiskClass, DiskInventoryProvider, MockDiskInventory};

/// Unique temp fixture root per test (parallel-safe: pid + counter),
/// mirroring the real two-level sysfs layout: `<base>/block` (the scan
/// root, a symlink farm) + `<base>/devices` (real device directories).
struct FixtureRoot {
    base: PathBuf,
    root: PathBuf,
}

impl FixtureRoot {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut base = std::env::temp_dir();
        base.push(format!(
            "ott_diskdeep_fixture_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(base.join("block")).expect("create block root");
        fs::create_dir_all(base.join("devices")).expect("create devices farm");
        Self {
            root: base.join("block"),
            base,
        }
    }

    /// Real device directory under `<base>/devices/<rel>` with the given
    /// sysfs attribute files (nested paths like `queue/rotational` are
    /// created on demand); omitted keys are simply not written
    /// (defensive-read coverage). Returns the real directory path.
    fn device(&self, rel: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = self.base.join("devices").join(rel);
        fs::create_dir_all(&dir).expect("create device dir");
        for (file, content) in files {
            let path = dir.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create attribute parent");
            }
            fs::write(&path, content).expect("write sysfs attribute");
        }
        dir
    }

    /// Symlink `<root>/<name>` → `target` (absolute targets resolve
    /// identically to sysfs's relative links under `canonicalize`).
    fn link(&self, name: &str, target: &Path) {
        std::os::unix::fs::symlink(target, self.root.join(name)).expect("link device");
    }

    /// `device` identity symlink inside a disk directory → identity dir
    /// (the NVMe controller / ATA SCSI LUN seam).
    fn identity_link(&self, disk_dir: &Path, identity_dir: &Path) {
        std::os::unix::fs::symlink(identity_dir, disk_dir.join("device")).expect("link identity");
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// ATA disk behind libata (`ata2` path component): identity on the SCSI
/// LUN directory (padded), two nested partitions with deliberately
/// non-monotonic starts (sda2 @ 2048 < sda1 @ 1050624).
fn seed_ata(fx: &FixtureRoot) {
    let lun = fx.device(
        "pci/0000:00:17.0/ata2/host1/target1:0:0/1:0:0:0",
        &[
            ("vendor", "SAMSUNG  \n"),
            ("model", "SSD 860 EVO \n"),
            ("serial", "S3ZANM0KB92314D\n"),
        ],
    );
    let sda = fx.device(
        "pci/0000:00:17.0/ata2/host1/target1:0:0/1:0:0:0/block/sda",
        &[
            ("size", "2097152\n"),
            ("removable", "0\n"),
            ("queue/rotational", "0\n"),
        ],
    );
    fx.identity_link(&sda, &lun);
    fx.device(
        "pci/0000:00:17.0/ata2/host1/target1:0:0/1:0:0:0/block/sda/sda1",
        &[
            ("partition", "1\n"),
            ("start", "1050624\n"),
            ("size", "1048576\n"),
            // DF5: the host-verified uevent shape — the scan extracts
            // the GPT name from it.
            (
                "uevent",
                "DEVNAME=sda1\nPARTNAME=Microsoft reserved partition\n",
            ),
        ],
    );
    fx.device(
        "pci/0000:00:17.0/ata2/host1/target1:0:0/1:0:0:0/block/sda/sda2",
        &[
            ("partition", "2\n"),
            ("start", "2048\n"),
            ("size", "524288\n"),
        ],
    );
    fx.link("sda", &sda);
}

/// NVMe namespace: identity on the controller directory (space-padded
/// model/serial, no vendor file), one nested `p1` partition.
fn seed_nvme(fx: &FixtureRoot) {
    let ctrl = fx.device(
        "pci/0000:01:00.0/nvme/nvme0",
        &[
            ("model", "INTEL SSDPEKNW010T8                    \n"),
            ("serial", "BTNH90340ADG1P0B      \n"),
            ("firmware_rev", "002C\n"),
        ],
    );
    let ns = fx.device(
        "pci/0000:01:00.0/nvme/nvme0/nvme0n1",
        &[
            ("size", "3907029168\n"),
            ("removable", "0\n"),
            ("queue/rotational", "0\n"),
        ],
    );
    fx.identity_link(&ns, &ctrl);
    fx.device(
        "pci/0000:01:00.0/nvme/nvme0/nvme0n1/nvme0n1p1",
        &[
            ("partition", "1\n"),
            ("start", "2048\n"),
            ("size", "2097152\n"),
        ],
    );
    fx.link("nvme0n1", &ns);
}

/// Virtio disk: no `device` symlink at all → identity stays `None`.
fn seed_virtio(fx: &FixtureRoot) {
    let vda = fx.device(
        "pci/0000:00:05.0/virtio2/block/vda",
        &[
            ("size", "10485760\n"),
            ("removable", "0\n"),
            ("queue/rotational", "0\n"),
        ],
    );
    fx.link("vda", &vda);
}

/// MMC disk: nested partition, no identity source.
fn seed_mmc(fx: &FixtureRoot) {
    let mmc = fx.device(
        "mmc_host/mmc0/mmc0:0001/block/mmcblk0",
        &[
            ("size", "30372864\n"),
            ("removable", "0\n"),
            ("queue/rotational", "0\n"),
        ],
    );
    fx.device(
        "mmc_host/mmc0/mmc0:0001/block/mmcblk0/mmcblk0p1",
        &[
            ("partition", "1\n"),
            ("start", "4096\n"),
            ("size", "1024\n"),
        ],
    );
    fx.link("mmcblk0", &mmc);
}

/// Generic disk with nested partitions: `parts` = (name, start, size).
fn seed_disk(fx: &FixtureRoot, rel: &str, rotational: &str, parts: &[(&str, &str, &str)]) {
    let dir = fx.device(
        rel,
        &[
            ("size", "1048576\n"),
            ("removable", "0\n"),
            ("queue/rotational", rotational),
        ],
    );
    for (name, start, size) in parts {
        fx.device(
            &format!("{rel}/{name}"),
            &[("partition", "1\n"), ("start", start), ("size", size)],
        );
    }
    fx.link(rel.rsplit('/').next().expect("device name"), &dir);
}

/// ATA/libata disk: bus from the `ata2` path component, trimmed LUN
/// identity, raw rotational, and partitions sorted by (`start`, name)
/// even when the kernel reports them out of order.
#[test]
fn fixture_ata_disk_identity_and_partition_sorting() {
    let fx = FixtureRoot::new("ata");
    seed_ata(&fx);
    let disks = scan(&fx.root);
    assert_eq!(disks.len(), 1);
    let sda = &disks[0];
    assert_eq!(sda.bus, Bus::Sata);
    assert_eq!(sda.disk_class, DiskClass::Ssd);
    assert_eq!(sda.size_bytes, 2097152 * 512);
    assert_eq!(sda.rotational, Some(false));
    assert!(!sda.removable);
    assert_eq!(sda.vendor.as_deref(), Some("SAMSUNG"));
    assert_eq!(sda.model.as_deref(), Some("SSD 860 EVO"));
    assert_eq!(sda.serial.as_deref(), Some("S3ZANM0KB92314D"));
    let order: Vec<(&str, u64)> = sda
        .partitions
        .iter()
        .map(|p| (p.name.as_str(), p.start_sector))
        .collect();
    assert_eq!(order, [("sda2", 2048), ("sda1", 1050624)]);
    assert_eq!(sda.partitions[0].size_bytes, 524288 * 512);
    assert_eq!(sda.partitions[1].size_bytes, 1048576 * 512);
    // DF5: sda1's GPT name rides its uevent blob; sda2 (no uevent
    // file) degrades to `None` — never a fabricated name.
    assert_eq!(
        sda.partitions[1].partname.as_deref(),
        Some("Microsoft reserved partition")
    );
    assert_eq!(sda.partitions[0].partname, None);
}

/// NVMe: bus/class from the name family, model/serial trimmed off the
/// controller directory, `vendor` honestly `None` (no such file).
#[test]
fn fixture_nvme_identity_from_controller_dir() {
    let fx = FixtureRoot::new("nvme");
    seed_nvme(&fx);
    let disks = scan(&fx.root);
    assert_eq!(disks.len(), 1);
    let nvme = &disks[0];
    assert_eq!(nvme.name, "nvme0n1");
    assert_eq!(nvme.bus, Bus::Nvme);
    assert_eq!(nvme.disk_class, DiskClass::NvmeSsd);
    assert_eq!(nvme.model.as_deref(), Some("INTEL SSDPEKNW010T8"));
    assert_eq!(nvme.serial.as_deref(), Some("BTNH90340ADG1P0B"));
    assert_eq!(nvme.vendor, None);
    assert_eq!(nvme.size_bytes, 3907029168 * 512);
    assert_eq!(nvme.partitions.len(), 1);
    assert_eq!(nvme.partitions[0].start_sector, 2048);
}

/// Virtio + MMC: name-family buses, per-field identity degrade (no
/// `device` link → all `None`), nested partitions attached.
#[test]
fn fixture_virtio_and_mmc_degrade_per_field() {
    let fx = FixtureRoot::new("vm");
    seed_virtio(&fx);
    seed_mmc(&fx);
    let disks = scan(&fx.root);

    let vda = disks.iter().find(|d| d.name == "vda").expect("vda");
    assert_eq!(vda.bus, Bus::Virtio);
    assert_eq!(vda.disk_class, DiskClass::Ssd);
    assert_eq!(vda.vendor, None);
    assert_eq!(vda.model, None);
    assert_eq!(vda.serial, None);
    assert!(vda.partitions.is_empty());

    let mmc = disks.iter().find(|d| d.name == "mmcblk0").expect("mmcblk0");
    assert_eq!(mmc.bus, Bus::Mmc);
    assert_eq!(mmc.disk_class, DiskClass::Ssd);
    assert_eq!(mmc.partitions.len(), 1);
    assert_eq!(mmc.partitions[0].start_sector, 4096);
}

/// The inventory comes out name-sorted regardless of readdir order.
#[test]
fn fixture_inventory_sorts_disks_by_name() {
    let fx = FixtureRoot::new("allbuses");
    seed_ata(&fx);
    seed_nvme(&fx);
    seed_virtio(&fx);
    seed_mmc(&fx);
    let disks = scan(&fx.root);
    let names: Vec<&str> = disks.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["mmcblk0", "nvme0n1", "sda", "vda"]);
    let buses: Vec<Bus> = disks.iter().map(|d| d.bus).collect();
    assert_eq!(buses, [Bus::Mmc, Bus::Nvme, Bus::Sata, Bus::Virtio]);
}

/// The DD1 allow-list drops loop/ram/zram/optical/logical/RPMB noise and
/// orphans partitions whose parent is not inventoried (the snap
/// `loop0p1` story), including partitions nested under filtered disks.
#[test]
fn fixture_filters_noise_devices_and_orphan_partitions() {
    let fx = FixtureRoot::new("noise");

    for name in ["ram0", "zram0", "sr0", "dm-0", "md127", "mmcblk0rpmb"] {
        let dir = fx.device(
            &format!("farm/{name}"),
            &[
                ("size", "1048576\n"),
                ("queue/rotational", "0\n"),
                ("removable", "0\n"),
            ],
        );
        fx.link(name, &dir);
    }

    // Orphan top-level partition: the parent `loop0` is filtered and the
    // name strip resolves to nothing (`loop*` is not an allowed family).
    let orphan = fx.device(
        "farm/loop0p1",
        &[("partition", "1\n"), ("start", "0\n"), ("size", "8\n")],
    );
    fx.link("loop0p1", &orphan);

    // Partition nested under a filtered disk: the nested walk only
    // visits allow-listed disks, so it is never seen.
    let loop0 = fx.device("farm/loop0", &[("size", "1048576\n")]);
    fx.device(
        "farm/loop0/loop0p1",
        &[("partition", "1\n"), ("start", "0\n"), ("size", "8\n")],
    );
    fx.link("loop0", &loop0);

    assert!(scan(&fx.root).is_empty());
}

/// Flat-kernel layout: loose top-level partitions resolve onto their
/// disk (name-strip fallback when the realpath parent is unknown), the
/// nested walk wins and dedups, and `resolve_parent` prefers the
/// canonical path over the name strip.
#[test]
fn fixture_loose_partitions_resolve_and_dedup() {
    let fx = FixtureRoot::new("loose");

    // ATA disk with no nested partitions (the flat-kernel seam).
    let sda = fx.device(
        "pci/ata1/host0/target0:0:0/0:0:0:0/block/sda",
        &[
            ("size", "2097152\n"),
            ("removable", "0\n"),
            ("queue/rotational", "0\n"),
        ],
    );
    fx.link("sda", &sda);

    // sda1: top-level link to a directory nested under the disk's real
    // directory — the nested walk attaches it; the loose pass must
    // dedup rather than double-attach.
    let nested = fx.device(
        "pci/ata1/host0/target0:0:0/0:0:0:0/block/sda/sda1",
        &[
            ("partition", "1\n"),
            ("start", "2048\n"),
            ("size", "1024\n"),
        ],
    );
    fx.link("sda1", &nested);

    // sda2: top-level link to a loose directory (realpath parent "loose"
    // is no disk) — the name-strip fallback resolves it onto sda.
    let loose = fx.device(
        "loose/sda2",
        &[
            ("partition", "2\n"),
            ("start", "4096\n"),
            ("size", "2048\n"),
        ],
    );
    fx.link("sda2", &loose);

    let disks = scan(&fx.root);
    assert_eq!(disks.len(), 1);
    let names: Vec<&str> = disks[0]
        .partitions
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["sda1", "sda2"]); // sda1 attached exactly once

    // Direct `resolve_parent` coverage: the canonicalize branch beats
    // the name strip (a partition under an inventoried disk directory
    // resolves even when its own name strips to nothing).
    let mock = MockDiskInventory::standard().scan_disks();
    let under = fx.device("flat/sda/child1", &[("partition", "1\n"), ("start", "8\n")]);
    assert_eq!(
        sysfs::resolve_parent("child1", &under, &mock).as_deref(),
        Some("sda")
    );
    // Orphan: no inventoried parent by path or by name.
    let orphan = fx.device("farm/loop0p1", &[("partition", "1\n")]);
    assert_eq!(sysfs::resolve_parent("loop0p1", &orphan, &mock), None);
}

/// Missing/garbage attributes degrade per field: absent `size` → 0,
/// unparsable `rotational` → `None` (class `Unknown`), whitespace/empty
/// identity → `None`, garbage `start`/`size` → 0; an unreadable root is
/// empty, never a panic.
#[test]
fn fixture_garbage_and_missing_attrs_degrade() {
    let fx = FixtureRoot::new("garbage");

    let lun = fx.device(
        "farm/ata9/host0/target0:0:0/0:0:0:0",
        &[("vendor", "   \n"), ("model", "\n"), ("serial", "ABC123\n")],
    );
    let sda = fx.device(
        "farm/ata9/host0/target0:0:0/0:0:0:0/block/sda",
        &[("queue/rotational", "abc\n")], // no size, no removable either
    );
    fx.identity_link(&sda, &lun);
    fx.link("sda", &sda);
    let part = fx.device(
        "loose/sda1",
        &[
            ("partition", "1\n"),
            ("start", "x\n"),
            ("size", "not-a-number\n"),
        ],
    );
    fx.link("sda1", &part);

    let disks = scan(&fx.root);
    assert_eq!(disks.len(), 1);
    let disk = &disks[0];
    assert_eq!(disk.size_bytes, 0);
    assert_eq!(disk.rotational, None);
    assert_eq!(disk.disk_class, DiskClass::Unknown);
    assert!(!disk.removable);
    assert_eq!(disk.vendor, None); // whitespace-only trims to empty
    assert_eq!(disk.model, None);
    assert_eq!(disk.serial.as_deref(), Some("ABC123"));
    assert_eq!(disk.partitions.len(), 1);
    assert_eq!(disk.partitions[0].start_sector, 0);
    assert_eq!(disk.partitions[0].size_bytes, 0);
    // DF5: no uevent file → the GPT name degrades to `None`.
    assert_eq!(disk.partitions[0].partname, None);

    // Unreadable root (no sysfs — container/chroot) → empty, no panic.
    assert!(scan(Path::new("/nonexistent/block")).is_empty());
}

/// Partition ordering is deterministic: (`start_sector`, `name`) with
/// the name breaking equal starts; rotational drives keep class `Hdd`.
#[test]
fn fixture_partitions_sort_by_start_then_name() {
    let fx = FixtureRoot::new("sort");
    seed_disk(&fx, "farm/sdb", "1", &[("sdb1", "2048", "1024\n")]);
    seed_disk(
        &fx,
        "farm/sda",
        "0",
        &[
            ("sda1", "61440", "1024\n"),
            ("sda2", "2048", "1024\n"),
            ("sda3", "2048", "1024\n"),
        ],
    );
    seed_disk(
        &fx,
        "farm/nvme0n1",
        "0",
        &[
            ("nvme0n1p1", "2048", "1024\n"),
            ("nvme0n1p2", "4096", "1024\n"),
        ],
    );

    let disks = scan(&fx.root);
    let names: Vec<&str> = disks.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["nvme0n1", "sda", "sdb"]);
    // sda2/sda3 share start 2048 → name tie-break; sda1 (61440) last.
    let order: Vec<&str> = disks[1]
        .partitions
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(order, ["sda2", "sda3", "sda1"]);
    let p_order: Vec<u64> = disks[0].partitions.iter().map(|p| p.start_sector).collect();
    assert_eq!(p_order, [2048, 4096]);
    assert_eq!(disks[2].disk_class, DiskClass::Hdd); // sdb rotational=1
}
