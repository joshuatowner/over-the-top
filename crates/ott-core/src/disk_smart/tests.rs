//! DD3 unit tests: the status-first contract shapes, the
//! `NoSmartBackend` zero-D-Bus fallback, the E10 §6 mock and the
//! ≥60 s cache / sleeping-drive guard (synthetic timestamps, no
//! wall-clock dependency). Contract pins are whole-snapshot struct
//! literals — they double as the executable E10 §6 table.

use super::cache::CachedSmartBackend;
use super::{
    HealthSource, MockSmartBackend, NoSmartBackend, SmartAttribute, SmartBackend, SmartHealth,
    SmartSnapshot, SmartUnavailableReason, SMART_CACHE_MIN_S,
};

/// Backend that counts queries and hands out one fixed snapshot — the
/// cache-guard witness.
#[derive(Debug)]
struct CountingBackend {
    queries: usize,
}

impl CountingBackend {
    fn new() -> Self {
        Self { queries: 0 }
    }
}

impl SmartBackend for CountingBackend {
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        self.queries += 1;
        Some(SmartSnapshot::unavailable(
            disk,
            SmartUnavailableReason::DriveAsleep,
        ))
    }
}

/// The `Unavailable` fallback is the deterministic all-`None` shape
/// (E10 §5 rule 5): every field `None`/empty, `NoneOnHdd` source,
/// `updated_epoch_s = 0` (stale/unknown).
#[test]
fn unavailable_snapshot_is_the_deterministic_fallback_shape() {
    let snapshot = SmartSnapshot::unavailable("sdb", SmartUnavailableReason::NoUdisks);
    assert_eq!(
        snapshot,
        SmartSnapshot {
            disk: "sdb".to_owned(),
            status: SmartHealth::Unavailable(SmartUnavailableReason::NoUdisks),
            health_pct: None,
            health_source: HealthSource::NoneOnHdd,
            temp_c: None,
            power_on_hours: None,
            power_cycle_count: None,
            data_units_written: None,
            percentage_used: None,
            available_spare: None,
            critical_warning: None,
            media_errors: None,
            reallocated_sectors: None,
            pending_sectors: None,
            attributes: Vec::new(),
            updated_epoch_s: 0,
        }
    );
    assert!(!snapshot.status.is_available());
    assert!(SmartHealth::Good.is_available());
    assert!(SmartHealth::Caution.is_available());
    assert!(SmartHealth::Failing.is_available());
}

/// The default-build backend answers **every** drive with
/// `Unavailable(NoClient)` — the honest build-lacks-client story
/// (DF2 §3.1: true on every host, including one where `udisksd`
/// runs), echoing the disk name (zero-D-Bus contract, E10 §3.1(d) v1
/// decision).
#[test]
fn no_smart_backend_answers_unavailable_for_every_drive() {
    let mut backend = NoSmartBackend;
    for disk in ["nvme0n1", "sda", "sdb", "vda", "mmcblk0", "unknown-disk"] {
        let snapshot = backend
            .smart_for(disk)
            .unwrap_or_else(|| panic!("{disk} must always get a snapshot"));
        assert_eq!(snapshot.disk, disk);
        assert_eq!(
            snapshot.status,
            SmartHealth::Unavailable(SmartUnavailableReason::NoClient)
        );
        assert_eq!(snapshot.health_source, HealthSource::NoneOnHdd);
        assert!(snapshot.attributes.is_empty());
    }
}

/// DF3/SA1 provider seam: **without** the `udisks` feature the live
/// provider answers the honest build-lacks-client story for every drive
/// (DF2 §3.1); **with** it the seam rides the cached UDisks backend —
/// real stories or honest per-drive reasons, never the build-lacks-client
/// line. **On Windows (T7c)** the seam rides the cached
/// `Win32SmartBackend`, whose vocabulary is `PhysicalDrive<N>`: the
/// Linux-style names below fall outside it, so the honest answer is
/// `None` (no story — pure name parse, zero drive I/O), never a
/// fabricated snapshot. The hwmon temp fill only ever *adds* a field,
/// and its NVMe-only reader never resolves a SATA name (host-
/// independent: the reader rejects every non-NVMe name before touching
/// sysfs).
#[test]
fn provider_seam_is_honest_and_hwmon_fill_is_nvme_only() {
    use crate::TelemetryProvider as _;
    let mut provider = crate::SysinfoProvider::new();
    for name in ["nvme0n1", "sda", "sdb"] {
        #[cfg(target_os = "windows")]
        {
            assert!(
                provider.smart_snapshot(name).is_none(),
                "{name} is outside the PhysicalDrive<N> vocabulary — honest no-story"
            );
        }
        #[cfg(not(target_os = "windows"))]
        {
            let snapshot = provider
                .smart_snapshot(name)
                .unwrap_or_else(|| panic!("{name} must always get a snapshot"));
            assert_eq!(snapshot.disk, name);
            #[cfg(all(feature = "udisks", target_os = "linux"))]
            assert_ne!(
                snapshot.status,
                SmartHealth::Unavailable(SmartUnavailableReason::NoClient),
                "the udisks seam never blames the build for a missing client"
            );
            #[cfg(not(all(feature = "udisks", target_os = "linux")))]
            assert_eq!(
                snapshot.status,
                SmartHealth::Unavailable(SmartUnavailableReason::NoClient)
            );
        }
    }
    // The fill is NVMe-only: a SATA drive never resolves the hwmon
    // reader, so its degrade stays honest on every host.
    assert!(crate::NvmeHwmonTemp.temp_c("sda").is_none());
}

