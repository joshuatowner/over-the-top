//! DD4 contract tests: the pure resolvers behind the deep-dive surface
//! (hero subtitle/chip/meta, the 5-cell stat ledger, the partition-map
//! join, bar geometry and the footer source lines), pinned against the
//! E09/E10 §6 three-disk mock stories.

use ott_core::{
    mock_partition_usage, Bus, DiskClass, DiskInventoryProvider, MockDiskInventory,
    MockSmartBackend, PartitionUsage, PhysicalDisk, SmartBackend, SmartHealth, SmartSnapshot,
    SmartUnavailableReason,
};

use super::hero;
use super::partitions;
use super::stats;
use super::{shell_title, source_line, DiskDetailView};

/// The DD1 mock disk by name.
fn disk(name: &str) -> PhysicalDisk {
    MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == name)
        .expect("mock disk")
}

/// The DD3 mock SMART snapshot by name.
fn smart(name: &str) -> SmartSnapshot {
    MockSmartBackend::standard()
        .smart_for(name)
        .expect("mock smart snapshot")
}

/// One frame's view over the §6 mock fixtures.
fn fixtures(name: &str) -> (PhysicalDisk, SmartSnapshot, Vec<PartitionUsage>) {
    (disk(name), smart(name), mock_partition_usage(name))
}

#[test]
fn shell_title_matches_r2_grammar() {
    assert_eq!(shell_title("nvme0n1"), "STORAGE · DISK DEEP-DIVE · NVME0N1");
}

#[test]
fn hero_subtitle_carries_identity_bus_class_size() {
    let (nvme, _, _) = fixtures("nvme0n1");
    assert_eq!(
        hero::hero_subtitle(&nvme),
        "SAMSUNG MZVLB2T0HALB · NVMe · NVMe-SSD · 1.82 TiB (2,000,398,934,016 B)"
    );
    let (sdb, _, _) = fixtures("sdb");
    assert_eq!(
        hero::hero_subtitle(&sdb),
        "WDC WD5000LPVX · SATA · HDD (rotational) · 465.8 GiB (500,107,862,016 B)"
    );
}

#[test]
fn hero_subtitle_degrades_per_field() {
    let mut bare = disk("sda");
    bare.model = None;
    bare.size_bytes = 0;
    // Model drops out; the derived words stay honest.
    assert_eq!(hero::hero_subtitle(&bare), "SATA · SSD · 0.00 B (0 B)");
    // An identity-less disk renders its UNKNOWN bus/class — never a
    // blank or a guess.
    let empty = PhysicalDisk {
        name: "vdx".to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: Bus::Unknown,
        disk_class: DiskClass::Unknown,
        size_bytes: 0,
        rotational: None,
        removable: false,
        partitions: vec![],
    };
    assert_eq!(
        hero::hero_subtitle(&empty),
        "UNKNOWN · UNKNOWN · 0.00 B (0 B)"
    );
}

#[test]
fn hero_chip_treatments_are_status_first() {
    let good = hero::hero_chip(&SmartHealth::Good);
    assert_eq!(good.0, "GOOD");
    assert_eq!(good.1.frame, crate::theme::PRIMARY);
    assert_eq!(good.1.led, Some(crate::theme::PRIMARY));
    let caution = hero::hero_chip(&SmartHealth::Caution);
    assert_eq!(caution.0, "CAUTION");
    assert_eq!(caution.1.frame, crate::theme::INK_SUB);
    assert_eq!(caution.1.led, Some(crate::theme::INK_SUB));
    // Failing: the red frame + red LED with white ink (E10 §2).
    let failing = hero::hero_chip(&SmartHealth::Failing);
    assert_eq!(failing.0, "FAILING");
    assert_eq!(failing.1.frame, crate::theme::ERROR);
    assert_eq!(failing.1.led, Some(crate::theme::ERROR));
    assert_eq!(failing.1.ink, crate::theme::PRIMARY);
    // Unavailable: the dim hollow-LED chip — never an empty hole.
    let unavailable = hero::hero_chip(&SmartHealth::Unavailable(SmartUnavailableReason::NoUdisks));
    assert_eq!(unavailable.0, "UNAVAILABLE");
    assert_eq!(unavailable.1.led, None);
}

