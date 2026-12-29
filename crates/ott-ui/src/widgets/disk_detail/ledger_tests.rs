//! DD5 contract tests: the SMART ledger column resolvers — story
//! dispatch (NVMe health log / ATA attribute table / collapsed
//! status row), per-field degrade rows, the derivation block and
//! the live sysfs inventory, pinned against the E10 §6 three-disk mock
//! stories.

use ott_core::{
    mock_partition_usage, DiskInventoryProvider, DiskIoSample, MockDiskInventory, MockSmartBackend,
    PhysicalDisk, SmartBackend, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

use super::ledger;
use super::DiskDetailView;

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

#[test]
fn story_dispatch_follows_the_snapshot() {
    // nvme0n1: the typed NVMe health log.
    let (d, s, u) = (
        disk("nvme0n1"),
        smart("nvme0n1"),
        mock_partition_usage("nvme0n1"),
    );
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(ledger::ledger_title(&view), "NVMe SMART / HEALTH LOG");
    assert!(!ledger::is_collapsed(&view));
    // sda: the ATA attribute table (available + non-NVMe + rows).
    let (d, s, u) = (disk("sda"), smart("sda"), mock_partition_usage("sda"));
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(ledger::ledger_title(&view), "ATA SMART ATTRIBUTE TABLE");
    assert!(ledger::is_ata_table(&view));
    // sdb: the collapsed status-row story.
    let (d, s, u) = (disk("sdb"), smart("sdb"), mock_partition_usage("sdb"));
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(ledger::ledger_title(&view), "SMART");
    assert!(ledger::is_collapsed(&view));
    assert!(!ledger::is_ata_table(&view));
}

#[test]
fn available_non_nvme_without_rows_keeps_the_generic_log() {
    // An available snapshot without an attribute table (and not NVMe)
    // never renders a blank column — the generic log keeps it honest.
    let d = disk("sda");
    let mut s = smart("sda");
    s.attributes.clear();
    let u = mock_partition_usage("sda");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(ledger::ledger_title(&view), "SMART HEALTH LOG");
    assert!(!ledger::is_ata_table(&view));
}

#[test]
fn nvme_health_log_rows_carry_the_typed_log() {
    let s = smart("nvme0n1");
    let rows = ledger::health_log_rows(&s);
    assert_eq!(rows.len(), 9);
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "SMART STATUS",
            "CRITICAL WARNING",
            "PERCENTAGE USED",
            "DERIVED LIFE (100 − %USED)",
            "AVAILABLE SPARE",
            "COMPOSITE TEMP (HWMON)",
            "POWER-ON HOURS",
            "POWER CYCLES",
            "DATA WRITTEN · 41,233,344 UNITS",
        ]
    );
    let values: Vec<&str> = rows.iter().map(|r| r.value.as_str()).collect();
    assert_eq!(
        values,
        ["GOOD", "0", "3 %", "97 %", "100 %", "38 °C", "14,203 h", "612", "19.2 TiB",]
    );
    // The honest spec unit (1000 × 512 B) — shared with the stat row;
    // every §6 field is reported, so nothing dims.
    assert!(rows.iter().all(|r| !r.dim));
}

#[test]
fn health_log_degrades_per_field_never_per_view() {
    // The E10 §5 rule 1 contract: every `None` is a dim `—`, the rest
    // stays bright.
    let mut s = smart("nvme0n1");
    s.temp_c = None;
    s.power_on_hours = None;
    s.data_units_written = None;
    let rows = ledger::health_log_rows(&s);
    let temp = rows
        .iter()
        .find(|r| r.key == "COMPOSITE TEMP (HWMON)")
        .unwrap();
    assert_eq!(temp.value, "—");
    assert!(temp.dim);
    let poh = rows.iter().find(|r| r.key == "POWER-ON HOURS").unwrap();
    assert_eq!(poh.value, "—");
    assert!(poh.dim);
    // The units key drops its suffix when the count is unknown.
    let written = rows.last().unwrap();
    assert_eq!(written.key, "DATA WRITTEN");
    assert_eq!(written.value, "—");
    assert!(written.dim);
    // …while the fields that ARE reported stay bright.
    let used = rows.iter().find(|r| r.key == "PERCENTAGE USED").unwrap();
    assert_eq!(used.value, "3 %");
    assert!(!used.dim);
}

