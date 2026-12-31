//! NC4 (v0137): the dynamic home location backend — the host's cached
//! public IP resolved through the **local** DB-IP city table.
//!
//! The map/globe lenses hardcode `HOME_LAT`/`HOME_LON` (NYC); NC5 swaps
//! them for this module's answer. The pipeline is one-shot and silent:
//!
//! 1. **Public IP discovery** — a single GET of [`PUBLIC_IP_URL`] (the
//!    3 s budget of [`IP_TIMEOUT`] covers the whole request, so a wedged
//!    connection dies instead of hanging the probe forever) returns the
//!    address the wider internet sees for this host.
//!    [`HomeLocator::start`] runs it on one background thread;
//!    [`HomeLocator::state`] / [`HomeLocator::cached`] are non-blocking
//!    polls the UI reads every frame — the result is cached in memory,
//!    so the GET happens at most once per run.
//! 2. **Local city resolve** — the address goes through
//!    [`GeoResolver::auto`] (user drop dir first, the release-bundled
//!    `dbip-city-lite.mmdb` second — the same resolution the ledger's
//!    geo column uses, E15 §3.2) and a City-DB record's `location`
//!    becomes `Some((lat, lon))`.
//!
//! **Privacy contract (E15 §3.3 stays intact):** this module makes zero
//! network *geolocation* calls. The ipify GET carries no user/remote
//! address — as any outbound request, it merely reveals the host's own
//! source address to the echo endpoint; every lookup after that is the
//! local MMDB binary search, and remote IPs never leave the machine.
//!
//! **Honest degrade ladder (§3.4 per-field, never a fake home):** fetch
//! failure (offline/DNS/timeout/HTTP status) → unparseable body → no DB
//! anywhere → DB record without coordinates (country-only DB, honest
//! miss) — every stage lands on [`HomeIpState::Unresolved`]; NC5 falls
//! back to the hardcoded default only when this answers `None`.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use super::GeoResolver;

/// The public IP echo endpoint (NC4 spec: `https://api.ipify.org` —
/// plain-text body, no account). `pub`: pinned by `home_ip_tests`.
pub const PUBLIC_IP_URL: &str = "https://api.ipify.org";

/// Whole-request budget (NC4 spec: 3 s). In reqwest's blocking client
/// this covers connect **and** every body `read`, so a wedged connection
/// dies instead of hanging the probe thread forever (the same contract
/// `download.rs`'s `TOTAL_TIMEOUT` documents at a bigger scale).
/// `pub(super)`: pinned by `home_ip_tests`.
pub(super) const IP_TIMEOUT: Duration = Duration::from_secs(3);

/// Polite, self-identifying user agent (the `download.rs` convention).
const USER_AGENT: &str = concat!("over-the-top/", env!("CARGO_PKG_VERSION"));

/// The echo fetch seam (NC4 test hook, the [`DbFetch`](super::DbFetch)
/// shape): body text out, an honest `Err` for every failure. The closure
/// carries no IP argument — there is no address to leak, only the GET
/// itself (module doc, privacy contract).
pub type PublicIpFetch = Arc<dyn Fn() -> Result<String, String> + Send + Sync>;

/// The real fetcher: one blocking GET of [`PUBLIC_IP_URL`] under the
/// [`IP_TIMEOUT`] budget, the body exactly as served (parsing is
/// [`parse_public_ip`]'s strict job). Named apart from the downloader's
/// `default_fetch` — both live in the `geoip` namespace.
pub fn public_ip_fetch() -> PublicIpFetch {
    Arc::new(fetch_public_ip)
}

/// The real fetch: build the 3 s blocking client → GET → status gate →
/// body text. Every failure is an honest `Err` string (the probe turns
/// it into [`HomeIpState::Unresolved`], never a panic).
fn fetch_public_ip() -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(IP_TIMEOUT)
        .build()
        .map_err(|err| format!("http client: {err}"))?;
    let response = client
        .get(PUBLIC_IP_URL)
        .send()
        .map_err(|err| format!("GET {PUBLIC_IP_URL}: {err}"))?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(format!("GET {PUBLIC_IP_URL}: HTTP {status}"));
    }
    response
        .text()
        .map_err(|err| format!("GET {PUBLIC_IP_URL}: {err}"))
}

/// Parse the echo body into an address (the pure seam): trim + strict
/// [`IpAddr`] parse — the endpoint serves a bare address (possibly with
/// a trailing newline). Everything else — empty body, HTML error pages,
/// JSON wrappers, out-of-range octets — is an honest `None`, never a
/// guessed address. `pub(super)`: [`probe`] is the only production
/// caller; `home_ip_tests` pins the grammar.
pub(super) fn parse_public_ip(body: &str) -> Option<IpAddr> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<IpAddr>().ok()
}

/// The settled-probe pipeline (injection seam): `None` = any stage of
/// the degrade ladder fired (module doc). `pub`: the [`HomeLocator::with_probe`]
/// seam (the App wiring regression injects it hermetically).
pub type PublicIpProbe = Arc<dyn Fn() -> Option<(f32, f32)> + Send + Sync>;

