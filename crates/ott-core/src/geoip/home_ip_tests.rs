//! NC4 home-locator tests: the pure IP grammar, the **local** DB-IP city
//! lookup over the hand-crafted fixture MMDB (the
//! [`mmdb_tests`](super::mmdb_tests) fixture stands in for the bundled
//! `dbip-city-lite.mmdb`), the honest degrade ladder (offline / no DB /
//! no record / country-only / loopback echo), and the locator lifecycle
//! through the injected probe seam. Nothing here touches the network or
//! the user's real drop dir — the live ipify check is `#[ignore]`d at
//! the bottom, mirroring `download_tests`.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use super::home_ip::{
    parse_public_ip, probe, HomeIpState, HomeLocator, PublicIpFetch, IP_TIMEOUT, PUBLIC_IP_URL,
};
use super::mmdb_tests::{fixture_bytes, FixtureDir};
use super::{public_ip_fetch, GeoResolver};

fn v4(octets: [u8; 4]) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(octets))
}

/// A fetch seam serving `body` verbatim (the echo endpoint's shape).
fn fetch_ok(body: &'static str) -> PublicIpFetch {
    Arc::new(move || Ok(body.to_string()))
}

/// A fetch seam whose GET failed (offline / DNS / timeout / HTTP error).
fn fetch_err() -> PublicIpFetch {
    Arc::new(|| Err("dns: name or service not known".to_string()))
}

/// The fixture MMDB written under the bundled city file's name — the
/// discovery name is irrelevant to [`GeoResolver::open_path`], but it
/// keeps the fixture honest about what NC4 resolves against.
fn city_resolver(dir: &FixtureDir) -> GeoResolver {
    let path = dir.write_file("dbip-city-lite.mmdb", &fixture_bytes());
    GeoResolver::open_path(&path)
}

// ---------------------------------------------------------------------------
// Endpoint + timeout contract
// ---------------------------------------------------------------------------

/// The NC4 spec pins: the ipify echo endpoint and the 3 s budget.
#[test]
fn endpoint_and_timeout_match_the_spec() {
    assert_eq!(PUBLIC_IP_URL, "https://api.ipify.org");
    assert_eq!(IP_TIMEOUT, Duration::from_secs(3));
}

// ---------------------------------------------------------------------------
// Pure IP grammar
// ---------------------------------------------------------------------------

/// [`parse_public_ip`] accepts a bare address (the trim absorbs the
/// endpoint's trailing newline) and degrades everything else to `None` —
/// never a guessed address.
#[test]
fn parse_public_ip_accepts_only_bare_addresses() {
    let good_v4 = v4([93, 184, 216, 34]);
    assert_eq!(parse_public_ip("93.184.216.34"), Some(good_v4));
    assert_eq!(parse_public_ip("93.184.216.34\n"), Some(good_v4));
    assert_eq!(parse_public_ip("  93.184.216.34 \r\n"), Some(good_v4));
    let good_v6: IpAddr = "2001:db8::1".parse().unwrap();
    assert_eq!(parse_public_ip("2001:db8::1"), Some(good_v6));
    assert_eq!(parse_public_ip("2001:db8::1\n"), Some(good_v6));

    // Empty / whitespace-only body.
    assert_eq!(parse_public_ip(""), None);
    assert_eq!(parse_public_ip("   \n"), None);
    // An HTML error page, a JSON wrapper (strict: the bare endpoint is
    // the contract), out-of-range octets, a truncated address.
    assert_eq!(parse_public_ip("<html>502 Bad Gateway</html>"), None);
    assert_eq!(parse_public_ip("{\"ip\":\"93.184.216.34\"}"), None);
    assert_eq!(parse_public_ip("999.1.1.1"), None);
    assert_eq!(parse_public_ip("93.184.216"), None);
}

// ---------------------------------------------------------------------------
// The pure probe: local DB lookup + the degrade ladder
// ---------------------------------------------------------------------------

/// The happy path: a City-DB record's coordinates come back through the
/// **local** MMDB lookup (the fixture's 64.0.0.0/2 wedge is the
/// city-style Berlin row — f64→f32 cast included).
#[test]
fn probe_resolves_city_coordinates_from_the_local_db() {
    let dir = FixtureDir::new("home-city");
    let mut resolver = city_resolver(&dir);
    // 100.2.3.4 rides the 64.0.0.0/2 city-style wedge (Berlin 52.52/13.405).
    let coords = probe(&fetch_ok("100.2.3.4\n"), &mut resolver).expect("city row resolves");
    assert!((coords.0 - 52.52f32).abs() < 1e-4, "lat: {coords:?}");
    assert!((coords.1 - 13.405f32).abs() < 1e-4, "lon: {coords:?}");
}

