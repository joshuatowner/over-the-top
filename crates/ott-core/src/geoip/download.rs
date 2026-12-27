//! PA9: the one-click GeoIP DB downloader — the DB-IP Lite City drop.
//!
//! User feedback that started this task: *"manual `.mmdb` setup is
//! untenable"*. E15 §3.2's drop-a-file contract stays intact; this module
//! only makes the file obtainable with one click:
//!
//! - **Source audit (permissive + no account):** the downloaded default is
//!   **DB-IP Lite City** (T6a — strictly richer than the Country file: same
//!   CC BY 4.0 country rows plus city names + coordinates) — CC BY 4.0
//!   (pure attribution, no ShareAlike), no account/registration, official
//!   `download.db-ip.com` endpoint, monthly releases (~60 MB gzipped,
//!   ~127 MB decompressed).
//!   Rejected: `sapics/ip-location-db` (third-party mirror whose GeoLite2
//!   half is MaxMind-EULA, not permissive), IPinfo Lite (token-gated
//!   download + CC BY-**SA** 4.0), ip-api static (no supported
//!   downloadable database).
//! - **Privacy guarantee preserved (E15 §3.3):** the download is a single
//!   static-file GET — the [`DbFetch`] seam's signature carries no IP
//!   argument, so a user/remote address can never reach the wire. Lookups
//!   stay 100% local ([`MmdbGeoDb`](super::MmdbGeoDb)); the DB file is
//!   data, not a lookup call.
//! - **Atomic install:** bytes land in a sibling `.part` temp file, pass
//!   `maxminddb::Reader::open_readfile` + `verify()` **before** the live
//!   file is replaced via `fs::rename` (same directory → atomic on POSIX).
//!   Any failure removes the temp file; the existing DB at the target (if
//!   any) is never touched. T6a/mmap note: on POSIX the rename swaps in a
//!   *new inode*, so any live mapping of the old generation keeps reading
//!   valid bytes until the resolver is rebuilt; on Windows a replace is
//!   refused while the old DB is memory-mapped (`ERROR_USER_MAPPED_FILE`),
//!   so the update protocol is drop-before-replace — the resolver reload
//!   drops the old backend first, and a refused rename surfaces as an
//!   honest [`DownloadStatus::Failed`] (see [`MmdbGeoDb::open`]).
//! - **Background thread + [`DownloadStatus`]:** [`GeoIpDownloader::start`]
//!   spawns one thread; the UI polls [`GeoIpDownloader::status`] and
//!   hot-reloads the resolver on [`DownloadStatus::Ready`] (PA10 wires
//!   that up).

use std::borrow::Cow;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;

use super::geoip_data_dir;

/// Attribution string for the UI (the Settings GEOIP row footnote; T6b
/// extends the full CC BY 4.0 credit across the Global Network surfaces).
pub const DB_IP_ATTRIBUTION: &str = "DB-IP Lite · CC BY 4.0";

/// The installed file's name in the drop dir — contains `city` so
/// [`discover_mmdb`](super::discover_mmdb) prefers it (T6a: City over
/// Country), and is stable so a re-download (the UPDATE path) replaces the
/// same file in place.
pub const DB_FILE_NAME: &str = "dbip-city-lite.mmdb";

/// Official DB-IP free-download endpoint base (month-stamped files).
/// `pub(super)`: pinned by `download_tests`.
pub(super) const DB_IP_FREE_BASE: &str = "https://download.db-ip.com/free/dbip-city-lite-";

/// Polite, self-identifying user agent.
const USER_AGENT: &str = concat!("over-the-top/", env!("CARGO_PKG_VERSION"));

/// TCP+TLS connect budget.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Request budget: in reqwest's blocking client this covers the whole
/// request **and** every body `read` (each `Response::read` call is
/// wrapped in this timeout), so a wedged connection dies instead of
/// hanging the downloader thread forever (~60 MB on a slow link).
const TOTAL_TIMEOUT: Duration = Duration::from_secs(300);
/// Streaming chunk size.
const FETCH_CHUNK: usize = 64 * 1024;
/// Cap on the `content-length`-driven pre-allocation — a broken or
/// malicious header must not ask for an absurd reservation (T6a: the real
/// DB-IP Lite City file is ~60 MB gzipped; 128 MiB keeps the generous
/// headroom the Country-era 64 MiB cap gave its ~4 MB file).
const MAX_PREALLOC: u64 = 128 * 1024 * 1024;
/// HTTP 404 — the month-fallback absorbs it (DB-IP publishes around the 1st).
const HTTP_NOT_FOUND: u16 = 404;