#[test]
fn hero_meta_priority_space_crit_reason_source() {
    // sda: the ≥90% partition story wins the right-meta slot (red).
    let (d, s, u) = fixtures("sda");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let (meta, ink) = hero::hero_meta(&view);
    assert_eq!(meta, "SPACE CRIT · SDA2 91% (≥90%)");
    assert_eq!(ink, crate::theme::ERROR);
    // nvme0n1: no critical partition + live SMART → source line.
    let (d, s, u) = fixtures("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let (meta, ink) = hero::hero_meta(&view);
    assert_eq!(meta, "SMART VIA UDISKS2 · CACHED ≥60 S");
    assert_eq!(ink, crate::theme::INK_DIM);
    // sdb: no SMART story → the honest §3.1 status line (DF3: never
    // `REASON: … — SEE SMART PANEL`, never a blame-the-daemon plea).
    let (d, s, u) = fixtures("sdb");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let (meta, ink) = hero::hero_meta(&view);
    assert_eq!(meta, "SMART: UDISKSD NOT RUNNING — START UDISKS2");
    assert_eq!(ink, crate::theme::INK_DIM);
}

#[test]
fn worst_critical_usage_takes_the_worst() {
    let (d, s, mut u) = fixtures("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(hero::worst_critical_usage(&view), None);
    // p2 joins the disk geometry and crosses the threshold → the story.
    u.push(PartitionUsage {
        name: "nvme0n1p2".to_owned(),
        mount: None,
        fs_type: None,
        usage_pct: Some(95.0),
    });
    // DF1 regression pin: a row no partition of *this* disk claims (the
    // host-global join carries other disks' rows) never fires the hero.
    u.push(PartitionUsage {
        name: "nvme0n1p9".to_owned(),
        mount: None,
        fs_type: None,
        usage_pct: Some(99.0),
    });
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(hero::worst_critical_usage(&view), Some(("nvme0n1p2", 95.0)));
}

#[test]
fn stat_cells_nvme_health_temp_power() {
    let (d, s, _) = fixtures("nvme0n1");
    let cells = stats::stat_cells(&s, &d);
    assert_eq!(cells[0].label, "NVMe LIFE");
    assert_eq!(cells[0].value, "97%");
    assert!(!cells[0].dim);
    assert_eq!(cells[0].source, "(100 − %USED)");
    assert_eq!(cells[0].note, "SMART/HEALTH LOG · UDISKS2");
    assert_eq!(cells[1].value, "38°C");
    assert_eq!(cells[1].source, "(HWMON)");
    assert_eq!(cells[1].note, "NVMe COMPOSITE · TEMP1_INPUT");
    assert_eq!(cells[2].value, "14,203 h");
    assert_eq!(cells[2].source, "612 CYCLES");
    assert_eq!(cells[2].note, "SLOW FIELD · 60 S POLL");
}

#[test]
fn stat_cells_nvme_written_spare() {
    let (d, s, _) = fixtures("nvme0n1");
    let cells = stats::stat_cells(&s, &d);
    // The honest NVMe-spec unit (1000 × 512 B), not the r2's artifact.
    assert_eq!(cells[3].label, "DATA WRITTEN");
    assert_eq!(cells[3].value, "19.2 TiB");
    assert_eq!(cells[3].source, "41,233,344 × 512 kB");
    assert_eq!(cells[4].label, "AVAILABLE SPARE");
    assert_eq!(cells[4].value, "100%");
    assert_eq!(cells[4].source, "MEDIA ERRORS 0");
    assert_eq!(cells[4].note, "≥ THRESHOLD · NO CAUTION");
}

#[test]
fn stat_cells_ata_wear_temp_power() {
    let (d, s, _) = fixtures("sda");
    let cells = stats::stat_cells(&s, &d);
    assert_eq!(cells[0].label, "WEAR ATTR");
    assert_eq!(cells[0].value, "96%");
    assert_eq!(cells[0].source, "(VENDOR NORMALIZED)");
    assert_eq!(cells[0].note, "SMART ATTR · UDISKS2");
    assert_eq!(cells[1].value, "34°C");
    assert_eq!(cells[1].source, "(SMART · ATA)");
    assert_eq!(cells[1].note, "ATTR 0xC2 RAW 34");
    assert_eq!(cells[2].value, "28,411 h");
    assert_eq!(cells[2].source, "3,942 CYCLES");
}

#[test]
fn stat_cells_ata_bad_sectors_source() {
    let (d, s, _) = fixtures("sda");
    let cells = stats::stat_cells(&s, &d);
    assert_eq!(cells[3].label, "BAD SECTORS");
    assert_eq!(cells[3].value, "0");
    assert_eq!(cells[3].source, "REALLOC 0 · PENDING 0");
    assert_eq!(cells[3].note, "UDISKS NUMBADSECTORS");
    assert_eq!(cells[4].label, "SMART SOURCE");
    assert_eq!(cells[4].value, "UDisks2");
    assert_eq!(cells[4].source, "CACHED ≥ 60 S");
}

#[test]
fn stat_cells_hdd_degrades_per_field() {
    let (d, s, _) = fixtures("sdb");
    let cells = stats::stat_cells(&s, &d);
    // Every SMART-derived cell degrades to a dim `—` …
    assert_eq!(cells[0].label, "HEALTH");
    assert_eq!(cells[0].value, "—");
    assert!(cells[0].dim);
    assert_eq!(cells[0].source, "(NO % ON HDD)");
    assert_eq!(cells[0].note, "ATA HDD: NO TRUSTWORTHY %");
    assert_eq!(cells[1].value, "—");
    // DF3: the degrade note names the real gap (the mock's daemon
    // story), never a blanket misleading claim.
    assert_eq!(cells[1].source, "(UDISKSD NOT RUNNING)");
    assert_eq!(cells[1].note, "SYSFS EXPOSES NO TEMP");
    assert_eq!(cells[2].value, "—");
    assert!(cells[2].dim);
    assert_eq!(cells[3].label, "BAD SECTORS");
    assert_eq!(cells[3].value, "—");
}

#[test]
fn stat_cells_hdd_keeps_sysfs_cell_live() {
    let (d, s, _) = fixtures("sdb");
    let cells = stats::stat_cells(&s, &d);
    // … while the sysfs-proven rotational cell stays bright (per-field
    // degrade, never per-view — E10 §5 rule 1).
    assert_eq!(cells[4].label, "ROTATIONAL");
    assert_eq!(cells[4].value, "YES");
    assert!(!cells[4].dim);
    assert_eq!(cells[4].source, "(SYSFS · QUEUE)");
    assert_eq!(cells[4].note, "HDD CLASS CONFIRMED");
}

#[test]
fn stat_cells_unavailable_ssd_degrades_honestly() {
    let d = disk("sda");
    let s = SmartSnapshot::unavailable("sda", SmartUnavailableReason::NoUdisks);
    let cells = stats::stat_cells(&s, &d);
    // A non-HDD disk without a % source says so — not "NO % ON HDD".
    assert_eq!(cells[0].value, "—");
    assert_eq!(cells[0].source, "(NO % SOURCE)");
    assert_eq!(cells[0].note, "UDISKSD NOT RUNNING");
    assert_eq!(cells[4].label, "SMART SOURCE");
    assert_eq!(cells[4].value, "—");
    assert!(cells[4].dim);
}

#[test]
fn stat_cells_degrade_notes_carry_the_honest_reason() {
    // DF3 §3.1: the default build's degraded cells name *this build's*
    // missing client — the wording stays true on a host where
    // `udisksd` runs (the DF2 honesty gap, host-verified).
    let d = disk("sda");
    let s = SmartSnapshot::unavailable("sda", SmartUnavailableReason::NoClient);
    let cells = stats::stat_cells(&s, &d);
    assert_eq!(cells[0].note, "NO SMART CLIENT IN BUILD");
    assert_eq!(cells[1].source, "(NO SMART CLIENT IN BUILD)");
    assert_eq!(cells[1].note, "NO SMART CLIENT IN BUILD");
    assert_eq!(cells[3].source, "(NO SMART CLIENT IN BUILD)");
    assert_eq!(cells[4].source, "(NO SMART CLIENT IN BUILD)");
}

#[test]
fn short_name_follows_the_r2_grammar() {
    let nvme = disk("nvme0n1");
    let p1 = &nvme.partitions[0];
    assert_eq!(partitions::short_name(&nvme, p1), "p1");
    let sda = disk("sda");
    assert_eq!(partitions::short_name(&sda, &sda.partitions[0]), "sda1");
    let sdb = disk("sdb");
    assert_eq!(partitions::short_name(&sdb, &sdb.partitions[0]), "sdb1");
}

#[test]
fn partition_rows_nvme_join() {
    let (d, _, u) = fixtures("nvme0n1");
    let rows = partitions::partition_rows(&d, &u);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].short, "p1");
    assert_eq!(rows[0].mount, "/boot/efi");
    assert_eq!(rows[0].meta, "512.0 MiB · vfat");
    assert_eq!(rows[0].usage_pct, Some(34.0));
    assert!(!rows[0].critical);
    // p2: unmounted msftres — empty track, dim `—`, never a guess.
    assert_eq!(rows[1].mount, "—");
    assert_eq!(rows[1].meta, "16.0 MiB · msftres");
    assert_eq!(rows[1].usage_pct, None);
    assert!(!rows[1].critical);
    assert_eq!(rows[2].usage_pct, Some(62.0));
}

