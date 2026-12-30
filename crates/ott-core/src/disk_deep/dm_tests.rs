//! DF4 pure-contract tests: the dm/uuid target tag, the panel-label →
//! dm device join, the transitive slave walk and the backing-parent
//! strip — run on every OS (the `/sys/block`-shaped fixture tree lives
//! in `dm_fixture_tests`, unix-only, mirroring the `sysfs`/`sysfs_tests`
//! split).

use super::dm::{backing_parent, dm_device_of_label, dm_uuid_kind, walk_to_physical, VirtualKind};

/// DF4: the dm/uuid target tag — `CRYPT-`/`LUKS2-` read encrypted,
/// `LVM2-` reads LVM (case-insensitive); unknown prefixes and empty
/// input degrade to `None` (never a guessed tag). The chip words match
/// the research's `LUKS · dm-2 → nvme0n1p3` grammar.
#[test]
fn dm_uuid_kind_tags_crypt_luks_and_lvm() {
    assert_eq!(dm_uuid_kind("CRYPT-1a2b3c"), Some(VirtualKind::Encrypted));
    assert_eq!(dm_uuid_kind("LUKS2-1a2b3c"), Some(VirtualKind::Encrypted));
    assert_eq!(dm_uuid_kind("LVM2-aBcDeF"), Some(VirtualKind::Lvm));
    assert_eq!(dm_uuid_kind("crypt-lower"), Some(VirtualKind::Encrypted));
    assert_eq!(dm_uuid_kind("  LVM2-trimmed  "), Some(VirtualKind::Lvm));
    assert_eq!(dm_uuid_kind("MULTI-3600508b400000000"), None);
    assert_eq!(dm_uuid_kind(""), None);
    assert_eq!(dm_uuid_kind("garbage"), None);
    assert_eq!(VirtualKind::Encrypted.label(), "LUKS");
    assert_eq!(VirtualKind::Lvm.label(), "LVM");
}

/// DF4: panel label → dm device — `dm-<digits>` names its own device;
/// `mapper/<name>` joins the dm/name table; anything else is not a
/// virtual row (the caller's name-suffix path owns those).
#[test]
fn dm_device_of_label_joins_the_dm_and_mapper_forms() {
    let named = vec![
        ("dm-0".to_owned(), "MU_Holocron".to_owned()),
        ("dm-2".to_owned(), "vg-root".to_owned()),
    ];
    assert_eq!(dm_device_of_label("dm-0", &named).as_deref(), Some("dm-0"));
    assert_eq!(
        dm_device_of_label("dm-12", &named).as_deref(),
        Some("dm-12")
    );
    assert_eq!(
        dm_device_of_label("mapper/vg-root", &named).as_deref(),
        Some("dm-2")
    );
    assert_eq!(
        dm_device_of_label("mapper/MU_Holocron", &named).as_deref(),
        Some("dm-0")
    );
    assert_eq!(dm_device_of_label("mapper/ghost", &named), None);
    assert_eq!(dm_device_of_label("mapper/", &named), None);
    assert_eq!(dm_device_of_label("dm-", &named), None);
    assert_eq!(dm_device_of_label("dm-x", &named), None);
    assert_eq!(dm_device_of_label("sda1", &named), None);
    assert_eq!(dm_device_of_label("tmpfs", &named), None);
}

/// DF4: the transitive walk — LVM-on-LUKS stacks two dm layers; the BFS
/// descends until an allow-listed physical device answers.
#[test]
fn walk_to_physical_descends_dm_stacks_to_the_backing_device() {
    let stack = [
        ("dm-2", vec!["dm-1".to_string()]),
        ("dm-1", vec!["nvme0n1p3".to_string()]),
    ];
    let slaves = |dev: &str| {
        stack
            .iter()
            .find(|(name, _)| *name == dev)
            .map(|(_, list)| list.clone())
            .unwrap_or_default()
    };
    assert_eq!(
        walk_to_physical("dm-2", slaves).as_deref(),
        Some("nvme0n1p3")
    );
    // The deeper layer resolves on its own too.
    assert_eq!(
        walk_to_physical("dm-1", slaves).as_deref(),
        Some("nvme0n1p3")
    );
}

/// DF4: whole-disk slaves (LVM PV on a whole disk) resolve to the disk
/// itself; several slaves (mdraid) take the first allow-listed one.
#[test]
fn walk_to_physical_takes_the_first_allow_listed_slave() {
    let one = |dev: &str| {
        if dev == "dm-0" {
            vec!["sdb".to_string()]
        } else {
            vec![]
        }
    };
    assert_eq!(walk_to_physical("dm-0", one).as_deref(), Some("sdb"));
    let many = |dev: &str| {
        if dev == "dm-3" {
            vec!["sdb".to_string(), "sda".to_string()]
        } else {
            vec![]
        }
    };
    assert_eq!(walk_to_physical("dm-3", many).as_deref(), Some("sdb"));
}

/// DF4: cycles never loop (the visited set bounds them) and stacks over
/// the hop budget give up honestly — a 5-layer stack resolves, an
/// 8-layer stack exceeds the budget.
#[test]
fn walk_to_physical_gives_up_on_cycles_and_over_deep_stacks() {
    let cyc = |dev: &str| match dev {
        "dm-a" => vec!["dm-b".to_string()],
        "dm-b" => vec!["dm-a".to_string()],
        _ => vec![],
    };
    assert_eq!(walk_to_physical("dm-a", cyc), None);
    let self_cyc = |dev: &str| {
        if dev == "dm-5" {
            vec!["dm-5".to_string()]
        } else {
            vec![]
        }
    };
    assert_eq!(walk_to_physical("dm-5", self_cyc), None);
    // `chain(depth)`: dm-0 → dm-1 → … → dm-(depth-1) → sda1.
    let chain = |depth: usize| {
        move |dev: &str| -> Vec<String> {
            let n: usize = dev.trim_start_matches("dm-").parse().unwrap_or(usize::MAX);
            let next = n.saturating_add(1);
            if next < depth {
                vec![format!("dm-{next}")]
            } else if next == depth {
                vec!["sda1".to_string()]
            } else {
                vec![]
            }
        }
    };
    assert_eq!(walk_to_physical("dm-0", chain(5)).as_deref(), Some("sda1"));
    assert_eq!(walk_to_physical("dm-0", chain(8)), None);
}

/// DF4: backing device → (disk, partition): partitions strip to their
/// family-aware parent, whole disks are their own parent, and
/// non-allow-listed devices never resolve.
#[test]
fn backing_parent_strips_partitions_and_keeps_whole_disks() {
    assert_eq!(
        backing_parent("nvme0n1p3"),
        Some(("nvme0n1".to_owned(), Some("nvme0n1p3".to_owned())))
    );
    assert_eq!(
        backing_parent("sda12"),
        Some(("sda".to_owned(), Some("sda12".to_owned())))
    );
    assert_eq!(backing_parent("sdb"), Some(("sdb".to_owned(), None)));
    assert_eq!(backing_parent("dm-0"), None);
    assert_eq!(backing_parent("loop0p1"), None);
    assert_eq!(backing_parent(""), None);
}
