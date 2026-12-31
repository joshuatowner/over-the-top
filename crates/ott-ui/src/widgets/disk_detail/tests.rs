//! DD4 contract tests: the pure resolvers behind the deep-dive surface
//! (hero subtitle/chip/meta, the 5-cell stat ledger, the partition-map
//! join, bar geometry and the footer source lines), pinned against the
//! E09/E10 §6 three-disk mock stories.

use eframe::egui;
use ott_core::{
    mock_partition_usage, Bus, DiskClass, DiskInventoryProvider, DiskPartition, MockDiskInventory,
    MockSmartBackend, PartitionUsage, PhysicalDisk, SmartBackend, SmartHealth, SmartSnapshot,
    SmartUnavailableReason,
};

use super::hero;
use super::inspector;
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

/// A theme-installed context for the measure-then-paint link geometry.
fn themed_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

#[test]
fn health_verdict_red_only_on_failing() {
    // The red discipline: `#c40606` fires ONLY on `SmartHealth::Failing`.
    assert_eq!(hero::health_verdict(&SmartHealth::Good).0, "GOOD");
    assert_eq!(
        hero::health_verdict(&SmartHealth::Good).1,
        crate::theme::PRIMARY
    );
    assert_eq!(hero::health_verdict(&SmartHealth::Caution).0, "CAUTION");
    assert_eq!(
        hero::health_verdict(&SmartHealth::Caution).1,
        crate::theme::INK_SUB
    );
    assert_eq!(hero::health_verdict(&SmartHealth::Failing).0, "FAILING");
    assert_eq!(
        hero::health_verdict(&SmartHealth::Failing).1,
        crate::theme::ERROR
    );
    // No SMART story: the dim N/A verdict (the sub-line says UNAVAILABLE).
    let (word, ink) =
        hero::health_verdict(&SmartHealth::Unavailable(SmartUnavailableReason::NoUdisks));
    assert_eq!(word, "N/A");
    assert_eq!(ink, crate::theme::INK_DIM);
}

/// One frame's three health KPI cells over the §6 mock fixtures.
fn cells_of(name: &str) -> [hero::HealthCell; 3] {
    let (d, s, _) = fixtures(name);
    hero::health_cells(&DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &[],
        io: &[],
    })
}

#[test]
fn health_cells_nvme_carries_the_a1_kpi_story() {
    // nvme0n1: GOOD · 0 media errors · 38 °C · 97 % left (3 % used,
    // 14,203 h) — the A1 mock's KPI band.
    let cells = cells_of("nvme0n1");
    assert_eq!(cells[0].label, "HEALTH");
    assert_eq!(cells[0].value, "GOOD");
    assert_eq!(cells[0].value_ink, crate::theme::PRIMARY);
    assert_eq!(cells[0].sub, "0 ERRORS");
    assert_eq!(cells[1].label, "TEMPERATURE");
    assert_eq!(cells[1].value, "38 °C");
    assert_eq!(cells[1].sub, "COMPOSITE · LIMIT 70 °C");
    assert_eq!(cells[2].label, "LIFETIME LEFT");
    assert_eq!(cells[2].value, "97%");
    assert_eq!(cells[2].sub, "3% USED · 14,203 H");
}

#[test]
fn health_cells_ata_degrades_the_lifetime_field() {
    // sda: the ATA story — bad-sector sum (never mislabeled errors),
    // no `Percentage Used` → a dim `—` lifetime with the POH-only sub.
    let cells = cells_of("sda");
    assert_eq!(cells[0].value, "GOOD");
    assert_eq!(cells[0].sub, "0 BAD SECTORS");
    assert_eq!(cells[1].value, "34 °C");
    assert_eq!(cells[2].value, "—");
    assert_eq!(cells[2].value_ink, crate::theme::INK_DIM);
    assert_eq!(cells[2].sub, "28,411 H");
}

#[test]
fn health_cells_unavailable_says_na_with_a_live_link() {
    // sdb: no SMART story — N/A + the honest UNAVAILABLE sub-line (the
    // `SMART ↗` link stays clickable so the reason stays inspectable).
    let cells = cells_of("sdb");
    assert_eq!(cells[0].value, "N/A");
    assert_eq!(cells[0].value_ink, crate::theme::INK_DIM);
    assert_eq!(cells[0].sub, "UNAVAILABLE");
    assert_eq!(cells[0].sub_ink, crate::theme::INK_DIM);
    assert_eq!(cells[1].value, "—");
    assert_eq!(cells[1].sub, "UDISKSD NOT RUNNING");
    assert_eq!(cells[2].value, "—");
    assert_eq!(cells[2].sub, "—");
}