/// The deterministic probe core (NC4 pure seam): fetch → parse →
/// **local** DB lookup. `pub(super)`: driven directly by `home_ip_tests`
/// with fixture MMDBs; the production path wraps it in
/// [`fetch_probe`] and runs it on the [`HomeLocator`] thread.
pub(super) fn probe(fetch: &PublicIpFetch, resolver: &mut GeoResolver) -> Option<(f32, f32)> {
    let ip = parse_public_ip(&fetch().ok()?)?;
    // The LOCAL short-circuit fills no coordinates, so a loopback echo
    // (captive portal / broken responder) can never fake a home.
    let hit = resolver.resolve(ip);
    match (hit.lat, hit.lon) {
        (Some(lat), Some(lon)) => Some((lat, lon)),
        _ => None,
    }
}

/// The production probe: the fetch seam + [`GeoResolver::auto`] (the
/// drop dir wins, the release-bundled `dbip-city-lite.mmdb` is the
/// fallback — the resolver is built per run, so a one-click DB install
/// landing between runs is picked up).
fn fetch_probe(fetch: PublicIpFetch) -> PublicIpProbe {
    Arc::new(move || probe(&fetch, &mut GeoResolver::auto()))
}

/// The locator lifecycle (NC5's map/globe input, the tests' settle
/// pin): [`Pending`](Self::Pending) until the probe thread lands, then
/// either the coordinates or the honest miss.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HomeIpState {
    /// Not started, or the probe thread is still running.
    Pending,
    /// The public IP resolved through a City-DB record to coordinates.
    Resolved { lat: f32, lon: f32 },
    /// Settled with no answer: offline, unparseable body, no DB, no
    /// record, or a country-only DB (§3.4 per-field degrade — NC5 keeps
    /// its hardcoded default).
    Unresolved,
}

impl HomeIpState {
    /// The NC4 `Option<(lat, lon)>` shape (the NC5 fallback seam:
    /// `None` → the hardcoded default home).
    pub fn coordinates(&self) -> Option<(f32, f32)> {
        match self {
            Self::Resolved { lat, lon } => Some((*lat, *lon)),
            Self::Pending | Self::Unresolved => None,
        }
    }
}

/// The one-shot home locator (NC4): [`start`](Self::start) spawns a
/// single background thread — public IP fetch (3 s) → parse → **local**
/// resolve through [`GeoResolver::auto`]; [`state`](Self::state) /
/// [`cached`](Self::cached) are non-blocking polls (the UI reads them
/// every frame; the settled answer is cached in memory, so the GET runs
/// at most once per run). Construct with [`new`](Self::new) (production),
/// [`with_fetch`](Self::with_fetch) (injected echo source) or
/// [`with_probe`](Self::with_probe) (injected whole pipeline).
pub struct HomeLocator {
    probe: PublicIpProbe,
    state: Arc<Mutex<HomeIpState>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl Default for HomeLocator {
    fn default() -> Self {
        Self::new()
    }
}

impl HomeLocator {
    /// The production locator: the real ipify fetch + auto DB discovery.
    pub fn new() -> Self {
        Self::build(fetch_probe(public_ip_fetch()))
    }

    /// Inject an echo fetch seam (tests / a future alternate provider);
    /// the DB resolve stays the real auto-discovery.
    pub fn with_fetch(fetch: PublicIpFetch) -> Self {
        Self::build(fetch_probe(fetch))
    }

    fn build(probe: PublicIpProbe) -> Self {
        Self {
            probe,
            state: Arc::new(Mutex::new(HomeIpState::Pending)),
            handle: Mutex::new(None),
        }
    }

    /// Inject the whole probe seam (the deterministic lifecycle pins in
    /// `home_ip_tests` and the App wiring regression never touch the
    /// network or the real DB; [`with_fetch`](Self::with_fetch) injects
    /// only the echo body and keeps the real auto DB resolve).
    pub fn with_probe(probe: PublicIpProbe) -> Self {
        Self::build(probe)
    }

    /// Spawn the one-shot probe thread. `false` while a run is in flight
    /// (the double-start guard); a finished run may restart — the host's
    /// public IP can legitimately change (DHCP lease, VPN toggle).
    pub fn start(&self) -> bool {
        let mut handle = self.handle.lock().unwrap_or_else(PoisonError::into_inner);
        if handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return false;
        }
        let probe = Arc::clone(&self.probe);
        let state = Arc::clone(&self.state);
        *handle = Some(std::thread::spawn(move || run_probe(probe, state)));
        true
    }

    /// The current lifecycle state (non-blocking; the UI polls this).
    pub fn state(&self) -> HomeIpState {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The resolved home coordinates — `None` until (and unless) the
    /// probe settles on an answer; the in-memory cache means repeated
    /// polls never re-fetch (NC5's map/globe input).
    pub fn cached(&self) -> Option<(f32, f32)> {
        self.state().coordinates()
    }

    /// Block until the probe thread settles (no-op when never started
    /// or already joined; tests, shutdown).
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
}

/// Publish the probe outcome to the shared state (poison-tolerant: the
/// UI polls every frame and must never panic on a past worker panic —
/// the `download.rs` `set_status` contract).
fn run_probe(probe: PublicIpProbe, state: Arc<Mutex<HomeIpState>>) {
    let next = match probe() {
        Some((lat, lon)) => HomeIpState::Resolved { lat, lon },
        None => HomeIpState::Unresolved,
    };
    *state.lock().unwrap_or_else(PoisonError::into_inner) = next;
}
