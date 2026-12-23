//! GN2 resolver-contract tests: the LOCAL short-circuit (E15 §3.3), the
//! LRU cache (§3.2), the status modes (§3.4/§6) and the mock table.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};

use super::{GeoDb, GeoDbKind, GeoHit, GeoResolver, GeoStatus, MockGeoDb, GEO_CACHE_CAP};

fn v4(octets: [u8; 4]) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(octets))
}

/// Deterministic non-local, non-table address for cache-pressure tests:
/// the 2001:db8::/32 documentation range (never routed, never LOCAL).
fn doc_v6(n: u128) -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(0x2001_0db8_0000_0000_0000_0000u128 + n))
}

type Touches = Arc<Mutex<HashMap<IpAddr, usize>>>;

fn touches_of(touches: &Touches, ip: IpAddr) -> usize {
    touches.lock().unwrap().get(&ip).copied().unwrap_or(0)
}

/// Backend that records every DB touch per IP — proves the LOCAL
/// short-circuit never reaches the DB (§3.3) and the LRU serves repeats
/// (§3.2). The resolver owns a `Box`, so the counters are shared out via
/// `Arc` (the test keeps the handle).
#[derive(Debug)]
struct CountingGeoDb {
    touches: Touches,
}

impl CountingGeoDb {
    fn new() -> (Self, Touches) {
        let touches = Arc::new(Mutex::new(HashMap::new()));
        (
            Self {
                touches: Arc::clone(&touches),
            },
            touches,
        )
    }
}

impl GeoDb for CountingGeoDb {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        *self.touches.lock().unwrap().entry(ip).or_default() += 1;
        MockGeoDb::standard().lookup(ip)
    }

    fn db_kind(&self) -> GeoDbKind {
        GeoDbKind::Country
    }
}

/// The §3.3 contract: LOCAL rows answer without the DB **and** without the
/// cache — the r2 ledger's LOCAL peers (`192.168.1.50`, the dhclient
/// broadcast) plus one address per local range.
#[test]
fn local_shortcircuit_never_touches_db_or_cache() {
    let (db, touches) = CountingGeoDb::new();
    let mut resolver = GeoResolver::with_backend(Box::new(db));
    let locals = [
        v4([192, 168, 1, 50]),    // the §6 node LOCAL peer
        v4([255, 255, 255, 255]), // the §6 dhclient broadcast
        v4([10, 1, 2, 3]),
        v4([127, 0, 0, 1]),
        v4([169, 254, 1, 1]),
        v4([100, 100, 100, 100]), // CGNAT
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ];
    for ip in locals {
        assert_eq!(resolver.resolve(ip), GeoHit::local(), "LOCAL: {ip}");
    }
    assert_eq!(touches_of(&touches, v4([192, 168, 1, 50])), 0);
    assert_eq!(resolver.cache_len(), 0, "LOCAL must not enter the cache");
}

/// The E15 §6 render mode (b): GEO-OFFLINE — `Missing` status, honest empty
/// hits for public endpoints, LOCAL short-circuit still fires, empty hits
/// are cached (the DB is static per process).
#[test]
fn offline_resolver_answers_missing_and_local() {
    let mut resolver = GeoResolver::offline();
    assert_eq!(resolver.status(), &GeoStatus::Missing);
    let us = v4([162, 159, 130, 233]); // discord US — a table row
    assert_eq!(
        resolver.resolve(us),
        GeoHit::unknown(),
        "GEO-OFFLINE degrades to —, never a fake cc"
    );
    assert_eq!(resolver.cache_len(), 1);
    assert_eq!(resolver.resolve(us), GeoHit::unknown());
    assert_eq!(resolver.cache_len(), 1, "empty hits are cached too");
    assert_eq!(resolver.resolve(v4([192, 168, 1, 50])), GeoHit::local());
    assert_eq!(resolver.cache_len(), 1);
}

/// The E15 §6 render mode (a) / r2 ledger contract: every public remote
/// endpoint resolves to its r2 `CC` (country-only — the default lens DB
/// has no city columns), and the unresolved TEST-NET-3 row is an honest
/// miss. Byte-stable across repeated resolves.
#[test]
fn mock_table_matches_r2_ledger() {
    let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
    assert_eq!(
        resolver.status(),
        &GeoStatus::Loaded {
            db: GeoDbKind::Country
        }
    );
    let expected: [([u8; 4], &str); 11] = [
        ([162, 159, 130, 233], "US"), // discord
        ([158, 175, 128, 96], "DE"),
        ([141, 193, 213, 21], "JP"),
        ([139, 180, 14, 8], "SG"),
        ([151, 101, 65, 69], "US"), // firefox
        ([189, 7, 194, 23], "BR"),
        ([51, 140, 109, 22], "GB"),
        ([35, 180, 44, 12], "FR"),
        ([151, 101, 2, 69], "US"), // the TIME_WAIT twin
        ([104, 18, 32, 7], "US"),  // node
        ([133, 11, 104, 22], "JP"),
    ];
    for (octets, cc) in expected {
        let hit = resolver.resolve(v4(octets));
        assert_eq!(hit.cc.as_deref(), Some(cc), "{octets:?}");
        assert!(!hit.local && hit.city.is_none() && hit.lat.is_none());
        // Byte-stable: a second resolve answers identically (LRU hit).
        assert_eq!(resolver.resolve(v4(octets)).cc.as_deref(), Some(cc));
    }
    // The §6 unresolved row: honest miss → `—`.
    assert_eq!(resolver.resolve(v4([203, 0, 113, 45])), GeoHit::unknown());
}

