//! PA9 downloader tests: the install pipeline is pure (bytes in →
//! verified atomic install), so the whole contract runs on in-memory
//! fixtures — the hand-crafted MMDB from [`mmdb_tests`](super::mmdb_tests)
//! stands in for the HTTP byte source, exactly the seam the real fetcher
//! fills. Nothing here touches the network or the user's real drop dir
//! (the live endpoint check is `#[ignore]`d at the bottom).

use std::fs;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::{Arc, Mutex};

use flate2::write::GzEncoder;
use flate2::Compression;

use super::download::{
    db_ip_lite_urls, download_to_target, previous_month, year_month_of, DB_IP_FREE_BASE,
};
use super::mmdb_tests::{fixture_bytes, FixtureDir, MARKER};
use super::{
    default_fetch, discover_mmdb, install_payload, DbFetch, DbPayload, DbSource, DownloadStatus,
    GeoDb, GeoIpDownloader, MmdbGeoDb, DB_FILE_NAME,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn plain(bytes: Vec<u8>) -> DbPayload {
    DbPayload {
        bytes,
        gzipped: false,
    }
}

/// A real gzip stream wrapping `bytes` (the DB-IP free file's shape).
fn gzipped(bytes: &[u8]) -> DbPayload {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("gz encode");
    DbPayload {
        bytes: encoder.finish().expect("gz finish"),
        gzipped: true,
    }
}

/// The dir's file names, sorted (the no-leftover-temp assertions).
fn dir_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("read dir")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------
// Install pipeline
// ---------------------------------------------------------------------------

/// A valid payload installs atomically: the target opens through the real
/// reader, `discover_mmdb` prefers it (T6a: the name carries `city`), and
/// no `.part` temp file lingers.
#[test]
fn valid_payload_installs_verifiable_db() {
    let dir = FixtureDir::new("install");
    let target = dir.path.join(DB_FILE_NAME);
    install_payload(&plain(fixture_bytes()), &target).expect("install");
    assert!(target.is_file());
    let db = MmdbGeoDb::open(&target).expect("installed DB opens");
    assert_eq!(db.database_type(), "GeoLite2-Country");
    assert_eq!(discover_mmdb(&dir.path), Some(target));
    assert_eq!(dir_files(&dir.path), vec![DB_FILE_NAME.to_owned()]);
}

/// The gzip path (the real DB-IP file is `.mmdb.gz`): the payload
/// round-trips through `GzDecoder` and the installed DB serves lookups.
#[test]
fn gzipped_payload_round_trips() {
    let dir = FixtureDir::new("gz");
    let target = dir.path.join(DB_FILE_NAME);
    install_payload(&gzipped(&fixture_bytes()), &target).expect("gz install");
    let db = MmdbGeoDb::open(&target).expect("installed DB opens");
    let hit = db
        .lookup(IpAddr::V4(Ipv4Addr::new(200, 1, 2, 3)))
        .expect("US hit");
    assert_eq!(hit.cc.as_deref(), Some("US"));
}

/// Corrupt bytes are rejected cleanly and never clobber the existing DB:
/// garbage (plain, or gzip-wrapped) fails the verify gate, the old file
/// at the target still opens, and no `.part` lingers.
#[test]
fn corrupt_bytes_never_clobber_the_existing_db() {
    let dir = FixtureDir::new("corrupt");
    let target = dir.path.join(DB_FILE_NAME);
    install_payload(&plain(fixture_bytes()), &target).expect("seed install");

    let garbage = plain(b"this is not a maxmind db".to_vec());
    assert!(install_payload(&garbage, &target).is_err());
    // A valid gzip stream wrapping garbage fails the same way (the decode
    // succeeds, the verify gate rejects).
    let garbage_gz = gzipped(b"not a maxmind db either");
    assert!(install_payload(&garbage_gz, &target).is_err());

    let db = MmdbGeoDb::open(&target).expect("original DB survives");
    assert_eq!(db.database_type(), "GeoLite2-Country");
    assert_eq!(dir_files(&dir.path), vec![DB_FILE_NAME.to_owned()]);
}

/// A file whose header parses but whose data section is truncated is
/// rejected by the structural `verify()` gate: spliced fixture = search
/// tree + US record + first half of the DE record + the original
/// marker/metadata tail (the DE record's decode runs out of bytes).
#[test]
fn header_valid_but_truncated_data_is_rejected() {
    let dir = FixtureDir::new("splice");
    let target = dir.path.join(DB_FILE_NAME);
    install_payload(&plain(fixture_bytes()), &target).expect("seed install");

    let full = fixture_bytes();
    let marker_at = full
        .windows(MARKER.len())
        .rposition(|w| w == MARKER)
        .expect("fixture carries the marker");
    // The DE record (91 bytes) sits just before the marker; cut 40 bytes
    // into it, then splice the original tail back on.
    let mut spliced = full[..marker_at - 40].to_vec();
    spliced.extend_from_slice(&full[marker_at..]);
    assert!(install_payload(&plain(spliced), &target).is_err());

    let db = MmdbGeoDb::open(&target).expect("original DB survives");
    assert_eq!(db.database_type(), "GeoLite2-Country");
    assert_eq!(dir_files(&dir.path), vec![DB_FILE_NAME.to_owned()]);
}

// ---------------------------------------------------------------------------
// Source URLs (month-stamped candidates)
// ---------------------------------------------------------------------------

/// Epoch-days → `(year, month)` pins (Hinnant `civil_from_days`):
/// 2026-12-22, the 2024 leap day, and a mid-January 2027 date.
#[test]
fn year_month_pins() {
    assert_eq!(year_month_of(20_809), (2026, 12)); // 2026-12-22
    assert_eq!(year_month_of(19_782), (2024, 2)); // 2024-02-29 (leap)
    assert_eq!(year_month_of(20_833), (2027, 1)); // 2027-01-15
    assert_eq!(previous_month(2026, 12), (2026, 11));
    assert_eq!(previous_month(2026, 1), (2025, 12));
}

/// The candidate list: newest month first, previous month as the
/// fallback, both on the official free endpoint with the `.mmdb.gz`
/// stamp; the clock-driven default keeps the same shape. The base URL
/// itself is pinned literally (T6a: DB-IP Lite **City**, not Country).
#[test]
fn db_ip_lite_url_candidates() {
    assert_eq!(
        DB_IP_FREE_BASE,
        "https://download.db-ip.com/free/dbip-city-lite-"
    );
    assert_eq!(
        db_ip_lite_urls(2026, 12),
        vec![
            format!("{DB_IP_FREE_BASE}2026-12.mmdb.gz"),
            format!("{DB_IP_FREE_BASE}2026-11.mmdb.gz"),
        ]
    );
    let source = DbSource::db_ip_lite();
    assert_eq!(source.urls.len(), 2);
    assert!(source.urls[0].starts_with(DB_IP_FREE_BASE));
    assert!(source.urls[0].ends_with(".mmdb.gz"));
}

// ---------------------------------------------------------------------------
// Downloader thread (in-memory byte source)
// ---------------------------------------------------------------------------

/// The background-thread plumbing: a mock in-memory byte source drives
/// the downloader to `Ready` and the pinned target holds a verifiable DB.
#[test]
fn downloader_thread_reaches_ready() {
    let dir = FixtureDir::new("thread");
    let target = dir.path.join(DB_FILE_NAME);
    let fetch: DbFetch = Arc::new(|_| Ok(plain(fixture_bytes())));
    let downloader = GeoIpDownloader::with_target(fetch, target.clone());
    assert!(downloader.start());
    downloader.join();
    assert_eq!(downloader.status(), DownloadStatus::Ready);
    assert!(MmdbGeoDb::open(&target).is_ok());
}

/// Any fetch failure lands in `Failed(message)` with no file installed.
#[test]
fn downloader_failure_status() {
    let dir = FixtureDir::new("fail");
    let target = dir.path.join(DB_FILE_NAME);
    let fetch: DbFetch = Arc::new(|_| Err("offline".to_string()));
    let downloader = GeoIpDownloader::with_target(fetch, target.clone());
    assert!(downloader.start());
    downloader.join();
    assert_eq!(
        downloader.status(),
        DownloadStatus::Failed("offline".to_string())
    );
    assert!(!target.exists());
    assert!(dir_files(&dir.path).is_empty());
}

/// A finished run may restart (the UPDATE path); a second `start` while
/// the thread is live is refused (the double-click guard).
#[test]
fn downloader_restart_after_settle() {
    let dir = FixtureDir::new("restart");
    let target = dir.path.join(DB_FILE_NAME);
    let fetch: DbFetch = Arc::new(|_| Ok(plain(fixture_bytes())));
    let downloader = GeoIpDownloader::with_target(fetch, target);
    assert!(downloader.start());
    downloader.join();
    assert_eq!(downloader.status(), DownloadStatus::Ready);
    assert!(downloader.start(), "UPDATE re-runs after settle");
    downloader.join();
    assert_eq!(downloader.status(), DownloadStatus::Ready);
}

/// The progress wiring: chunk callbacks land in the shared status stream
/// synchronously, so a mid-flight observer sees the exact counts.
#[test]
fn progress_wires_into_status_stream() {
    let dir = FixtureDir::new("progress");
    let target = dir.path.join(DB_FILE_NAME);
    let status = Arc::new(Mutex::new(DownloadStatus::Idle));
    let observed: Arc<Mutex<Vec<DownloadStatus>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&status);
    let log = Arc::clone(&observed);
    let fetch: DbFetch = Arc::new(move |progress| {
        progress(512, Some(1024));
        log.lock()
            .expect("log")
            .push(seen.lock().expect("status").clone());
        progress(1024, Some(1024));
        log.lock()
            .expect("log")
            .push(seen.lock().expect("status").clone());
        Ok(plain(fixture_bytes()))
    });
    download_to_target(&fetch, &status, Some(target.clone())).expect("pipeline");
    assert_eq!(
        *observed.lock().expect("observed"),
        vec![
            DownloadStatus::Downloading {
                bytes: 512,
                total: Some(1024)
            },
            DownloadStatus::Downloading {
                bytes: 1024,
                total: Some(1024)
            },
        ]
    );
    assert!(target.is_file());
}

// ---------------------------------------------------------------------------
// Live endpoint (outside the hermetic gate)
// ---------------------------------------------------------------------------

/// Live check — **not part of the hermetic gate** (`#[ignore]`):
/// downloads the real ~60 MB DB-IP Lite City file through the full
/// pipeline and installs it into a temp dir. Run with
/// `cargo test -p ott-core -- --ignored geoip`.
#[test]
#[ignore = "needs network: downloads the real ~60 MB DB-IP Lite City file"]
fn live_db_ip_lite_downloads_and_verifies() {
    let dir = FixtureDir::new("live");
    let target = dir.path.join(DB_FILE_NAME);
    let downloader = GeoIpDownloader::with_target(default_fetch(), target.clone());
    assert!(downloader.start());
    downloader.join();
    assert_eq!(
        downloader.status(),
        DownloadStatus::Ready,
        "live download must succeed"
    );
    let db = MmdbGeoDb::open(&target).expect("installed DB opens (mmap)");
    assert!(db.database_type().to_ascii_lowercase().contains("city"));
    let hit = db
        .lookup(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)))
        .expect("8.8.8.8 resolves in the real DB");
    assert!(hit.cc.is_some());
}
