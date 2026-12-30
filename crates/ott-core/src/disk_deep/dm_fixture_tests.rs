//! DF4 fixture-tree tests: real `std::fs` reads against a hand-authored
//! `/sys/block`-shaped tree (dm device dirs with `dm/name` + `dm/uuid`
//! attributes plus `slaves/` symlink farms) exercising the
//! root-parameterized resolution end to end — unix-only, mirroring the
//! `sysfs` / `sysfs_tests` split (symlink creation needs unix).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::dm::{resolve_backing, VirtualKind};
use super::{Bus, DiskClass, DiskPartition, PhysicalDisk};

/// Unique temp fixture root (parallel-safe: pid + counter), removed on
/// drop — mirroring `sysfs_tests`' `FixtureRoot`.
struct FixtureRoot(PathBuf);

impl FixtureRoot {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "ott_diskdeep_dm_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create fixture root");
        Self(path)
    }

    /// One dm device directory: `dm/name` + `dm/uuid` + a `slaves/` farm
    /// of symlinks named after the slave devices (the kernel's layout —
    /// only the entry names matter to the walk).
    fn dm_device(&self, name: &str, mapper: &str, uuid: &str, slaves: &[&str]) {
        let dir = self.0.join(name);
        fs::create_dir_all(dir.join("dm")).expect("create dm dir");
        fs::write(dir.join("dm").join("name"), format!("{mapper}\n")).expect("write dm name");
        fs::write(dir.join("dm").join("uuid"), format!("{uuid}\n")).expect("write dm uuid");
        let farm = dir.join("slaves");
        fs::create_dir_all(&farm).expect("create slaves farm");
        for slave in slaves {
            std::os::unix::fs::symlink(Path::new("..").join("..").join(slave), farm.join(slave))
                .expect("link slave");
        }
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One inventory row: the named disk claiming `partition` (the
/// resolver's inventory-guarantee join).
fn inventory_row(disk: &str, partition: &str) -> Vec<PhysicalDisk> {
    vec![PhysicalDisk {
        name: disk.to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: Bus::Sata,
        disk_class: DiskClass::Ssd,
        size_bytes: 0,
        rotational: Some(false),
        removable: false,
        partitions: vec![DiskPartition {
            name: partition.to_owned(),
            size_bytes: 0,
            start_sector: 0,
            partname: None,
            fs_type: None,
            fs_label: None,
        }],
    }]
}

/// DF4: the LVM-on-LUKS stack — `dm-2` (LVM2) → `dm-1` (CRYPT) →
/// `nvme0n1p3`: the click resolves to the physical disk with the
/// partition pre-selected and the LVM tag from the clicked device's own
/// uuid.
#[test]
fn resolve_backing_resolves_an_lvm_on_luks_stack() {
    let fx = FixtureRoot::new("stack");
    fx.dm_device("dm-1", "crypt-data", "CRYPT-1234-abcd", &["nvme0n1p3"]);
    fx.dm_device("dm-2", "vg-root", "LVM2-ffff-1111", &["dm-1"]);
    let inventory = inventory_row("nvme0n1", "nvme0n1p3");
    let backing = resolve_backing(&fx.0, "dm-2", &inventory).expect("resolves");
    assert_eq!(backing.disk, "nvme0n1");
    assert_eq!(backing.partition.as_deref(), Some("nvme0n1p3"));
    assert_eq!(backing.kind, Some(VirtualKind::Lvm));
}

/// DF4: a `mapper/<name>` panel label joins through the dm/name table —
/// the host-verified BitLocker-crypt shape (`dm-0` = `MU_Holocron`,
/// `CRYPT-` uuid, one `sd*` slave).
#[test]
fn resolve_backing_joins_a_mapper_label_to_its_dm_device() {
    let fx = FixtureRoot::new("mapper");
    fx.dm_device("dm-0", "MU_Holocron", "CRYPT-BITLK-MU_Holocron", &["sdd1"]);
    let inventory = inventory_row("sdd", "sdd1");
    let backing = resolve_backing(&fx.0, "mapper/MU_Holocron", &inventory).expect("resolves");
    assert_eq!(backing.disk, "sdd");
    assert_eq!(backing.partition.as_deref(), Some("sdd1"));
    assert_eq!(backing.kind, Some(VirtualKind::Encrypted));
}

/// DF4: the resolver never guesses — slaves gone, an unknown mapper, a
/// non-virtual label or an inventory that does not hold the backing
/// disk all resolve to `None` (the click opens nothing).
#[test]
fn resolve_backing_never_guesses() {
    let fx = FixtureRoot::new("dead");
    fx.dm_device("dm-9", "gone", "CRYPT-xxxx", &[]);
    let inventory = inventory_row("sdd", "sdd1");
    // Unresolvable stack (no slaves) + unknown mapper + non-virtual label.
    assert_eq!(resolve_backing(&fx.0, "dm-9", &inventory), None);
    assert_eq!(resolve_backing(&fx.0, "mapper/ghost", &inventory), None);
    assert_eq!(resolve_backing(&fx.0, "sda1", &inventory), None);
    // Resolvable, but the inventory does not hold the backing disk.
    fx.dm_device("dm-1", "crypt-data", "CRYPT-1234", &["sdd1"]);
    assert_eq!(resolve_backing(&fx.0, "dm-1", &[]), None);
    assert_eq!(
        resolve_backing(&fx.0, "dm-1", &inventory_row("sde", "sde1")),
        None
    );
    // The same stack with the right inventory resolves.
    assert!(resolve_backing(&fx.0, "dm-1", &inventory).is_some());
}
