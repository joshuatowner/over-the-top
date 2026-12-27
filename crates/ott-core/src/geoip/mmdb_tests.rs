//! GN2 real-MMDB tests: a **hand-crafted minimal valid MMDB** (the binary
//! search format is public and stable; the crate ships no test databases)
//! proves the whole real path end-to-end — open → verify → lookup →
//! `decode_path` → [`GeoHit`] — plus the discovery rules and the corrupt
//! -file degrade.
//!
//! Fixture topology (IPv4 tree, `record_size` 24, `node_count` 2):
//!
//! ```text
//!            node 0 (root)
//!           /            \
//!   bit0=0 /              \ bit0=1
//!        node 1        data → US record   (128.0.0.0/1)
//!        /      \
//! bit1=0 /        \ bit1=1
//!   not-found      data → DE record       (64.0.0.0/2, city-style)
//!   (0.0.0.0/2)
//! ```
//!
//! - US record is **country-only** (`{"country":{"iso_code":"US"}}`) — a
//!   Country-DB row: `city`/`lat`/`lon` must degrade to `None` (§3.4).
//! - DE record is **city-style** (country + `city.names.en` +
//!   `location.latitude/longitude` as doubles) — proves the f64→f32
//!   coordinate path and the English-name pick.
//! - `5.6.7.8` / `63.255.255.255` fall in the `0.0.0.0/2` not-found wedge
//!   → honest miss (`has_data() == false`).

use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::mmdb::{bundled_candidates, bundled_path_for, discover_mmdb, geoip_data_dir, MmdbGeoDb};
use super::{GeoDb, GeoDbKind, GeoHit, GeoResolver, GeoStatus};

// ---------------------------------------------------------------------------
// Fixture builder (test-only MMDB encoder)
// ---------------------------------------------------------------------------

/// Data-type control-byte bases (maxminddb decoder: `type = ctrl >> 5`,
/// `size = ctrl & 0x1F`; types ≥ 8 are extended — ctrl carries the size and
/// the next byte is `type - 7`).
const T_STRING: u8 = 2 << 5; // 0x40
const T_DOUBLE: u8 = 3 << 5; // 0x68 (size always 8)
const T_UINT16: u8 = 5 << 5; // 0xA0
const T_UINT32: u8 = 6 << 5; // 0xC0
const T_MAP: u8 = 7 << 5; // 0xE0
const EXT_ARRAY: u8 = 11 - 7; // extended type byte for arrays
const EXT_U64: u8 = 9 - 7; // extended type byte for u64
/// `pub(super)`: `download_tests` splices around it.
pub(super) const MARKER: &[u8] = b"\xab\xcd\xefMaxMind.com";
const SEPARATOR: [u8; 16] = [0; 16];
const NODE_COUNT: u32 = 2;

fn enc_string(out: &mut Vec<u8>, s: &str) {
    assert!(s.len() <= 28, "fixture strings stay one-control-byte");
    out.push(T_STRING | s.len() as u8);
    out.extend_from_slice(s.as_bytes());
}

fn enc_u16(out: &mut Vec<u8>, v: u16) {
    let n = if v == 0 {
        0
    } else {
        2 - v.leading_zeros() as usize / 8
    };
    out.push(T_UINT16 | n as u8);
    out.extend_from_slice(&v.to_be_bytes()[2 - n..]);
}

fn enc_u32(out: &mut Vec<u8>, v: u32) {
    let n = if v == 0 {
        0
    } else {
        (4 - v.leading_zeros() / 8) as usize
    };
    out.push(T_UINT32 | n as u8);
    out.extend_from_slice(&v.to_be_bytes()[4 - n..]);
}

fn enc_u64(out: &mut Vec<u8>, v: u64) {
    let n = if v == 0 {
        0
    } else {
        (8 - v.leading_zeros() / 8) as usize
    };
    out.push(n as u8); // extended: ctrl top bits 000, size in the low five
    out.push(EXT_U64);
    out.extend_from_slice(&v.to_be_bytes()[8 - n..]);
}

fn enc_double(out: &mut Vec<u8>, v: f64) {
    out.push(T_DOUBLE | 8);
    out.extend_from_slice(&v.to_be_bytes());
}