/// The trait default is "no story" (the container/chroot seam).
#[test]
fn trait_default_has_no_story() {
    struct Empty;
    impl SmartBackend for Empty {}
    assert!(Empty.smart_for("sda").is_none());
}

/// The mock's `nvme0n1` carries the E10 §6 NVMe story verbatim: Good,
/// `NVMe LIFE 97 % (100 − %USED 3)`, hwmon composite 38 °C, POH
/// 14,203 h, 612 cycles, 41,233,344 data units written, spare 100 %,
/// critical warning 0, media errors 0 — and NVMe health is the typed
/// log (no ATA attribute table).
#[test]
fn mock_nvme0n1_matches_the_s6_contract() {
    let mut backend = MockSmartBackend::standard();
    let nvme = backend.smart_for("nvme0n1").expect("nvme0n1 story");
    assert_eq!(
        nvme,
        SmartSnapshot {
            disk: "nvme0n1".to_owned(),
            status: SmartHealth::Good,
            health_pct: Some(97),
            health_source: HealthSource::NvmePctUsed,
            temp_c: Some(38),
            power_on_hours: Some(14_203),
            power_cycle_count: Some(612),
            data_units_written: Some(41_233_344),
            percentage_used: Some(3),
            available_spare: Some(100),
            critical_warning: Some(0),
            media_errors: Some(0),
            reallocated_sectors: None,
            pending_sectors: None,
            attributes: Vec::new(),
            // Non-zero: 0 would mean stale/unknown (E10 §5 rule 3).
            updated_epoch_s: 1_735_689_600,
        }
    );
}

/// The mock's `sda` carries the E10 §6 ATA story verbatim: Good,
/// `WEAR ATTR 96 %`, SMART attr `0xC2` raw 34 °C, POH 28,411 h, 3,942
/// cycles, realloc/pending 0, and the exact r2 four-row ledger
/// (`0xAA` is NVMe-only — never an ATA row).
#[test]
fn mock_sda_matches_the_s6_contract() {
    let mut backend = MockSmartBackend::standard();
    let sda = backend.smart_for("sda").expect("sda story");
    assert_eq!(
        sda,
        SmartSnapshot {
            disk: "sda".to_owned(),
            status: SmartHealth::Good,
            health_pct: Some(96),
            health_source: HealthSource::AtaWearAttr,
            temp_c: Some(34),
            power_on_hours: Some(28_411),
            power_cycle_count: Some(3_942),
            data_units_written: None,
            percentage_used: None,
            available_spare: None,
            critical_warning: None,
            media_errors: None,
            reallocated_sectors: Some(0),
            pending_sectors: Some(0),
            attributes: vec![
                SmartAttribute {
                    id: 0x05,
                    name: "Reallocated_Sector_Ct".to_owned(),
                    value: 100,
                    worst: 100,
                    threshold: 0,
                    raw: 0,
                },
                SmartAttribute {
                    id: 0x09,
                    name: "Power_On_Hours".to_owned(),
                    value: 100,
                    worst: 100,
                    threshold: 0,
                    raw: 28_411,
                },
                SmartAttribute {
                    id: 0x0C,
                    name: "Power_Cycle_Count".to_owned(),
                    value: 100,
                    worst: 100,
                    threshold: 0,
                    raw: 3_942,
                },
                SmartAttribute {
                    id: 0xC2,
                    name: "Temperature_Celsius".to_owned(),
                    value: 116,
                    worst: 94,
                    threshold: 0,
                    raw: 34,
                },
            ],
            updated_epoch_s: 1_735_689_600,
        }
    );
}

/// The mock's `sdb` is the `Unavailable(NoUdisks)` hero: the
/// deterministic fallback shape (E10 §6 — `○ UNAVAILABLE` + install
/// hint, `— (NO % ON HDD)` health cell).
#[test]
fn mock_sdb_is_the_unavailable_hero() {
    let mut backend = MockSmartBackend::standard();
    let sdb = backend.smart_for("sdb").expect("sdb story");
    assert_eq!(
        sdb,
        SmartSnapshot::unavailable("sdb", SmartUnavailableReason::NoUdisks)
    );
    assert!(!sdb.status.is_available());
}