#[test]
fn ata_derivation_counts_failing_attrs_and_sums_bad_sectors() {
    let s = smart("sda");
    // The §6 ledger: all four attrs report threshold 0 → none failing.
    assert_eq!(ledger::failing_attr_count(&s), 0);
    let rows = ledger::derivation_rows(&s);
    assert_eq!(rows[0].key, "FAILING ATTRS (UDISKS)");
    assert_eq!(rows[0].value, "0");
    assert_eq!(rows[1].key, "PENDING + REALLOCATED SECTORS");
    assert_eq!(rows[1].value, "0");
    assert!(!rows[1].dim);
    // A pre-fail attr (value below a reported threshold) counts.
    let mut s = smart("sda");
    s.attributes[0].value = 5;
    s.attributes[0].threshold = 10;
    assert_eq!(ledger::failing_attr_count(&s), 1);
    // Neither sector count reported → the dim `—` degrade.
    let mut s = smart("sda");
    s.reallocated_sectors = None;
    s.pending_sectors = None;
    let rows = ledger::derivation_rows(&s);
    assert_eq!(rows[1].value, "—");
    assert!(rows[1].dim);
}

#[test]
fn sysfs_inventory_stays_live_under_smart() {
    // The r2 sdb story: sysfs inventory intact while SMART is down.
    let d = disk("sdb");
    let rows = ledger::sysfs_inventory_rows(&d);
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        ["PATH", "SIZE", "ROTATIONAL", "REMOVABLE", "MODEL (SYSFS)"]
    );
    assert_eq!(rows[0].value, "/sys/block/sdb");
    assert_eq!(rows[1].value, "500,107,862,016 B");
    assert_eq!(rows[2].value, "1");
    // DD6: the sysfs numeric grammar (the r2 `REMOVABLE 0` row).
    assert_eq!(rows[3].value, "0");
    assert_eq!(rows[4].value, "WDC WD5000LPVX");
    assert!(rows.iter().all(|r| !r.dim));
}

#[test]
fn reason_hints_cover_the_full_variant_set() {
    // DF3: the default build's `NoClient` hint names the build itself
    // (the DF2 honesty gap — true even where `udisksd` runs); the r2
    // pins the NoUdisks daemon-story wording verbatim.
    assert_eq!(
        ledger::reason_hint(SmartUnavailableReason::NoClient),
        "optional UDisks client not compiled in"
    );
    assert_eq!(
        ledger::reason_hint(SmartUnavailableReason::NoUdisks),
        "UDisks2 D-Bus not present"
    );
    for reason in [
        SmartUnavailableReason::NeedRoot,
        SmartUnavailableReason::NoSmartSupport,
        SmartUnavailableReason::BusUnsupported,
        SmartUnavailableReason::DriveAsleep,
        SmartUnavailableReason::Timeout,
    ] {
        assert!(!ledger::reason_hint(reason).is_empty());
    }
}

#[test]
fn row_cys_hangs_off_a_fixed_anchor_at_constant_pitch() {
    // DD6 regression: ledger rows hang off their section anchor at a
    // constant r2 pitch — the old `last_rule + i * PITCH` accumulation
    // stretched the pitch quadratically (sda rendered 78/116/154px rows)
    // and pushed the table/inventory tails off the column into the footer.
    let cys = ledger::row_cys(100.0, 25.0, 38.0, 4);
    assert_eq!(cys, vec![125.0, 163.0, 201.0, 239.0]);
    for pair in cys.windows(2) {
        assert!((pair[1] - pair[0] - 38.0).abs() < 1e-3);
    }
    // Empty stories stay empty (never a spurious baseline).
    assert!(ledger::row_cys(0.0, 24.0, 32.0, 0).is_empty());
}

#[test]
fn collapsed_view_carries_the_r2_reason_word() {
    // The box paints `reason_word(reason)` beside the REASON label —
    // the DD4 hero grammar's camelCase word, verbatim.
    let s = smart("sdb");
    let word = match s.status {
        SmartHealth::Unavailable(reason) => super::reason_word(reason),
        _ => panic!("sdb must be Unavailable"),
    };
    assert_eq!(word, "NoUdisks");
}

#[test]
fn collapsed_status_line_is_one_calm_honest_row() {
    // DF3 §3.2a: the r2's hollow-LED box + install hint is replaced by
    // one `SMART UNAVAILABLE · <word> · <why>` row — truthful about
    // *which* gap (build vs daemon vs drive), never an install plea.
    let (d, u) = (disk("sdb"), mock_partition_usage("sdb"));
    let s = smart("sdb");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(
        super::ledger_collapsed::status_line(&view),
        "SMART UNAVAILABLE · NoUdisks · UDisks2 D-Bus not present"
    );
    // The default build's own answer names the build, not the daemon.
    let s = SmartSnapshot::unavailable("sdb", SmartUnavailableReason::NoClient);
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(
        super::ledger_collapsed::status_line(&view),
        "SMART UNAVAILABLE · NoClient · optional UDisks client not compiled in"
    );
}