/// The country-only US record (E15 §3.4: a Country DB fills `cc` only).
fn us_record() -> Vec<u8> {
    let mut out = vec![T_MAP | 1];
    enc_string(&mut out, "country");
    out.push(T_MAP | 1);
    enc_string(&mut out, "iso_code");
    enc_string(&mut out, "US");
    out
}

/// The city-style DE record: country + English city name + double coords.
fn de_record() -> Vec<u8> {
    let mut out = vec![T_MAP | 3];
    enc_string(&mut out, "country");
    out.push(T_MAP | 1);
    enc_string(&mut out, "iso_code");
    enc_string(&mut out, "DE");
    enc_string(&mut out, "city");
    out.push(T_MAP | 1);
    enc_string(&mut out, "names"); // the real schema nests `city.names.<lang>`
    out.push(T_MAP | 1);
    enc_string(&mut out, "en");
    enc_string(&mut out, "Berlin");
    enc_string(&mut out, "location");
    out.push(T_MAP | 2);
    enc_string(&mut out, "latitude");
    enc_double(&mut out, 52.52);
    enc_string(&mut out, "longitude");
    enc_double(&mut out, 13.405);
    out
}

fn metadata_map() -> Vec<u8> {
    let mut out = vec![T_MAP | 9];
    enc_string(&mut out, "binary_format_major_version");
    enc_u16(&mut out, 2);
    enc_string(&mut out, "binary_format_minor_version");
    enc_u16(&mut out, 0);
    enc_string(&mut out, "build_epoch");
    enc_u64(&mut out, 1_700_000_000);
    enc_string(&mut out, "database_type");
    enc_string(&mut out, "GeoLite2-Country");
    enc_string(&mut out, "description");
    out.push(T_MAP | 1);
    enc_string(&mut out, "en");
    enc_string(&mut out, "");
    enc_string(&mut out, "ip_version");
    enc_u16(&mut out, 4);
    enc_string(&mut out, "languages");
    out.push(1); // extended array: ctrl = size, next byte = type - 7
    out.push(EXT_ARRAY);
    enc_string(&mut out, "en");
    enc_string(&mut out, "node_count");
    enc_u32(&mut out, NODE_COUNT);
    enc_string(&mut out, "record_size");
    enc_u16(&mut out, 24);
    out
}

/// The full fixture file: search tree (2 nodes × 6 bytes) + 16-byte zero
/// separator + data section + marker + metadata map. Data records are
/// addressed as `node_count + 16 + offset` (the crate's pointer base).
/// `pub(super)`: the PA9 download tests stand it in for HTTP byte sources.
pub(super) fn fixture_bytes() -> Vec<u8> {
    let us = us_record();
    let de = de_record();
    let us_ptr = NODE_COUNT as usize + 16; // US sits at data offset 0
    let de_ptr = NODE_COUNT as usize + 16 + us.len();
    let mut tree = Vec::new();
    // Node 0: left → node 1, right → US.
    tree.extend_from_slice(&[0, 0, 1, 0, 0, 0]);
    tree[3..6].copy_from_slice(&(us_ptr as u32).to_be_bytes()[1..]);
    // Node 1: left → not-found (== node_count), right → DE.
    tree.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    tree[6..9].copy_from_slice(&NODE_COUNT.to_be_bytes()[1..]);
    tree[9..12].copy_from_slice(&(de_ptr as u32).to_be_bytes()[1..]);

    let mut file = tree;
    file.extend_from_slice(&SEPARATOR);
    file.extend_from_slice(&us);
    file.extend_from_slice(&de);
    file.extend_from_slice(MARKER);
    file.extend_from_slice(&metadata_map());
    file
}

// ---------------------------------------------------------------------------
// Temp-dir helpers (the codebase fixture pattern: unique root, drop-removes)
// ---------------------------------------------------------------------------

/// `pub(super)`: shared with `download_tests` (unique root, drop-removes).
pub(super) struct FixtureDir {
    /// The unique temp root (removed on drop).
    pub(super) path: PathBuf,
}

impl FixtureDir {
    /// `pub(super)`: shared with `download_tests`.
    pub(super) fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "ott_geoip_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create fixture dir");
        Self { path }
    }

    /// `pub(super)`: shared with `download_tests`.
    pub(super) fn write_file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        fs::write(&path, content).expect("write fixture file");
        path
    }
}

impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn fixture_db(dir: &FixtureDir) -> MmdbGeoDb {
    let path = dir.write_file("GeoLite2-Country.mmdb", &fixture_bytes());
    MmdbGeoDb::open(&path).expect("hand-crafted fixture must open")
}

fn v4(octets: [u8; 4]) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(octets))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// The fixture is a structurally valid MaxMind DB per the crate's own
/// verifier, and its metadata reads back exactly as encoded.
#[test]
fn fixture_is_a_valid_mmdb() {
    let dir = FixtureDir::new("valid");
    let path = dir.write_file("fixture.mmdb", &fixture_bytes());
    let reader = maxminddb::Reader::open_readfile(&path).expect("open fixture");
    reader.verify().expect("crate verifier accepts the fixture");
    let meta = reader.metadata();
    assert_eq!(meta.binary_format_major_version, 2);
    assert_eq!(meta.binary_format_minor_version, 0);
    assert_eq!(meta.build_epoch, 1_700_000_000);
    assert_eq!(meta.database_type, "GeoLite2-Country");
    assert_eq!(meta.ip_version, 4);
    assert_eq!(meta.node_count, NODE_COUNT);
    assert_eq!(meta.record_size, 24);
    assert_eq!(meta.languages, vec!["en".to_owned()]);
    assert_eq!(meta.description.get("en").map(String::as_str), Some(""));
}

/// The real decode path: country-only row fills `cc` only (per-field
/// degrade), city-style row fills city + f32 coords, off-tree addresses
/// are honest misses.
#[test]
fn lookup_decodes_country_city_and_misses() {
    let dir = FixtureDir::new("decode");
    let db = fixture_db(&dir);

    let us = db.lookup(v4([200, 1, 2, 3])).expect("128.0.0.0/1 hit");
    assert_eq!(us.cc.as_deref(), Some("US"));
    assert_eq!(us.city, None, "Country-DB row: no city column");
    assert_eq!(us.lat, None);
    assert_eq!(us.lon, None);
    assert!(!us.local);

    let de = db.lookup(v4([100, 2, 3, 4])).expect("64.0.0.0/2 hit");
    assert_eq!(de.cc.as_deref(), Some("DE"));
    assert_eq!(de.city.as_deref(), Some("Berlin"));
    assert!((de.lat.unwrap() - 52.52f32).abs() < 1e-4);
    assert!((de.lon.unwrap() - 13.405f32).abs() < 1e-4);

    // The not-found wedge is 0.0.0.0/2 (bit0=bit1=0): both edges miss.
    assert_eq!(db.lookup(v4([5, 6, 7, 8])), None, "not-found terminal");
    assert_eq!(
        db.lookup(v4([63, 255, 255, 255])),
        None,
        "not-found terminal top edge"
    );
    assert!(
        db.lookup(v4([64, 0, 0, 0])).is_some(),
        "64.0.0.0 is the DE wedge's bottom edge"
    );
}

/// Metadata-derived kind + database_type (the attribution input).
#[test]
fn db_kind_and_database_type_from_metadata() {
    let dir = FixtureDir::new("kind");
    let db = fixture_db(&dir);
    assert_eq!(db.database_type(), "GeoLite2-Country");
    assert_eq!(db.db_kind(), GeoDbKind::Country);
}

/// Full resolver integration over the real MMDB: Loaded status, table
/// hits, honest misses, LOCAL short-circuit — the whole GN2 stack.
#[test]
fn resolver_over_real_mmdb() {
    let dir = FixtureDir::new("resolver");
    let db = fixture_db(&dir);
    let mut resolver = GeoResolver::with_backend(Box::new(db));
    assert_eq!(
        resolver.status(),
        &GeoStatus::Loaded {
            db: GeoDbKind::Country
        }
    );
    assert_eq!(
        resolver.resolve(v4([200, 1, 2, 3])).cc.as_deref(),
        Some("US")
    );
    let de = resolver.resolve(v4([100, 2, 3, 4]));
    assert_eq!(de.cc.as_deref(), Some("DE"));
    assert_eq!(de.city.as_deref(), Some("Berlin"));
    assert_eq!(resolver.resolve(v4([5, 6, 7, 8])), GeoHit::unknown());
    assert_eq!(resolver.resolve(v4([192, 168, 1, 50])), GeoHit::local());
}

