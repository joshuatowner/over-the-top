//! DD5 trigger-resolution contract tests (split out of `tests.rs` for the
//! line budget): the dashboard click → deep-dive mapping. The widget-side
//! triggers (row/blob clicks + the pointing-hand cursor) are pinned in
//! `widgets::disk` / `widgets::disk_blobs`; this module pins the app-side
//! label → parent-disk resolution that decides *which* disk the click
//! opens.

/// DD5: the deep-dive trigger resolves a clicked partition label onto its
/// parent physical disk — `sdb2` → `sdb`, `nvme0n1p2` → `nvme0n1`, a
/// whole-disk row maps to itself, the longest inventory name wins, and
/// labels no inventory disk claims (tmpfs, `sr0`, the `nvme0n10`
/// namespace trap) open nothing.
#[test]
fn parent_disk_resolution_claims_partitions_only() {
    use super::overlays::parent_disk_for;

    let disk = |name: &str| ott_core::PhysicalDisk {
        name: name.to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: ott_core::Bus::Sata,
        disk_class: ott_core::DiskClass::Unknown,
        size_bytes: 0,
        rotational: None,
        removable: false,
        partitions: vec![],
    };
    let inventory = vec![disk("nvme0n1"), disk("sda"), disk("sdb")];

    assert_eq!(parent_disk_for("sdb2", &inventory).as_deref(), Some("sdb"));
    assert_eq!(
        parent_disk_for("nvme0n1p2", &inventory).as_deref(),
        Some("nvme0n1")
    );
    // A whole-disk row maps to itself.
    assert_eq!(parent_disk_for("sda", &inventory).as_deref(), Some("sda"));
    // Labels no inventory disk claims open nothing.
    assert_eq!(parent_disk_for("tmpfs", &inventory), None);
    assert_eq!(parent_disk_for("sr0", &inventory), None);
    assert_eq!(parent_disk_for("loop0", &inventory), None);
    // The namespace trap: `nvme0n10` is a different disk, never a
    // partition of `nvme0n1` (the digit rule needs a letter-ending base).
    assert_eq!(parent_disk_for("nvme0n10", &inventory), None);
    // The longest name wins when two disks could claim a label.
    let nested = vec![disk("nvme0"), disk("nvme0n1")];
    assert_eq!(
        parent_disk_for("nvme0n1p1", &nested).as_deref(),
        Some("nvme0n1")
    );
}
