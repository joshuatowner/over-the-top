//! GN2: the real MMDB backend + the user-supplied-DB discovery rules
//! (E15 §3.2/§3.3).
//!
//! - **Ship without any DB** (the eDEX-UI lesson, E15 §2.2): the app never
//!   downloads or bundles a database. The user drops a `*.mmdb` into
//!   `~/.local/share/over-the-top/geoip/` (the `directories` data dir for
//!   `over-the-top`, the same root as the config module's `config.toml`),
//!   or points an explicit path at one (the future `geoip_mmdb_path`
//!   setting hook — [`MmdbGeoDb::open`]/[`GeoResolver::open_path`], E15 §3.2).
//! - **Zero network calls** (E15 §3.3, non-negotiable): `maxminddb` is a
//!   local binary-search reader over an owned `Vec<u8>`; no socket is ever
//!   opened by this module. Remote IPs never leave the machine.
//! - **Whole-file read, not mmap:** the `mmap` feature's `open_mmap` is
//!   `unsafe` and its "file must not change under the mapping" contract is
//!   a footgun for a user-swappable DB file; the safe ~9 MB Country-DB read
//!   is inside E15 §5's resident budget anyway.
//! - **Per-field degrade (E15 §3.4/E10 rule 1):** a missing `country`,
//!   `city.names.en` or `location` path yields `None` for that field only —
//!   never a per-view failure. A Country DB simply has no city columns.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use super::{GeoDb, GeoDbKind, GeoHit};

/// The user-supplied MMDB backend (E15 §3.2): one `maxminddb::Reader` over
/// an owned buffer, opened once and reused for every resolve (µs-scale
/// binary search; the [`GeoResolver`](super::GeoResolver) LRU sits in front
/// of it because the same endpoints recur every poll).
pub struct MmdbGeoDb {
    reader: maxminddb::Reader<Vec<u8>>,
}

impl MmdbGeoDb {
    /// Open a user-supplied MMDB file. Errors (missing/corrupt/truncated)
    /// become the [`GeoStatus::Error`](super::GeoStatus::Error) string —
    /// the ledger keeps rendering, only the geo column degrades (§3.4).
    pub fn open(path: &Path) -> Result<Self, String> {
        let reader = maxminddb::Reader::open_readfile(path)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        Ok(Self { reader })
    }

    /// The MaxMind `database_type` metadata string (attribution + kind).
    pub fn database_type(&self) -> &str {
        &self.reader.metadata().database_type
    }
}

impl GeoDb for MmdbGeoDb {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        // E10 rule 1: a decode failure degrades this field, never panics.
        let result = self.reader.lookup(ip).ok()?;
        if !result.has_data() {
            // Honest miss: the tree fell off a not-found terminal — the
            // DB has no record for this address (§3.4: renders `—`).
            return None;
        }
        let cc: Option<String> = result
            .decode_path(&maxminddb::path!["country", "iso_code"])
            .ok()
            .flatten();
        let city: Option<String> = result
            .decode_path(&maxminddb::path!["city", "names", "en"])
            .ok()
            .flatten();
        // The crate's own `city::Location` types coordinates as f64; E15 §5's
        // `GeoHit` stores f32 — cast at the boundary.
        let lat = decode_f64_path(&result, &maxminddb::path!["location", "latitude"]);
        let lon = decode_f64_path(&result, &maxminddb::path!["location", "longitude"]);
        Some(GeoHit {
            cc,
            city,
            lat,
            lon,
            local: false,
        })
    }

    fn db_kind(&self) -> GeoDbKind {
        GeoDbKind::from_database_type(self.database_type())
    }
}

/// Decode one f64-valued path, degrading to `None` on any miss/error and
/// casting to the f32 [`GeoHit`] stores (E15 §5).
fn decode_f64_path(
    result: &maxminddb::LookupResult<'_, Vec<u8>>,
    path: &[maxminddb::PathElement<'_>],
) -> Option<f32> {
    result
        .decode_path::<f64>(path)
        .ok()
        .flatten()
        .map(|v| v as f32)
}

/// The geoip drop directory: `~/.local/share/over-the-top/geoip/` on Linux
/// (E15 §3.2 — the `directories` data dir for the `over-the-top` project,
/// the same root `config::Config::default_config_path` uses). `None` when
/// the platform cannot determine a home directory.
pub fn geoip_data_dir() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "over-the-top")?;
    Some(dirs.data_dir().join("geoip"))
}

/// Pick the MMDB to load from a drop directory (E15 §3.2): `*.mmdb` files
/// (case-insensitive suffix), deterministic preference —
/// name containing `country` first (the default lens DB), then `city`,
/// then alphabetical. Ties and junk (subdirectories, other suffixes) are
/// ignored; `None` = [`GeoStatus::Missing`](super::GeoStatus::Missing).
pub fn discover_mmdb(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("mmdb"))
                    .unwrap_or(false)
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.sort();
    let by_name = |needle: &str| {
        candidates
            .iter()
            .find(|p| {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase().contains(needle))
                    .unwrap_or(false)
            })
            .cloned()
    };
    by_name("country")
        .or_else(|| by_name("city"))
        .or_else(|| candidates.into_iter().next())
}