/// A corrupt file degrades to `Error` (never a panic, never `Missing`
/// masquerading as broken) and the resolver keeps answering.
#[test]
fn corrupt_file_degrades_to_error() {
    let dir = FixtureDir::new("corrupt");
    let path = dir.write_file("broken.mmdb", b"this is not a maxmind db");
    assert!(MmdbGeoDb::open(&path).is_err());
    let mut resolver = GeoResolver::open_path(&path);
    assert!(matches!(resolver.status(), GeoStatus::Error(_)));
    assert_eq!(resolver.resolve(v4([10, 0, 0, 1])), GeoHit::local());
    assert_eq!(resolver.resolve(v4([200, 1, 2, 3])), GeoHit::unknown());
}

/// The discovered file's name (the discovery returns full paths).
fn discovered_name(dir: &Path) -> Option<String> {
    discover_mmdb(dir).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// [`discover_mmdb`] preference rules (E15 §3.2, T6a): `city` first
/// (strictly richer than Country), then `country`, then alphabetical; junk
/// and directories ignored; the suffix is case-insensitive.
#[test]
fn discover_mmdb_preference_rules() {
    // City beats country and beats alphabetical order.
    let dir = FixtureDir::new("prefer");
    dir.write_file("acountry.mmdb", b"x");
    dir.write_file("middle.mmdb", b"x");
    dir.write_file("zcity.mmdb", b"x");
    assert_eq!(discovered_name(&dir.path).as_deref(), Some("zcity.mmdb"));
    // Without a city file, country wins over alphabetical.
    let dir = FixtureDir::new("country-prefer");
    dir.write_file("acountry.mmdb", b"x");
    dir.write_file("middle.mmdb", b"x");
    assert_eq!(discovered_name(&dir.path).as_deref(), Some("acountry.mmdb"));
    // City alone is still a hit.
    let dir = FixtureDir::new("city-only");
    dir.write_file("GeoLite2-City.mmdb", b"x");
    assert_eq!(
        discovered_name(&dir.path).as_deref(),
        Some("GeoLite2-City.mmdb")
    );

    // No country/city naming: alphabetical first.
    let dir = FixtureDir::new("alpha");
    dir.write_file("zzz.mmdb", b"x");
    dir.write_file("aaa.mmdb", b"x");
    assert_eq!(discovered_name(&dir.path).as_deref(), Some("aaa.mmdb"));

    // Junk: wrong suffixes, a directory named *.mmdb, missing dir → None.
    let dir = FixtureDir::new("junk");
    dir.write_file("notes.txt", b"x");
    dir.write_file("GeoLite2-Country.tar.gz", b"x");
    fs::create_dir_all(dir.path.join("subdir.mmdb")).unwrap();
    assert_eq!(discover_mmdb(&dir.path), None);
    assert_eq!(discover_mmdb(Path::new("/nonexistent/geoip")), None);

    // Case-insensitive suffix.
    let dir = FixtureDir::new("case");
    dir.write_file("DB.MMDB", b"x");
    assert_eq!(discovered_name(&dir.path).as_deref(), Some("DB.MMDB"));
}

/// T6a: the bundled-fallback resolution. `bundled_candidates` lays out the
/// three packaging geometries relative to the exe (Linux `../share`, macOS
/// `../Resources`, Windows beside-the-exe), and `bundled_path_for` takes
/// the first candidate directory that holds a discoverable DB.
#[test]
fn bundled_fallback_resolution() {
    let dir = FixtureDir::new("bundled");
    let bin = dir.path.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("over-the-top");
    // The three candidate layouts, in order.
    let candidates = bundled_candidates(&exe);
    assert_eq!(candidates.len(), 3);
    assert!(
        candidates[0].ends_with("share/over-the-top/geoip"),
        "Linux layout"
    );
    assert!(candidates[1].ends_with("Resources/geoip"), "macOS layout");
    assert_eq!(candidates[2], bin.join("geoip"), "Windows .msi layout");
    // Nothing bundled yet → None (the honest dev-build state).
    assert_eq!(bundled_path_for(&exe), None);
    // The Linux-layout bundle wins when present (the scanned path keeps the
    // exe-relative `bin/..` prefix, so compare the tail components).
    let linux_dir = dir.path.join("share/over-the-top/geoip");
    fs::create_dir_all(&linux_dir).unwrap();
    fs::write(linux_dir.join("dbip-city-lite.mmdb"), b"x").unwrap();
    let found = bundled_path_for(&exe).expect("Linux-layout bundle found");
    assert!(found.ends_with("share/over-the-top/geoip/dbip-city-lite.mmdb"));
    // With the share layout gone, the beside-the-exe `geoip\` (the Windows
    // .msi layout) is the next hit.
    fs::remove_dir_all(dir.path.join("share")).unwrap();
    let win_dir = bin.join("geoip");
    fs::create_dir_all(&win_dir).unwrap();
    fs::write(win_dir.join("GeoLite2-City.mmdb"), b"x").unwrap();
    assert_eq!(
        bundled_path_for(&exe),
        Some(win_dir.join("GeoLite2-City.mmdb"))
    );
}

/// T6a mmap: the reader is memory-mapped, so two simultaneous opens of the
/// same file coexist as separate mappings (the resolver-rebuild / second-
/// surface case) and serve identical lookups. The decode contract itself is
/// pinned by [`lookup_decodes_country_city_and_misses`], which now runs
/// through the mmap reader.
#[test]
fn concurrent_mmap_mappings_serve_identical_lookups() {
    let dir = FixtureDir::new("mmap");
    let path = dir.write_file("GeoLite2-Country.mmdb", &fixture_bytes());
    let first = MmdbGeoDb::open(&path).expect("first mapping");
    let second = MmdbGeoDb::open(&path).expect("second mapping while the first lives");
    for octets in [[200, 1, 2, 3], [100, 2, 3, 4], [5, 6, 7, 8]] {
        assert_eq!(
            first.lookup(v4(octets)),
            second.lookup(v4(octets)),
            "{octets:?}"
        );
    }
    let de = second.lookup(v4([100, 2, 3, 4])).expect("DE hit");
    assert_eq!(
        de.city.as_deref(),
        Some("Berlin"),
        "city row via the mapping"
    );
    assert!(
        de.lat.is_some() && de.lon.is_some(),
        "coords via the mapping"
    );
}

/// The drop directory sits under the `over-the-top` project data dir
/// (E15 §3.2). `None` (no home dir) is a legitimate platform state.
#[test]
fn geoip_data_dir_shape() {
    if let Some(dir) = geoip_data_dir() {
        assert!(dir.ends_with("geoip"), "ends with geoip/: {dir:?}");
        assert!(
            dir.to_string_lossy().contains("over-the-top"),
            "under the project dir: {dir:?}"
        );
    }
}

/// PA10: [`GeoResolver::from_dir`] — the hot-reload scan seam: a dir
/// holding a valid MMDB loads it (status + lookups), an empty or missing
/// dir degrades to [`GeoStatus::Missing`] (the offline resolver).
#[test]
fn from_dir_scans_the_drop_directory() {
    // Valid MMDB in the dir → Loaded + real lookups.
    let dir = FixtureDir::new("from-dir");
    dir.write_file("dbip-country-lite.mmdb", &fixture_bytes());
    let mut resolver = GeoResolver::from_dir(&dir.path);
    assert_eq!(
        resolver.status(),
        &GeoStatus::Loaded {
            db: GeoDbKind::Country
        }
    );
    assert_eq!(
        resolver.resolve(v4([200, 1, 2, 3])).cc.as_deref(),
        Some("US")
    );

    // Empty dir → Missing (the one-click download's pre-install state).
    let empty = FixtureDir::new("from-dir-empty");
    let mut resolver = GeoResolver::from_dir(&empty.path);
    assert_eq!(resolver.status(), &GeoStatus::Missing);
    assert_eq!(resolver.resolve(v4([200, 1, 2, 3])), GeoHit::unknown());

    // Missing dir → Missing (never a panic, never a fake status).
    let resolver = GeoResolver::from_dir(Path::new("/nonexistent/geoip"));
    assert_eq!(resolver.status(), &GeoStatus::Missing);
}