/// Disks outside the §6 trio have no story (the DD1 inventory join is
/// exact — no guessing).
#[test]
fn mock_unknown_disks_have_no_story() {
    let mut backend = MockSmartBackend::standard();
    assert!(backend.smart_for("nvme1n1").is_none());
    assert!(backend.smart_for("").is_none());
}

/// The empty mock and the trait default both have no story.
#[test]
fn mock_empty_has_no_story() {
    let mut backend = MockSmartBackend::empty();
    assert!(backend.smart_for("sda").is_none());
}

/// Polling inside the ≥60 s window serves the cache and **never
/// touches the backend** — the sleeping-drive guard (E10 §5 rule 4:
/// a SMART poll can wake a spun-down drive).
#[test]
fn poll_never_wakes_inside_the_window() {
    let mut cache = CachedSmartBackend::new(CountingBackend::new());
    let first = cache.poll("sda", 0).expect("first poll queries");
    assert_eq!(first.disk, "sda");
    // 59 s of polls at a 10 s cadence: still exactly one query.
    for now in [10, 20, 30, 40, 50, 59] {
        let served = cache.poll("sda", now).expect("cached within window");
        assert_eq!(served, first);
    }
    assert_eq!(cache.inner.queries, 1, "no wake inside the window");
    // The window edge (age == 60) re-queries.
    cache.poll("sda", 60);
    assert_eq!(cache.inner.queries, 2);
    // Per-disk caches are independent.
    cache.poll("sdb", 61);
    assert_eq!(cache.inner.queries, 3);
    cache.poll("sdb", 70);
    assert_eq!(cache.inner.queries, 3);
}

/// The explicit user refresh always queries and re-stamps the cache
/// (the only wake bypass, E10 §3.1(d)).
#[test]
fn refresh_always_queries_and_restamps() {
    let mut cache = CachedSmartBackend::new(CountingBackend::new());
    cache.poll("sda", 0);
    assert_eq!(cache.inner.queries, 1);
    cache.refresh("sda", 1); // 1 s later — still inside the window
    assert_eq!(cache.inner.queries, 2, "refresh bypasses the window");
    let refreshed = cache.poll("sda", 30).expect("refresh re-stamped");
    assert_eq!(refreshed.disk, "sda");
    assert_eq!(cache.inner.queries, 2, "poll serves the refreshed cache");
}

/// Backend misses (`None`) are never cached: every poll re-queries and
/// the pure-read accessor stays empty.
#[test]
fn poll_misses_cache_nothing() {
    struct Misses;
    impl SmartBackend for Misses {
        fn smart_for(&mut self, _disk: &str) -> Option<SmartSnapshot> {
            None
        }
    }
    let mut cache = CachedSmartBackend::new(Misses);
    assert!(cache.poll("sda", 0).is_none());
    assert!(cache.refresh("sda", 1).is_none());
    assert!(cache.cached("sda").is_none());
}

/// The pure-read seam: `cached()` reflects the last fetch without any
/// backend contact (the `SLEEPING` dim-tag view path, E10 §5 rule 4).
#[test]
fn cached_accessor_is_a_pure_read() {
    let mut cache = CachedSmartBackend::new(CountingBackend::new());
    assert!(cache.cached("sda").is_none(), "nothing fetched yet");
    let polled = cache.poll("sda", 100).expect("fetch");
    assert_eq!(cache.cached("sda"), Some(&polled));
    assert_eq!(cache.inner.queries, 1);
    assert_eq!(cache.cached("sda"), Some(&polled));
    assert_eq!(cache.inner.queries, 1, "pure reads never query");
}

/// A backwards clock jump saturates the cache age to 0 → stays cached
/// (a clock glitch must never trigger a wake).
#[test]
fn backwards_clock_stays_cached() {
    let mut cache = CachedSmartBackend::new(CountingBackend::new());
    cache.poll("sda", 100);
    assert_eq!(cache.inner.queries, 1);
    cache.poll("sda", 50); // backwards
    assert_eq!(cache.inner.queries, 1);
    cache.poll("sda", 0);
    assert_eq!(cache.inner.queries, 1);
}

/// Custom windows (tests/short-cadence builds) scale the guard; the
/// default is exactly the E10 §3.1(d) 60 s floor.
#[test]
fn custom_window_scales_the_guard() {
    assert_eq!(SMART_CACHE_MIN_S, 60);
    let mut cache = CachedSmartBackend::with_min_interval(CountingBackend::new(), 5);
    cache.poll("sda", 0);
    cache.poll("sda", 4);
    assert_eq!(cache.inner.queries, 1);
    cache.poll("sda", 5);
    assert_eq!(cache.inner.queries, 2);
}