/// The download lifecycle (PA9 spec): the UI maps these onto the
/// `GEO-OFFLINE` empty-state button states (PA10 wires that up).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadStatus {
    /// Nothing started yet.
    Idle,
    /// Streaming the DB file; `bytes` = wire bytes so far, `total` = the
    /// announced `content-length` when the server provides one.
    Downloading { bytes: u64, total: Option<u64> },
    /// Bytes landed in the temp file; verification and the atomic rename
    /// are running.
    Verifying,
    /// The DB is installed and verified — hot-reload the resolver now.
    Ready,
    /// Any stage failed (offline, 404, corrupt bytes…); the previous DB
    /// (if any) is untouched. The message is UI-ready.
    Failed(String),
}

/// The downloaded bytes as served + whether they need a gzip decode (the
/// DB-IP free file is `.mmdb.gz`; a plain mirror would set
/// `gzipped: false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbPayload {
    /// Raw bytes exactly as the server sent them.
    pub bytes: Vec<u8>,
    /// True when `bytes` is a gzip stream wrapping the MMDB.
    pub gzipped: bool,
}

/// The fetch seam (PA9 test hook): static URLs in, payload out, with
/// `(bytes so far, total if known)` progress as chunks land.
///
/// **The signature is the privacy guarantee** (E15 §3.3): a fetcher only
/// ever knows a static file URL — there is no IP argument to leak, so
/// downloading the DB can never send user/remote addresses anywhere.
pub type DbFetch =
    Arc<dyn Fn(&dyn Fn(u64, Option<u64>)) -> Result<DbPayload, String> + Send + Sync>;

/// The real fetcher: [`DbSource::db_ip_lite`] over reqwest's blocking
/// client (the same client family
/// [`ReqwestHttpProbe`](crate::probes::ReqwestHttpProbe) uses).
pub fn default_fetch() -> DbFetch {
    Arc::new(|progress| fetch_db_ip_lite(&DbSource::db_ip_lite(), progress))
}

/// The bundled DB source: month-stamped DB-IP Lite City `.mmdb.gz`
/// URLs, newest first — the previous month is the fallback for the first
/// days of a month, before DB-IP publishes the new release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbSource {
    /// Candidate URLs, tried in order.
    pub urls: Vec<String>,
}

impl DbSource {
    /// The default source: DB-IP Lite City (CC BY 4.0, no account).
    pub fn db_ip_lite() -> Self {
        let (year, month) = current_year_month();
        Self {
            urls: db_ip_lite_urls(year, month),
        }
    }
}

/// The two month-stamped candidates for `(year, month)` + the previous.
/// `pub(super)`: pinned by `download_tests`.
pub(super) fn db_ip_lite_urls(year: u32, month: u32) -> Vec<String> {
    let (py, pm) = previous_month(year, month);
    [(year, month), (py, pm)]
        .into_iter()
        .map(|(y, m)| format!("{DB_IP_FREE_BASE}{y:04}-{m:02}.mmdb.gz"))
        .collect()
}

/// The current UTC `(year, month)` — the DB-IP release stamp.
fn current_year_month() -> (u32, u32) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0);
    year_month_of(days as i64)
}

/// Epoch-days → proleptic-Gregorian `(year, month)` (Hinnant's
/// `civil_from_days`; the app only ever runs post-1970, so plain
/// division is exact floor division here). `pub(super)`: pinned by
/// `download_tests`.
pub(super) fn year_month_of(days: i64) -> (u32, u32) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year as u32, month as u32)
}

/// The month before `(year, month)` (wraps the year boundary).
/// `pub(super)`: pinned by `download_tests`.
pub(super) fn previous_month(year: u32, month: u32) -> (u32, u32) {
    if month > 1 {
        (year, month - 1)
    } else {
        (year - 1, 12)
    }
}

/// Per-candidate failure: [`FetchError::Missing`] is the 404 the
/// month-fallback absorbs; everything else is an honest error.
enum FetchError {
    /// HTTP 404 — this monthly release does not exist (yet).
    Missing(String),
    /// Any other failure (DNS/TLS/timeout/HTTP 5xx/body read).
    Other(String),
}

impl FetchError {
    fn message(&self) -> String {
        match self {
            Self::Missing(url) => format!("{url}: HTTP 404 (release not published)"),
            Self::Other(err) => err.clone(),
        }
    }
}

