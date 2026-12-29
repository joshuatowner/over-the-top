//! QW5e showcase fixture — the canonical 2D map sheet + the compact
//! embedded mini lens over a *realistic global* socket table: every
//! marker-lens centroid is exercised (US/CA home region, the
//! high-latitude EU stack GB/IE/NL/FR/DE, the Asia arcs SG/JP/KR/CN/IN
//! and the southern-hemisphere pair AU/BR). The E15 §6 18 rows stay the
//! byte-identical seed (discord → firefox → node → daemons →
//! unresolved — the partial-ownership + LOCAL + `—` grammar survives);
//! the three showcase apps append eight EST rows the §6 story never
//! covered (steam CA ×2/AU · element NL/IE · git KR/CN/IN).
//!
//! The geo backend extends [`MockGeoDb`] with the showcase endpoints on
//! the same linear-scan grammar — the standard 11 rows answer
//! identically through delegation, and the §6 country contract in
//! `ott-core` stays untouched (the fixture is example-local).
//!
//! T6b: [`city_showcase_state`] resolves the same table over a **City DB**
//! fixture ([`CityShowcaseGeo`], `db_kind = City`) — every endpoint carries
//! its real city center, so both lenses plot exact coordinates, the
//! tooltips/ledger carry `city, cc` and the lens meta reads
//! `city coordinates`. The Country-DB §6 story stays byte-identical.

use std::net::{IpAddr, Ipv4Addr};

use ott_core::{
    GeoDb, GeoDbKind, GeoHit, GeoResolver, MockGeoDb, MockSocketProvider, Proto, SocketProvider,
    SocketRow, SocketState,
};

use ott_ui::widgets::global_network::{resolve_geo_labels, GlobalNetworkState};

/// The mock home address + josh's uid (the §6 contract rows).
const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 42);
const UID_JOSH: u32 = 1000;

/// The showcase endpoint→CC pairs beyond the §6 table (CA ×2 · AU · NL ·
/// IE · KR · CN · IN — no overlap with the standard 11 rows, so the
/// delegation below never shadows a §6 answer).
const EXTRA_COUNTRIES: [([u8; 4], &str); 8] = [
    // steam — the Toronto endpoints (web socket + content relay).
    ([159, 89, 12, 18], "CA"),
    ([159, 89, 12, 19], "CA"),
    // steam — the Sydney edge.
    ([13, 70, 132, 22], "AU"),
    // element — the high-latitude EU homeservers (Amsterdam + Dublin).
    ([94, 134, 72, 12], "NL"),
    ([52, 30, 200, 100], "IE"),
    // git — the KR / CN / IN mirrors.
    ([121, 53, 240, 18], "KR"),
    ([117, 18, 232, 48], "CN"),
    ([103, 115, 84, 24], "IN"),
];

/// §6 country table + the showcase extension: the standard rows answer
/// identically via [`MockGeoDb`], the extras answer from
/// [`EXTRA_COUNTRIES`] — the resolver's LOCAL short-circuit and honest
/// `—` misses stay exactly as the §6 story renders them.
struct ShowcaseGeo;

impl GeoDb for ShowcaseGeo {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        if let IpAddr::V4(v4) = ip {
            if let Some((_, cc)) = EXTRA_COUNTRIES
                .iter()
                .find(|(octets, _)| Ipv4Addr::from(*octets) == v4)
            {
                return Some(GeoHit {
                    cc: Some((*cc).to_owned()),
                    city: None,
                    lat: None,
                    lon: None,
                    local: false,
                });
            }
        }
        MockGeoDb::standard().lookup(ip)
    }

    fn db_kind(&self) -> GeoDbKind {
        // The mock stands in for the E15 §3.2 default lens DB.
        GeoDbKind::Country
    }
}

/// One ESTABLISHED TCP row from the mock home address (the §6
/// `home_tcp` grammar, fixed to the showcase's established-only rows).
pub(super) fn home_tcp(lport: u16, remote: [u8; 4], rport: u16, owner: (u32, &str)) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::V4(HOME),
        lport,
        raddr: Some(IpAddr::V4(Ipv4Addr::from(remote))),
        rport: Some(rport),
        state: SocketState::Established,
        uid: Some(UID_JOSH),
        pid: Some(owner.0),
        proc_name: Some(owner.1.to_owned()),
    }
}

/// steam — CA ×2 + the AU edge (the gaming-CDN story).
fn steam_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(51833, [159, 89, 12, 18], 443, (4200, "steam")),
        home_tcp(51834, [159, 89, 12, 19], 27015, (4200, "steam")),
        home_tcp(51835, [13, 70, 132, 22], 443, (4200, "steam")),
    ]
}

/// element — the high-latitude EU homeservers (NL + IE).
fn element_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(51836, [94, 134, 72, 12], 443, (3400, "element")),
        home_tcp(51837, [52, 30, 200, 100], 443, (3400, "element")),
    ]
}