#[test]
fn io_summary_line_reads_the_newest_rates_or_degrades() {
    // DF3 §3.2c: the 60 s ring's newest rates in the I/O band grammar;
    // an empty ring degrades to no row at all (never a blank).
    assert_eq!(super::ledger_collapsed::io_summary_line(&[]), None);
    let io = vec![DiskIoSample {
        ts_s: 1,
        read_bps: 96e6,
        write_bps: 24e6,
        read_iops: 0.0,
        write_iops: 0.0,
        busy_pct: 0.0,
    }];
    assert_eq!(
        super::ledger_collapsed::io_summary_line(&io).as_deref(),
        Some("LIVE I/O · READ 96 MB/s · WRITE 24 MB/s")
    );
}

#[test]
fn subview_summary_restates_the_health_story() {
    // DD4 top-bar summary: `<VERDICT> · <TEMP> · <LIFETIME>` — the nvme
    // story reads `GOOD · 38 °C · 97%` (the §6 mock's typed log).
    let (d, s, u) = (
        disk("nvme0n1"),
        smart("nvme0n1"),
        mock_partition_usage("nvme0n1"),
    );
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert_eq!(
        super::smart_view::subview_summary(&view),
        "GOOD · 38 °C · 97%"
    );
    // Per-field degrade: a missing temp + lifetime read as `—`, never
    // fabricated (E10 §5 rule 1).
    let mut s = smart("sda");
    s.temp_c = None;
    s.percentage_used = None;
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    assert!(super::smart_view::subview_summary(&view).ends_with("· — · —"));
}

#[test]
fn content_height_covers_every_stories_painted_bottom() {
    // The three stories each anchor a positive scroll extent (the sub-view
    // never clips): the collapsed story keeps the natural inventory rhythm
    // (no stretch slack), and the ATA story's extent grows with its table
    // rows at the r2's fixed pitch.
    let height = |name: &str| {
        let (d, s, u) = (disk(name), smart(name), mock_partition_usage(name));
        let view = DiskDetailView {
            disk: &d,
            smart: &s,
            usage: &u,
            io: &[],
        };
        ledger::content_height(&view)
    };
    let (nvme, sda, sdb) = (height("nvme0n1"), height("sda"), height("sdb"));
    assert!(nvme > 0.0 && sda > 0.0 && sdb > 0.0);
    // The collapsed natural bottom: header rule + inventory block (the
    // `inventory_natural` reference the painter's stretch keys off).
    let natural = super::ledger_collapsed::inventory_natural(5, false);
    assert!((sdb - (ledger::HEADER_RULE_Y + natural + 24.0)).abs() < 1e-6);
    // Six more attribute rows grow the ATA extent by six row pitches
    // (the ledger's 38 px rhythm — the sub-view never clips a taller table).
    let (d, u) = (disk("sda"), mock_partition_usage("sda"));
    let mut s = smart("sda");
    let proto = s.attributes[0].clone();
    for _ in 0..6 {
        s.attributes.push(proto.clone());
    }
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let taller = ledger::content_height(&view);
    assert!((taller - sda - 6.0 * 38.0).abs() < 1e-6);
}

/// QW8b/N8: the collapsed column's inventory pitch absorbs the column's
/// slack (capped at twice the natural rhythm) so the sysfs ledger fills
/// the column down to its bottom instead of stranding a dead charcoal
/// band under `MODEL (SYSFS)`; exact fit, overflow and empty rows keep
/// the natural rhythm.
#[test]
fn inv_pitch_stretches_within_the_cap() {
    use super::ledger_collapsed::{inv_pitch, INV_PITCH, INV_PITCH_MAX};
    // The 5-row natural block bottom below the header rule.
    let natural = 264.0;
    // 160px slack over 5 rows → +32, clamped at the 2× ceiling.
    assert!((inv_pitch(natural, natural + 160.0, 5) - INV_PITCH_MAX).abs() < 1e-6);
    // 20px slack over 5 rows → +4 under the ceiling.
    assert!((inv_pitch(natural, natural + 20.0, 5) - (INV_PITCH + 4.0)).abs() < 1e-6);
    // Exact fit, overflow and no rows: natural rhythm.
    assert!((inv_pitch(natural, natural, 5) - INV_PITCH).abs() < 1e-6);
    assert!((inv_pitch(natural, natural - 40.0, 5) - INV_PITCH).abs() < 1e-6);
    assert!((inv_pitch(natural, natural + 160.0, 0) - INV_PITCH).abs() < 1e-6);
}
