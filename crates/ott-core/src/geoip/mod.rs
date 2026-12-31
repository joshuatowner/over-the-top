//! GN2: offline-first GeoIP lookup (E15 §3) — the country lens over the
//! GN1 socket table.
//!
//! Contract per `06_global_network/FEASIBILITY.md` §3/§5 and the
//! `06_global_network_r2` reference renders (`GEO LOADED` header chip,
//! `REMOTE COUNTRIES` tally, the `CC` ledger column):
//!
//! - **Offline-first DB resolution (E15 §3.2, T6a):** [`GeoResolver::auto`]
//!   scans the user drop dir `~/.local/share/over-the-top/geoip/` for a
//!   `*.mmdb` first, then falls back to the release-bundled DB next to the
//!   executable (`bundled_path_for`); an explicit path hook exists for the
//!   future `geoip_mmdb_path` setting. No DB anywhere →
//!   [`GeoStatus::Missing`] → the UI's dim `GEO-OFFLINE` chip (§3.4: missing
//!   data ≠ critical, never red).
//! - **Zero network geolocation calls (E15 §3.3, non-negotiable):**
//!   [`maxminddb`] is a local binary-search reader; remote IPs never leave
//!   the machine, and the endpoint list stays in-memory only.
//! - **One-click DB install (PA9, T6a):** [`GeoIpDownloader`] fetches the
//!   permissively licensed DB-IP Lite City file (CC BY 4.0, no account)
//!   with a single static-URL GET — the download carries no user/remote IP
//!   addresses, so the zero-network-lookup guarantee above holds — and
//!   installs it atomically into the same drop directory.
//! - **LOCAL short-circuit (§3.3):** RFC1918/loopback/CGNAT/link-local/
//!   broadcast resolve to [`GeoHit::local`] **without touching the DB** —
//!   see [`is_local_ip`].
//! - **Dynamic home location (NC4):** [`HomeLocator`] discovers the
//!   host's *own* public IP once (3 s GET of the ipify echo endpoint,
//!   cached in memory) and resolves it through the same local DB — the
//!   GET carries no user/remote address, so the zero-network-lookup
//!   guarantee above holds; every failure degrades to `None` silently.
//! - **LRU cache (§3.2):** `raddr → GeoHit`, cap [`GEO_CACHE_CAP`] (4096),
//!   because the same endpoints recur every poll. Misses are cached too —
//!   the DB is static per process, so a re-lookup would answer identically.
//! - **Per-field, not per-view (E15 §3.4/E10 pattern):** one missing DB
//!   degrades the geo column + the map lens; the ledger stays fully live.
//!   A Country DB has no city/lat/lon — those fields are honestly `None`.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`. The GN3 ledger and
//! the GN4/GN5 map lenses consume [`GeoResolver::resolve`] over
//! [`SocketRow`](crate::net_sockets::SocketRow) remotes; the interface-level
//! [`NetworkSnapshot`](crate::network::NetworkSnapshot) stays untouched.

mod download;
mod home_ip;
mod local;
mod mmdb;
mod mock;

pub use download::{
    default_fetch, install_payload, DbFetch, DbPayload, DbSource, DownloadStatus, GeoIpDownloader,
    DB_FILE_NAME, DB_IP_ATTRIBUTION,
};
pub use home_ip::{
    public_ip_fetch, HomeIpState, HomeLocator, PublicIpFetch, PublicIpProbe, PUBLIC_IP_URL,
};
pub use local::is_local_ip;
pub use mmdb::{discover_mmdb, geoip_data_dir, MmdbGeoDb};

use mmdb::bundled_path_for;
pub use mock::MockGeoDb;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;

/// LRU cap for the resolve cache (E15 §3.2: "raddr → GeoHit, cap ~4096").
pub const GEO_CACHE_CAP: usize = 4096;

/// One endpoint's geo answer (E15 §5 `GeoHit` sketch).
///
/// Every field is `Option` — a Country DB fills `cc` only; a City DB adds
/// `city`/`lat`/`lon`; the LOCAL short-circuit fills nothing but `local`.
/// The ledger renders `None` as `—` and `local` as the `LOCAL` sentinel
/// (the r2 `REMOTE COUNTRIES` tally keys).
#[derive(Debug, Clone, PartialEq)]
pub struct GeoHit {
    /// ISO 3166-1 alpha-2 country code (`"US"`, `"DE"`, …), as the DB
    /// stores it; `None` = no record / GEO-OFFLINE.
    pub cc: Option<String>,
    /// City name (English), City DBs only.
    pub city: Option<String>,
    /// Approximate latitude (City DBs only; f32 per the E15 §5 sketch).
    pub lat: Option<f32>,
    /// Approximate longitude (City DBs only).
    pub lon: Option<f32>,
    /// True for the LOCAL short-circuit hit (§3.3) — the DB was never
    /// touched, so every data field is `None` by construction.
    pub local: bool,
}