/// The real fetch: try each month-stamped candidate (newest first) over
/// one blocking client.
fn fetch_db_ip_lite(
    source: &DbSource,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<DbPayload, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TOTAL_TIMEOUT)
        .build()
        .map_err(|err| format!("http client: {err}"))?;
    let mut errors = Vec::with_capacity(source.urls.len());
    for url in &source.urls {
        match fetch_one(&client, url, progress) {
            Ok(payload) => return Ok(payload),
            Err(err) => errors.push(err),
        }
    }
    Err(fetch_failure_message(&errors))
}

/// Aggregate the candidate failures: an all-404 run means the monthly
/// release simply isn't out yet (retry after the 1st); anything else
/// reports the first honest error.
fn fetch_failure_message(errors: &[FetchError]) -> String {
    let all_missing = !errors.is_empty()
        && errors
            .iter()
            .all(|err| matches!(err, FetchError::Missing(_)));
    if all_missing {
        return "DB-IP has not published the current or previous monthly Lite release yet — try again after the 1st".to_string();
    }
    errors.first().map_or_else(
        || "no DB-IP candidate URLs".to_string(),
        FetchError::message,
    )
}

/// One candidate URL: GET → status gate → chunk-stream with progress.
fn fetch_one(
    client: &reqwest::blocking::Client,
    url: &str,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<DbPayload, FetchError> {
    let response = client
        .get(url)
        .send()
        .map_err(|err| FetchError::Other(format!("GET {url}: {err}")))?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(if status == HTTP_NOT_FOUND {
            FetchError::Missing(url.to_string())
        } else {
            FetchError::Other(format!("GET {url}: HTTP {status}"))
        });
    }
    let total = response.content_length();
    let mut body = response;
    let mut bytes = Vec::with_capacity(total.unwrap_or(0).min(MAX_PREALLOC) as usize);
    let mut chunk = [0u8; FETCH_CHUNK];
    let mut got = 0u64;
    loop {
        let read = body
            .read(&mut chunk)
            .map_err(|err| FetchError::Other(format!("GET {url}: {err}")))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        got += read as u64;
        progress(got, total);
    }
    Ok(DbPayload {
        bytes,
        gzipped: url.ends_with(".gz"),
    })
}

/// The pure install pipeline (PA9 contract): decode → write the sibling
/// `.part` temp file → verify → atomic `fs::rename` over `target`.
///
/// Failure at any stage removes the temp file and returns `Err` — the
/// file already at `target` (if any) is never touched, so a bad download
/// can never clobber a working DB.
pub fn install_payload(payload: &DbPayload, target: &Path) -> Result<(), String> {
    let dir = target_dir(target)?;
    fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let part = part_path(target);
    let decoded = decoded_bytes(payload)?;
    if let Err(err) = write_and_verify(&part, &decoded) {
        let _ = fs::remove_file(&part);
        return Err(err);
    }
    if let Err(err) = fs::rename(&part, target) {
        let _ = fs::remove_file(&part);
        return Err(format!("{}: {err}", target.display()));
    }
    Ok(())
}

fn target_dir(target: &Path) -> Result<&Path, String> {
    target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("{} has no parent directory", target.display()))
}

/// The temp sibling `{name}.part` — never a `*.mmdb` suffix, so a
/// leftover temp file can never be mistaken for a DB by `discover_mmdb`.
fn part_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

/// Decode `(de)compress` the payload to the MMDB bytes. The gzip stream
/// decodes fully in memory — the ~60 MB gz inflates to a ~127 MB MMDB,
/// inside E15 §5's resident budget for the download's lifetime only (the
/// installed reader mmaps it instead of keeping a second copy — T6a).
fn decoded_bytes(payload: &DbPayload) -> Result<Cow<'_, [u8]>, String> {
    if !payload.gzipped {
        return Ok(Cow::Borrowed(&payload.bytes));
    }
    let mut decoded = Vec::new();
    GzDecoder::new(payload.bytes.as_slice())
        .read_to_end(&mut decoded)
        .map_err(|err| format!("gzip decode failed: {err}"))?;
    if decoded.is_empty() {
        return Err("gzip decode produced an empty database".to_string());
    }
    Ok(Cow::Owned(decoded))
}