/// A DB miss is cached (§3.2 "the same endpoints recur every poll"): the
/// backend answers once per distinct address, no matter how often the
/// ledger re-renders it.
#[test]
fn db_miss_is_cached() {
    let (db, touches) = CountingGeoDb::new();
    let mut resolver = GeoResolver::with_backend(Box::new(db));
    let unresolved = v4([203, 0, 113, 45]);
    for _ in 0..5 {
        assert_eq!(resolver.resolve(unresolved), GeoHit::unknown());
    }
    assert_eq!(touches_of(&touches, unresolved), 1);
    assert_eq!(resolver.cache_len(), 1);
}

/// The §3.2 LRU contract: exact least-recently-used eviction at
/// [`GEO_CACHE_CAP`], and a cache hit bumps recency so a *different*
/// stale entry is evicted instead.
#[test]
fn lru_evicts_least_recently_used_at_cap() {
    // Overflow without re-touching: the first entry (stamp 1) is the LRU.
    let (db, touches) = CountingGeoDb::new();
    let mut resolver = GeoResolver::with_backend(Box::new(db));
    let us = v4([162, 159, 130, 233]);
    assert_eq!(resolver.resolve(us).cc.as_deref(), Some("US"));
    for i in 0..(GEO_CACHE_CAP as u128 - 1) {
        resolver.resolve(doc_v6(i));
    }
    assert_eq!(resolver.cache_len(), GEO_CACHE_CAP);
    resolver.resolve(doc_v6(GEO_CACHE_CAP as u128)); // one past the cap
    assert_eq!(resolver.cache_len(), GEO_CACHE_CAP);
    resolver.resolve(us); // the evicted entry must hit the DB again
    assert_eq!(
        touches_of(&touches, us),
        2,
        "the untouched first entry was evicted"
    );

    // Re-touching the first entry before overflow spares it: the
    // next-oldest (the first filler) is evicted instead.
    let (db, touches) = CountingGeoDb::new();
    let mut resolver = GeoResolver::with_backend(Box::new(db));
    resolver.resolve(us); // stamp 1
    let first_filler = doc_v6(0);
    resolver.resolve(first_filler); // stamp 2
    assert_eq!(resolver.resolve(us).cc.as_deref(), Some("US")); // hit, stamp 3
    for i in 1..(GEO_CACHE_CAP as u128 - 1) {
        resolver.resolve(doc_v6(i));
    }
    assert_eq!(resolver.cache_len(), GEO_CACHE_CAP);
    // The overflow eviction spares the re-touched entry and takes the
    // next-oldest (the first filler) instead.
    resolver.resolve(doc_v6(GEO_CACHE_CAP as u128));
    assert_eq!(touches_of(&touches, us), 1, "the re-touched entry survived");
    assert_eq!(resolver.resolve(us).cc.as_deref(), Some("US"));
    assert_eq!(touches_of(&touches, us), 1, "served from the cache");
    resolver.resolve(first_filler); // … the evicted one hits the DB again
    assert_eq!(
        touches_of(&touches, first_filler),
        2,
        "the next-oldest was evicted, not the re-touched entry"
    );
}

/// [`GeoDbKind::from_database_type`] classification (E15 §3.1/§3.2 DB
/// landscape): city before country, case-insensitive, honest `Unknown`.
#[test]
fn db_kind_classification() {
    let cases = [
        ("GeoLite2-Country", GeoDbKind::Country),
        ("GeoLite2-City", GeoDbKind::City),
        ("GeoIP2-City", GeoDbKind::City),
        ("DB-IP Lite Country", GeoDbKind::Country),
        ("GEO-LITE2-COUNTRY", GeoDbKind::Country),
        ("GeoLite2-ASN", GeoDbKind::Unknown),
        ("", GeoDbKind::Unknown),
    ];
    for (database_type, expected) in cases {
        assert_eq!(
            GeoDbKind::from_database_type(database_type),
            expected,
            "{database_type}"
        );
    }
}

/// A broken explicit path degrades to [`GeoStatus::Error`] — the ledger
/// stays live, only the geo column degrades (§3.4).
#[test]
fn broken_path_degrades_to_error_status() {
    let mut resolver = GeoResolver::open_path(std::path::Path::new("/nonexistent/geo.mmdb"));
    match resolver.status() {
        GeoStatus::Error(message) => {
            assert!(
                message.contains("geo.mmdb"),
                "message names the path: {message}"
            );
        }
        other => panic!("expected Error, got {other:?}"),
    }
    // The resolver still answers: LOCAL fires, public endpoints are honest
    // misses (never a fake cc, never a panic).
    assert_eq!(resolver.resolve(v4([10, 0, 0, 1])), GeoHit::local());
    assert_eq!(
        resolver.resolve(v4([162, 159, 130, 233])),
        GeoHit::unknown()
    );
}