impl GeoHit {
    /// The LOCAL short-circuit hit: private/loopback/reserved (E15 §3.3).
    pub fn local() -> Self {
        Self::empty_with_local(true)
    }

    /// The honest empty hit: no DB record, or GEO-OFFLINE — the ledger's
    /// `—` column (E15 §3.4: per-field degrade, never per-view).
    pub fn unknown() -> Self {
        Self::empty_with_local(false)
    }

    fn empty_with_local(local: bool) -> Self {
        Self {
            cc: None,
            city: None,
            lat: None,
            lon: None,
            local,
        }
    }
}

/// Which database is loaded (E15 §5 `GeoStatus`'s payload; the attribution
/// string + the `GEO · <KIND>` chrome read it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeoDbKind {
    /// GeoLite2-Country / DB-IP Lite Country — the E15 §3.2 default lens.
    Country,
    /// GeoLite2-City / GeoIP2-City — adds city names + dot placement.
    City,
    /// Anything else (ASN DBs, hand-rolled files, unusual naming).
    Unknown,
}

impl GeoDbKind {
    /// Classify a MaxMind `database_type` metadata string
    /// (case-insensitive substring; `"GeoLite2-City"` → [`GeoDbKind::City`],
    /// `"GeoLite2-Country"` → [`GeoDbKind::Country`], else `Unknown`).
    pub fn from_database_type(database_type: &str) -> Self {
        let t = database_type.to_ascii_lowercase();
        if t.contains("city") {
            Self::City
        } else if t.contains("country") {
            Self::Country
        } else {
            Self::Unknown
        }
    }
}

/// Load-state of the geo layer (E15 §5 `GeoStatus` sketch). The UI maps
/// `Missing`/`Error` onto the dim `GEO-OFFLINE` chip — §3.4: missing data
/// is not critical, never `#c40606`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeoStatus {
    /// A user-supplied MMDB is loaded and serving lookups.
    Loaded { db: GeoDbKind },
    /// No DB found in the drop directory — the GEO-OFFLINE mode (E15 §6 b).
    Missing,
    /// A DB was found but could not be opened (corrupt/truncated file).
    Error(String),
}

/// A geo database backend (GN2 seam — the same trait shape as
/// [`SocketProvider`](crate::net_sockets::SocketProvider)/
/// [`SmartBackend`](crate::disk_smart::SmartBackend)): the real
/// [`MmdbGeoDb`] plus the deterministic [`MockGeoDb`] for tests and the
/// GN3–GN7 renders.
///
/// Implementations must be cheap enough for a 1–2 Hz poll tick over a
/// ~18-row table (µs binary search + LRU hits); blocking work belongs on
/// the caller's thread.
pub trait GeoDb: Send {
    /// The geo answer for `ip`; `None` = the DB has no record for it (the
    /// resolver caches the honest empty hit — §3.4 per-field degrade).
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit>;

    /// Which database this is (status + attribution reporting).
    fn db_kind(&self) -> GeoDbKind;
}

/// The resolver: LOCAL short-circuit → LRU cache → backend (E15 §3).
///
/// Single-sampler-thread by contract (the GN6 surface drives it at the
/// 1–2 Hz cadence of §2.5); `resolve` takes `&mut self` for the cache.
/// Construct with [`GeoResolver::auto`] (drop-dir scan),
/// [`GeoResolver::open_path`] (explicit path / future config hook),
/// [`GeoResolver::with_backend`] (mock/test seam) or
/// [`GeoResolver::offline`] (GEO-OFFLINE).
pub struct GeoResolver {
    backend: Option<Box<dyn GeoDb>>,
    status: GeoStatus,
    cache: ResolveCache,
}

impl std::fmt::Debug for GeoResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeoResolver")
            .field("status", &self.status)
            .field("backend", &self.backend.is_some())
            .field("cache_len", &self.cache.len())
            .finish()
    }
}