/// Write the temp file (fsync'd), then run the verification gate.
fn write_and_verify(part: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::File::create(part).map_err(|err| format!("{}: {err}", part.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|err| format!("{}: {err}", part.display()))?;
    drop(file);
    verify_mmdb_file(part)
}

/// The verification gate (PA9): the header/metadata/search-tree check via
/// `open_readfile`, then the structural `verify()` — a truncated data
/// section fails here even when the header parses.
fn verify_mmdb_file(part: &Path) -> Result<(), String> {
    let reader = maxminddb::Reader::open_readfile(part)
        .map_err(|err| format!("{}: not a valid MaxMind DB: {err}", part.display()))?;
    reader
        .verify()
        .map_err(|err| format!("{}: MMDB structure invalid: {err}", part.display()))?;
    Ok(())
}

/// One-click download handle (PA9/PA10): `start` spawns the background
/// thread, the UI polls [`status`](Self::status) every frame and
/// hot-reloads the [`GeoResolver`](super::GeoResolver) on
/// [`DownloadStatus::Ready`]; `join` settles the thread (tests, shutdown).
pub struct GeoIpDownloader {
    fetch: DbFetch,
    /// Pinned target override (tests only; `None` = the real drop dir
    /// from [`geoip_data_dir`]).
    target_override: Option<PathBuf>,
    status: Arc<Mutex<DownloadStatus>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl Default for GeoIpDownloader {
    fn default() -> Self {
        Self::new()
    }
}

impl GeoIpDownloader {
    /// The downloader over the default source (DB-IP Lite City).
    pub fn new() -> Self {
        Self::with_fetch(default_fetch())
    }

    /// Inject a fetch seam (tests / future alternate sources).
    pub fn with_fetch(fetch: DbFetch) -> Self {
        Self {
            fetch,
            target_override: None,
            status: Arc::new(Mutex::new(DownloadStatus::Idle)),
            handle: Mutex::new(None),
        }
    }

    /// Spawn the background download thread. Returns `false` when one is
    /// still running (double-click guard); a finished run may restart (the
    /// UPDATE path).
    pub fn start(&self) -> bool {
        let mut handle = self.handle.lock().unwrap_or_else(PoisonError::into_inner);
        if handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return false;
        }
        let status = Arc::clone(&self.status);
        let fetch = Arc::clone(&self.fetch);
        let target = self.target_override.clone();
        *handle = Some(std::thread::spawn(move || {
            run_download(fetch, status, target)
        }));
        true
    }

    /// The current lifecycle state (the UI polls this every frame).
    pub fn status(&self) -> DownloadStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Block until the spawned thread settles (no-op when never started
    /// or already joined).
    pub fn join(&self) {
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    /// Test seam: pin the install target (tests must never touch the
    /// user's real drop dir). `pub(super) + cfg(test)`: the `download_tests`
    /// sibling module only.
    #[cfg(test)]
    pub(super) fn with_target(fetch: DbFetch, target: PathBuf) -> Self {
        let mut downloader = Self::with_fetch(fetch);
        downloader.target_override = Some(target);
        downloader
    }
}

/// Publish `value` to the shared status (poison-tolerant: the UI polls
/// this every frame and must never panic on a past worker panic).
fn set_status(status: &Mutex<DownloadStatus>, value: DownloadStatus) {
    *status.lock().unwrap_or_else(PoisonError::into_inner) = value;
}

/// The background thread body: run the pipeline, land the terminal
/// status ([`DownloadStatus::Ready`] / [`DownloadStatus::Failed`]).
fn run_download(
    fetch: DbFetch,
    status: Arc<Mutex<DownloadStatus>>,
    override_target: Option<PathBuf>,
) {
    let outcome = download_to_target(&fetch, &status, override_target);
    match outcome {
        Ok(()) => set_status(&status, DownloadStatus::Ready),
        Err(message) => set_status(&status, DownloadStatus::Failed(message)),
    }
}

/// The pipeline itself: resolve the target → stream the payload with
/// progress → verify + atomic install. `pub(super)`: driven directly by
/// `download_tests` (deterministic, no thread).
pub(super) fn download_to_target(
    fetch: &DbFetch,
    status: &Mutex<DownloadStatus>,
    override_target: Option<PathBuf>,
) -> Result<(), String> {
    let target = override_target
        .or_else(|| geoip_data_dir().map(|dir| dir.join(DB_FILE_NAME)))
        .ok_or_else(|| "cannot determine the data directory (no home dir?)".to_string())?;
    set_status(
        status,
        DownloadStatus::Downloading {
            bytes: 0,
            total: None,
        },
    );
    let payload = fetch(&|bytes, total| {
        set_status(status, DownloadStatus::Downloading { bytes, total });
    })?;
    set_status(status, DownloadStatus::Verifying);
    install_payload(&payload, &target)
}
