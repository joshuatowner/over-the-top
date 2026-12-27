//! GN2: the real MMDB backend + the DB discovery rules (E15 §3.2/§3.3,
//! T6a city-priority + bundled fallback).
//!
//! - **Drop dir first, bundled second:** [`GeoResolver::auto`] scans the
//!   user drop dir `~/.local/share/over-the-top/geoip/` (the `directories`
//!   data dir for `over-the-top`, the same root as the config module's
//!   `config.toml`) and falls back to the release-bundled DB found next to
//!   the executable ([`bundled_candidates`]: `../share/over-the-top/geoip`
//!   on Linux, `../Resources/geoip` inside a macOS `.app`, `geoip\` beside
//!   the exe on Windows). An explicit path hook exists for the future
//!   `geoip_mmdb_path` setting ([`MmdbGeoDb::open`]/
//!   [`GeoResolver::open_path`], E15 §3.2).
//! - **Zero network calls** (E15 §3.3, non-negotiable): `maxminddb` is a
//!   local binary-search reader; no socket is ever opened by this module.
//!   Remote IPs never leave the machine.
//! - **`mmap`, not a heap copy (T6a):** the DB is read once and memory-mapped
//!   (`Reader::open_mmap`), so the ~127 MB City DB costs page-cache RSS, not
//!   a private allocation. The `unsafe` contract — *the file must not change
//!   under the mapping* — is upheld by the two update protocols documented
//!   on [`MmdbGeoDb::open`].
//! - **City over country (T6a):** [`discover_mmdb`] prefers a `city` DB over
//!   a `country` one — City strictly contains Country (same `country.iso_code`
//!   rows plus `city.names.en` + `location`), so the richer lens is never a
//!   downgrade.
//! - **Per-field degrade (E15 §3.4/E10 rule 1):** a missing `country`,
//!   `city.names.en` or `location` path yields `None` for that field only —
//!   never a per-view failure. A Country DB simply has no city columns.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use super::{GeoDb, GeoDbKind, GeoHit};

/// The MMDB backend (E15 §3.2, T6a): one `maxminddb::Reader` over a
/// memory-mapped DB file, opened once and reused for every resolve (µs-scale
/// binary search; the [`GeoResolver`](super::GeoResolver) LRU sits in front
/// of it because the same endpoints recur every poll).
pub struct MmdbGeoDb {
    reader: maxminddb::Reader<maxminddb::Mmap>,
}

impl MmdbGeoDb {
    /// Open an MMDB file (user drop dir or release bundle) memory-mapped.
    ///
    /// Errors (missing/corrupt/truncated) become the
    /// [`GeoStatus::Error`](super::GeoStatus::Error) string — the ledger
    /// keeps rendering, only the geo column degrades (§3.4).
    ///
    /// # Safety invariant of `open_mmap`
    ///
    /// The mapped file must not change under the mapping. Both DB sources
    /// uphold that:
    ///
    /// - **Bundled DB** (T6c packaging): shipped read-only inside the
    ///   release payload — nothing in the app ever writes it.
    /// - **User-dir updates** (the one-click install): [`install_payload`]
    ///   swaps the file with `fs::rename`. On POSIX the rename lands a *new
    ///   inode* — this mapping keeps reading the old generation until the
    ///   resolver is rebuilt, and the next open sees the new file. On
    ///   Windows a replace is refused while a user-mapped section is open
    ///   (`ERROR_USER_MAPPED_FILE`), so the update protocol is
    ///   **drop-before-replace**: the resolver's reload drops the old
    ///   backend (unmapping it) before the next install can land; a refused
    ///   rename surfaces as an honest [`DownloadStatus::Failed`]
    ///   ([`DownloadStatus`](super::DownloadStatus)) and retries clean once
    ///   the old mapping is gone.
    pub fn open(path: &Path) -> Result<Self, String> {
        // SAFETY: see the invariant note above — the bundled DB is
        // read-only and user-dir swaps go through rename (new inode on
        // POSIX) or drop-before-replace (Windows).
        let reader = unsafe { maxminddb::Reader::open_mmap(path) }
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
    result: &maxminddb::LookupResult<'_, maxminddb::Mmap>,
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

/// Pick the MMDB to load from a drop directory (E15 §3.2, T6a): `*.mmdb`
/// files (case-insensitive suffix), deterministic preference — name
/// containing `city` first (strictly richer: City carries every Country row
/// plus `city.names.en` + `location`), then `country`, then alphabetical.
/// Ties and junk (subdirectories, other suffixes) are ignored; `None` =
/// [`GeoStatus::Missing`](super::GeoStatus::Missing).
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
    by_name("city")
        .or_else(|| by_name("country"))
        .or_else(|| candidates.into_iter().next())
}

/// The release-bundled geoip candidate directories for an executable path
/// (T6a, pure + host-agnostic so the packaging layout is testable anywhere):
///
/// - `../share/over-the-top/geoip` — Linux `.deb`/`.AppImage` (exe in
///   `usr/bin`, data in `usr/share/over-the-top`).
/// - `../Resources/geoip` — macOS `.dmg` (exe in `Contents/MacOS`, data in
///   `Contents/Resources`).
/// - `geoip` — Windows `.msi` (WiX lays `geoip\dbip-city-lite.mmdb` beside
///   the exe).
///
/// Only one exists per install target; [`bundled_path_for`] takes the first
/// hit in this order.
pub(super) fn bundled_candidates(exe: &Path) -> Vec<PathBuf> {
    let Some(bin_dir) = exe.parent() else {
        return Vec::new();
    };
    vec![
        bin_dir.join("../share/over-the-top/geoip"),
        bin_dir.join("../Resources/geoip"),
        bin_dir.join("geoip"),
    ]
}

/// Resolve the bundled MMDB for the running executable (T6a): scan
/// [`bundled_candidates`] in order, first directory holding a discoverable
/// `*.mmdb` wins (via the same [`discover_mmdb`] rules as the drop dir).
/// `None` = no bundled DB (a dev build, or pre-T6c packaging).
/// `pub(super)`: the pure `exe`-parameterized core is pinned by
/// `mmdb_tests`; `GeoResolver::auto` is the only production caller.
pub(super) fn bundled_path_for(exe: &Path) -> Option<PathBuf> {
    bundled_candidates(exe)
        .into_iter()
        .find_map(|dir| discover_mmdb(&dir))
}