impl GeoResolver {
    /// Auto-detect (E15 §3.2, T6a): scan the user drop dir
    /// `~/.local/share/over-the-top/geoip/` for an MMDB first, then fall
    /// back to the release-bundled DB next to the executable
    /// (`bundled_path_for`); `Missing` when neither holds a `*.mmdb` (the
    /// honest dev-build state). The drop dir always wins — a user-installed
    /// DB supersedes the bundle.
    pub fn auto() -> Self {
        if let Some(dir) = geoip_data_dir() {
            if let Some(path) = discover_mmdb(&dir) {
                return Self::open_path(&path);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(path) = bundled_path_for(&exe) {
                return Self::open_path(&path);
            }
        }
        Self::offline()
    }

    /// Scan an explicit drop directory (PA10: the hot-reload seam — the
    /// provider re-runs this after a one-click install lands, and the
    /// unit tests pin it against a temp fixture dir).
    pub fn from_dir(dir: &Path) -> Self {
        match discover_mmdb(dir) {
            Some(path) => Self::open_path(&path),
            None => Self::offline(),
        }
    }

    /// Open one explicit MMDB path (the future `geoip_mmdb_path` setting
    /// hook, E15 §3.2). A broken file degrades to
    /// [`GeoStatus::Error`] — the ledger stays live (§3.4).
    pub fn open_path(path: &Path) -> Self {
        match MmdbGeoDb::open(path) {
            Ok(db) => Self::with_backend(Box::new(db)),
            Err(message) => Self {
                backend: None,
                status: GeoStatus::Error(message),
                cache: ResolveCache::new(),
            },
        }
    }

    /// Build over an explicit backend (the [`MockGeoDb`] seam for tests
    /// and the GN3–GN7 GEO LOADED renders).
    pub fn with_backend(backend: Box<dyn GeoDb>) -> Self {
        let status = GeoStatus::Loaded {
            db: backend.db_kind(),
        };
        Self {
            backend: Some(backend),
            status,
            cache: ResolveCache::new(),
        }
    }

    /// The GEO-OFFLINE resolver (E15 §6 render mode b): no backend,
    /// [`GeoStatus::Missing`]; every non-local answer is the honest empty
    /// hit while LOCAL short-circuits still fire.
    pub fn offline() -> Self {
        Self {
            backend: None,
            status: GeoStatus::Missing,
            cache: ResolveCache::new(),
        }
    }

    /// Current load state (the `GEO LOADED` / `GEO-OFFLINE` chip input).
    pub fn status(&self) -> &GeoStatus {
        &self.status
    }

    /// Resolve one endpoint (the GN3 ledger / GN4–GN5 map input).
    ///
    /// Order per E15 §3: LOCAL short-circuit (never touches the DB or the
    /// cache) → LRU hit → backend lookup (misses cached as the honest
    /// empty hit — the DB is static per process).
    pub fn resolve(&mut self, ip: IpAddr) -> GeoHit {
        if is_local_ip(ip) {
            return GeoHit::local();
        }
        if let Some(hit) = self.cache.get(ip) {
            return hit;
        }
        let hit = match &self.backend {
            Some(db) => db.lookup(ip).unwrap_or_else(GeoHit::unknown),
            None => GeoHit::unknown(),
        };
        self.cache.insert(ip, hit.clone());
        hit
    }

    /// Cached-entry count (test seam for the LRU contract).
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }
}

/// One cache slot: the hit + its last-used clock stamp.
#[derive(Debug, Clone)]
struct CacheEntry {
    hit: GeoHit,
    last_used: u64,
}

/// The §3.2 LRU: exact last-used eviction via a monotonic clock stamp.
/// Eviction scans for the minimum stamp — O(cap) but only on a *new*
/// endpoint once full (~4096 comparisons, negligible next to a DB hit,
/// and it keeps the LRU exact without a linked list).
#[derive(Debug)]
struct ResolveCache {
    entries: HashMap<IpAddr, CacheEntry>,
    clock: u64,
}

impl ResolveCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            clock: 0,
        }
    }

    /// Bump `ip`'s recency and return its hit.
    fn get(&mut self, ip: IpAddr) -> Option<GeoHit> {
        let entry = self.entries.get_mut(&ip)?;
        self.clock += 1;
        entry.last_used = self.clock;
        Some(entry.hit.clone())
    }

    /// Insert `hit`, evicting the least-recently-used entry when full.
    /// Callers insert on cache misses only, so the map never grows past
    /// [`GEO_CACHE_CAP`].
    fn insert(&mut self, ip: IpAddr, hit: GeoHit) {
        if self.entries.len() >= GEO_CACHE_CAP {
            self.evict_lru();
        }
        self.clock += 1;
        self.entries.insert(
            ip,
            CacheEntry {
                hit,
                last_used: self.clock,
            },
        );
    }

    fn evict_lru(&mut self) {
        let oldest = self
            .entries
            .iter()
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(ip, _)| *ip);
        if let Some(oldest) = oldest {
            self.entries.remove(&oldest);
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod home_ip_tests;
#[cfg(test)]
mod mmdb_tests;
#[cfg(test)]
mod tests;