/// git — the KR / CN / IN mirrors.
fn git_rows() -> Vec<SocketRow> {
    vec![
        home_tcp(51838, [121, 53, 240, 18], 443, (3700, "git")),
        home_tcp(51839, [117, 18, 232, 48], 443, (3700, "git")),
        home_tcp(51840, [103, 115, 84, 24], 443, (3700, "git")),
    ]
}

/// QW5e showcase state: the §6 18-row seed + the 8 showcase EST rows,
/// resolved over [`ShowcaseGeo`] (GEO LOADED + the partial-ownership
/// chip — the §6 story's chrome survives intact).
pub(super) fn showcase_state() -> GlobalNetworkState {
    let mut rows = MockSocketProvider::standard().sample_sockets();
    rows.extend(steam_rows());
    rows.extend(element_rows());
    rows.extend(git_rows());
    let mut resolver = GeoResolver::with_backend(Box::new(ShowcaseGeo));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}

// ── T6b: the City-DB verification fixture ───────────────────────────────────

/// The showcase table's endpoint→(cc, city, lat, lon) table: real city
/// centers for every standard + showcase endpoint (deterministic fixture
/// data — the same §6 IP story, now City-DB rich).
const CITY_TABLE: [([u8; 4], &str, &str, f32, f32); 19] = [
    // discord — the US · DE · JP · SG story.
    ([162, 159, 130, 233], "US", "Ashburn", 39.04, -77.49),
    ([158, 175, 128, 96], "DE", "Frankfurt", 50.11, 8.68),
    ([141, 193, 213, 21], "JP", "Tokyo", 35.68, 139.69),
    ([139, 180, 14, 8], "SG", "Singapore", 1.35, 103.82),
    // firefox — US · BR · GB · FR (+ the 151.101.2.69 TIME_WAIT twin).
    ([151, 101, 65, 69], "US", "Mountain View", 37.39, -122.08),
    ([189, 7, 194, 23], "BR", "São Paulo", -23.55, -46.63),
    ([51, 140, 109, 22], "GB", "London", 51.51, -0.13),
    ([35, 180, 44, 12], "FR", "Paris", 48.86, 2.35),
    ([151, 101, 2, 69], "US", "Dallas", 32.78, -96.8),
    // node — US · JP.
    ([104, 18, 32, 7], "US", "Seattle", 47.61, -122.33),
    ([133, 11, 104, 22], "JP", "Osaka", 34.69, 135.5),
    // steam — the Toronto endpoints + the Sydney edge.
    ([159, 89, 12, 18], "CA", "Toronto", 43.65, -79.38),
    ([159, 89, 12, 19], "CA", "Toronto", 43.65, -79.38),
    ([13, 70, 132, 22], "AU", "Sydney", -33.87, 151.21),
    // element — the high-latitude EU homeservers.
    ([94, 134, 72, 12], "NL", "Amsterdam", 52.37, 4.9),
    ([52, 30, 200, 100], "IE", "Dublin", 53.35, -6.26),
    // git — the KR / CN / IN mirrors.
    ([121, 53, 240, 18], "KR", "Seoul", 37.57, 126.98),
    ([117, 18, 232, 48], "CN", "Shanghai", 31.23, 121.47),
    ([103, 115, 84, 24], "IN", "Mumbai", 19.08, 72.88),
];

/// T6b: the City-DB geo backend — every tabled endpoint answers with its
/// city + coordinates (`db_kind = City`); anything else delegates to the
/// standard country mock (LOCAL short-circuits and honest misses stay in
/// the resolver, exactly as the real path renders them).
struct CityShowcaseGeo;

impl GeoDb for CityShowcaseGeo {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        if let IpAddr::V4(v4) = ip {
            if let Some((_, cc, city, lat, lon)) = CITY_TABLE
                .iter()
                .find(|(o, _, _, _, _)| Ipv4Addr::from(*o) == v4)
            {
                return Some(GeoHit {
                    cc: Some((*cc).to_owned()),
                    city: Some((*city).to_owned()),
                    lat: Some(*lat),
                    lon: Some(*lon),
                    local: false,
                });
            }
        }
        MockGeoDb::standard().lookup(ip)
    }

    fn db_kind(&self) -> GeoDbKind {
        GeoDbKind::City
    }
}

/// T6b verification state: the QW5e showcase table resolved over the City
/// DB — exact city coordinates plot on both lenses, the tooltips + ledger
/// carry `city, cc` and the lens meta reads `city coordinates`.
pub(super) fn city_showcase_state() -> GlobalNetworkState {
    let mut rows = MockSocketProvider::standard().sample_sockets();
    rows.extend(steam_rows());
    rows.extend(element_rows());
    rows.extend(git_rows());
    let mut resolver = GeoResolver::with_backend(Box::new(CityShowcaseGeo));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}
