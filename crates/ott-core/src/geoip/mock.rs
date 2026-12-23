//! GN2 deterministic mock (E15 §6 — the `06_global_network_r2` ledger
//! contract): the exact remote→country mapping the r2 endpoint ledger and
//! its `REMOTE COUNTRIES` tally (US 3 · JP 2 · DE 1 · GB 1 · FR 1 · SG 1 ·
//! BR 1 · LOCAL 1 · — 1 over the 12 EST rows) render.
//!
//! The mock is **country-only** (E15 §3.2: GeoLite2-Country is the default
//! lens DB — no city/lat/lon columns), byte-stable, and stateless. The r2
//! footer's honesty line ("GeoIP: offline GeoLite2-Country (MaxMind, CC
//! BY-SA) · zero network geolocation calls") is what this table stands in
//! for: GN3–GN7 renders pair it with
//! [`GeoResolver::with_backend`](super::GeoResolver::with_backend) for the
//! GEO LOADED mode and [`GeoResolver::offline`](super::GeoResolver::offline)
//! for the GEO-OFFLINE mode (E15 §6 render modes a/b).
//!
//! LOCAL rows (the §6 `192.168.1.50` peer and the dhclient broadcast) are
//! **not** in the table — the [`is_local_ip`](super::is_local_ip)
//! short-circuit answers them without the DB, exactly as the real path does.
//! The unresolved `203.0.113.45` (TEST-NET-3) row is absent too: an honest
//! DB miss renders `—` like the real GEO-OFFLINE column.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};

use super::{GeoDb, GeoDbKind, GeoHit};

/// Deterministic [`GeoDb`] over the r2 §6 country table.
#[derive(Debug, Clone, Copy)]
pub struct MockGeoDb;

impl MockGeoDb {
    /// The E15 §6 / r2 remote→country contract (11 public endpoints).
    pub fn standard() -> Self {
        Self
    }

    /// The raw table (test seam + the GN3 `per_country` tally fixture).
    pub fn table() -> BTreeMap<IpAddr, &'static str> {
        let mut table = BTreeMap::new();
        for (octets, cc) in COUNTRY_TABLE {
            table.insert(IpAddr::V4(Ipv4Addr::from(octets)), cc);
        }
        table
    }
}

impl GeoDb for MockGeoDb {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        let cc = COUNTRY_TABLE
            .iter()
            .find(|(octets, _)| IpAddr::V4(Ipv4Addr::from(*octets)) == ip)
            .map(|(_, cc)| *cc)?;
        Some(GeoHit {
            cc: Some(cc.to_owned()),
            city: None,
            lat: None,
            lon: None,
            local: false,
        })
    }

    fn db_kind(&self) -> GeoDbKind {
        // The mock stands in for the E15 §3.2 default lens DB.
        GeoDbKind::Country
    }
}

/// The r2 ledger's remote→CC pairs, ledger order (the lookup is a linear
/// scan over 11 rows — the same "same endpoints recur every poll" premise
/// the LRU cache is built on; a BTreeMap would be premature).
const COUNTRY_TABLE: [([u8; 4], &str); 11] = [
    // discord — the US · DE · JP · SG story.
    ([162, 159, 130, 233], "US"),
    ([158, 175, 128, 96], "DE"),
    ([141, 193, 213, 21], "JP"),
    ([139, 180, 14, 8], "SG"),
    // firefox — US · BR · GB · FR (+ the 151.101.2.69 TIME_WAIT twin).
    ([151, 101, 65, 69], "US"),
    ([189, 7, 194, 23], "BR"),
    ([51, 140, 109, 22], "GB"),
    ([35, 180, 44, 12], "FR"),
    ([151, 101, 2, 69], "US"),
    // node — US · JP.
    ([104, 18, 32, 7], "US"),
    ([133, 11, 104, 22], "JP"),
];