#[test]
fn health_errors_degrade_per_field() {
    let (d, mut s, _) = fixtures("nvme0n1");
    assert_eq!(hero::health_errors(&s, &d), "0 ERRORS");
    s.media_errors = None;
    assert_eq!(hero::health_errors(&s, &d), "—");
    s.media_errors = Some(1);
    assert_eq!(hero::health_errors(&s, &d), "1 ERROR");
    s.media_errors = Some(1_234);
    assert_eq!(hero::health_errors(&s, &d), "1,234 ERRORS");
    // An unavailable snapshot says UNAVAILABLE (never a fake count).
    let s = SmartSnapshot::unavailable("nvme0n1", SmartUnavailableReason::NeedRoot);
    assert_eq!(hero::health_errors(&s, &d), "UNAVAILABLE");
}

#[test]
fn smart_link_layout_sits_after_the_prefix() {
    let ctx = themed_ctx();
    let layout = hero::smart_link_layout(&ctx, "0 ERRORS · ", 100.0, 69.0);
    assert!(layout.prefix_w > 0.0, "prefix measured");
    assert!(layout.link_w > 0.0, "link measured");
    // The click target hugs the glyphs right after the prefix.
    assert!(layout.rect.min.x > 100.0 + layout.prefix_w - 4.0);
    assert!(layout.rect.max.x > layout.rect.min.x, "non-degenerate");
    assert!(layout.rect.max.y > layout.rect.min.y, "non-degenerate");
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

/// DF5: the inspector's unmounted name slot speaks the best name the
/// host knows — the UDisks2 volume label, else the GPT `PARTNAME`,
/// else the tile label — and the enriched `IdType` fills the FILESYSTEM
/// story; the kernel's live mount point/fs outrank both when mounted.
#[test]
fn inspector_names_unmounted_partitions_from_the_enrichment() {
    let part =
        |name: &str, fs: Option<&str>, label: Option<&str>, partname: Option<&str>| DiskPartition {
            name: name.to_owned(),
            size_bytes: 64 * 1024 * 1024,
            start_sector: 0,
            partname: partname.map(str::to_owned),
            fs_type: fs.map(str::to_owned),
            fs_label: label.map(str::to_owned),
        };
    let d = PhysicalDisk {
        name: "sdx".to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: Bus::Unknown,
        disk_class: DiskClass::Unknown,
        size_bytes: 128 * 1024 * 1024,
        rotational: None,
        removable: false,
        partitions: vec![
            part(
                "sdx1",
                Some("msftres"),
                None,
                Some("Microsoft reserved partition"),
            ),
            part("sdx2", Some("ntfs"), Some("Games and Data"), None),
        ],
    };
    // Volume label wins the name slot; the enriched fs fills the story.
    let model = inspector::inspector_model(&d, &[], Some("sdx2"), None).expect("model");
    assert_eq!(model.fs.as_deref(), Some("ntfs"));
    assert_eq!(inspector::inspector_title(&model), "SDX2 · GAMES AND DATA");
    assert!(inspector::inspector_meta(&model).starts_with("NTFS ·"));
    // No label: the GPT `PARTNAME` speaks (uppercased, per the title
    // grammar); the MSR tile name still leads.
    let model = inspector::inspector_model(&d, &[], Some("sdx1"), None).expect("model");
    assert_eq!(
        inspector::inspector_title(&model),
        "MSR · MICROSOFT RESERVED PARTITION"
    );
    // Nothing enriched: the old redundant grammar stays honest.
    let (nvme, _, u) = fixtures("nvme0n1");
    let model = inspector::inspector_model(&nvme, &u, Some("nvme0n1p2"), None).expect("model");
    assert_eq!(inspector::inspector_title(&model), "MSR · MSR");
    // Mounted: the mount point stays verbatim and the kernel's live
    // mount fs outranks the enrichment.
    let usage = vec![PartitionUsage {
        name: "sdx2".to_owned(),
        mount: Some("/data".to_owned()),
        fs_type: Some("fuseblk".to_owned()),
        usage_pct: Some(44.0),
    }];
    let model = inspector::inspector_model(&d, &usage, Some("sdx2"), None).expect("model");
    assert_eq!(inspector::inspector_title(&model), "SDX2 · /data");
    assert_eq!(model.fs.as_deref(), Some("fuseblk"));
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
        "SOURCE: /SYS/BLOCK · /PROC/DISKSTATS — LIVE. SMART: UNAVAILABLE (NoUdisks) — OTHER FIELDS STILL LIVE"
    );
}