#[test]
fn partition_rows_sda_critical_story() {
    let (d, _, u) = fixtures("sda");
    let rows = partitions::partition_rows(&d, &u);
    // sda2: the §6 red-usage story (91 % ≥ 90 → `#c40606`).
    assert!(rows[1].critical);
    assert_eq!(rows[1].usage_pct, Some(91.0));
    assert_eq!(partitions::row_ink(&rows[1]), crate::theme::ERROR);
    assert_eq!(partitions::row_ink(&rows[0]), crate::theme::PRIMARY);
}

#[test]
fn partition_rows_degrade_without_usage() {
    let d = disk("sdb");
    let rows = partitions::partition_rows(&d, &[]);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].mount, "—");
    assert_eq!(rows[0].meta, "465.8 GiB · —");
    assert_eq!(rows[0].usage_pct, None);
    assert!(!rows[0].critical);
}

#[test]
fn bar_fill_width_is_linear_and_clamped() {
    assert_eq!(partitions::bar_fill_width(0.0, 116.0), 0.0);
    assert_eq!(partitions::bar_fill_width(50.0, 116.0), 58.0);
    assert_eq!(partitions::bar_fill_width(100.0, 116.0), 116.0);
    assert_eq!(partitions::bar_fill_width(150.0, 116.0), 116.0);
    assert_eq!(partitions::bar_fill_width(-10.0, 116.0), 0.0);
}

#[test]
fn source_lines_carry_per_drive_provenance() {
    let (d, s, u) = fixtures("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert!(source_line(&view).contains("NVMe HWMON (TEMP1_INPUT)"));
    let (d, s, u) = fixtures("sda");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert!(source_line(&view).contains("UDISKS2 DRIVE.ATA"));
    let (d, s, u) = fixtures("sdb");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(
        source_line(&view),
        "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS — LIVE. SMART: UNAVAILABLE (NoUdisks) · DEGRADES PER-FIELD, NEVER PER-VIEW"
    );
}