/// The honest degrade ladder (§3.4 per-field, never a fake home):
/// country-only record, DB miss, loopback echo, fetch failure,
/// unparseable body, and no DB anywhere all land on `None`.
#[test]
fn probe_degrades_honestly_at_every_stage() {
    let dir = FixtureDir::new("home-degrade");
    let mut resolver = city_resolver(&dir);
    // Country-only row (the fixture's 128.0.0.0/1 wedge): no coordinates.
    assert_eq!(probe(&fetch_ok("200.1.2.3"), &mut resolver), None);
    // Honest DB miss (the 0.0.0.0/2 not-found wedge).
    assert_eq!(probe(&fetch_ok("5.6.7.8"), &mut resolver), None);
    // A loopback echo (captive portal / broken responder) can never fake
    // a home: the LOCAL short-circuit fills no coordinates.
    assert_eq!(probe(&fetch_ok("127.0.0.1"), &mut resolver), None);
    // Offline: the fetch itself failed.
    assert_eq!(probe(&fetch_err(), &mut resolver), None);
    // Unparseable body.
    assert_eq!(probe(&fetch_ok("not an ip"), &mut resolver), None);
    // No DB anywhere (the GEO-OFFLINE resolver): a perfect body is None.
    let mut offline = GeoResolver::offline();
    assert_eq!(probe(&fetch_ok("100.2.3.4"), &mut offline), None);
}

// ---------------------------------------------------------------------------
// The locator lifecycle (injected probe seam — deterministic)
// ---------------------------------------------------------------------------

/// [`HomeIpState::coordinates`] maps only the resolved state.
#[test]
fn state_coordinates_maps_resolved_only() {
    assert_eq!(
        HomeIpState::Resolved {
            lat: 1.5,
            lon: -2.5,
        }
        .coordinates(),
        Some((1.5, -2.5))
    );
    assert_eq!(HomeIpState::Pending.coordinates(), None);
    assert_eq!(HomeIpState::Unresolved.coordinates(), None);
}

/// Both production constructors build pending locators with no side
/// effects — the network GET and the DB scan are deferred to `start()`.
#[test]
fn constructors_start_pending() {
    assert_eq!(HomeLocator::new().state(), HomeIpState::Pending);
    assert_eq!(HomeLocator::default().state(), HomeIpState::Pending);
    assert_eq!(
        HomeLocator::with_fetch(fetch_err()).state(),
        HomeIpState::Pending
    );
}

/// Before `start()` the locator is [`HomeIpState::Pending`] and the
/// probe has not run (the flag proves the injected closure never fired).
#[test]
fn locator_is_pending_until_started() {
    let ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ran);
    let locator = HomeLocator::from_probe(Arc::new(move || {
        flag.store(true, Ordering::Relaxed);
        Some((0.0, 0.0))
    }));
    assert_eq!(locator.state(), HomeIpState::Pending);
    assert_eq!(locator.cached(), None);
    assert!(!ran.load(Ordering::Relaxed));
}

/// The lifecycle contract: `start()` spawns the one-shot probe, the
/// double-start guard holds while it is in flight, the settled state is
/// cached (repeated `cached()` polls never re-run the probe), and a
/// finished run may restart — then re-settle.
#[test]
fn locator_guards_double_start_and_settles_on_release() {
    let (tx, rx) = mpsc::channel();
    // `Receiver` is `Send` but not `Sync`; the probe seam requires both,
    // so the release handle rides a mutex (the probe thread is the only
    // receiver — no contention).
    let rx = std::sync::Mutex::new(rx);
    let locator = HomeLocator::from_probe(Arc::new(move || {
        // Hold the probe in flight until the test releases it.
        rx.lock().expect("rx").recv().expect("release signal");
        Some((40.7f32, -74.0f32))
    }));
    assert!(locator.start(), "first start spawns the probe");
    assert!(!locator.start(), "double-start guard while in flight");
    assert_eq!(locator.state(), HomeIpState::Pending);
    tx.send(()).expect("first release");
    locator.join();
    assert_eq!(
        locator.state(),
        HomeIpState::Resolved {
            lat: 40.7,
            lon: -74.0,
        }
    );
    assert_eq!(locator.cached(), Some((40.7, -74.0)));
    // A finished run may restart (the host's public IP can legitimately
    // change: DHCP lease, VPN toggle) — and re-settles identically.
    assert!(locator.start(), "a finished run may restart");
    tx.send(()).expect("second release");
    locator.join();
    assert_eq!(locator.cached(), Some((40.7, -74.0)));
}

/// A failed probe settles [`HomeIpState::Unresolved`] — `cached()`
/// stays `None` forever (NC5 keeps its hardcoded default).
#[test]
fn locator_settles_unresolved_when_the_probe_fails() {
    let locator = HomeLocator::from_probe(Arc::new(|| None));
    assert!(locator.start());
    locator.join();
    assert_eq!(locator.state(), HomeIpState::Unresolved);
    assert_eq!(locator.cached(), None);
    // `join()` on a never-started locator is a no-op (never a panic).
    HomeLocator::from_probe(Arc::new(|| None)).join();
}

// ---------------------------------------------------------------------------
// Live endpoint (outside the hermetic gate)
// ---------------------------------------------------------------------------

/// Live check — **not part of the hermetic gate** (`#[ignore]`): one
/// real GET of the ipify echo endpoint through the production fetcher;
/// the body must parse as a bare address. Run with
/// `cargo test -p ott-core -- --ignored geoip`.
#[test]
#[ignore = "needs network: one GET to https://api.ipify.org"]
fn live_ipify_fetch_returns_a_parseable_address() {
    let fetch = public_ip_fetch();
    let body = fetch().expect("live ipify GET");
    assert!(
        parse_public_ip(&body).is_some(),
        "body is not a bare address: {body:?}"
    );
}
