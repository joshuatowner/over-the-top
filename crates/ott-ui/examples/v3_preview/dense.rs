//! W2 + AB2: the dense nearby-city verification fixture — the Bay Area ×5
//! tight cluster + the Western Europe ×5 over the City DB (AB2 complete
//! linkage splits the EU chain: London sits ~18px from Amsterdam at the
//! sheet's scale, past the 13.5px cap, so it no longer chains in), with
//! Tokyo as the isolated-marker contrast. Split out of the showcase fixture
//! for the workspace line budget: the fixture table, the geo backend and the
//! state builder the `w2_dense_*` preview targets render (the before/after
//! Option 4 shots in `refactor/research/v0133_ux/w2_dense_opt4/`).

use std::net::{IpAddr, Ipv4Addr};

use ott_core::{GeoDb, GeoDbKind, GeoHit, GeoResolver, SocketRow};

use ott_ui::widgets::global_network::{resolve_geo_labels, GlobalNetworkState};

use super::showcase::home_tcp;

/// One dense-fixture endpoint row: endpoint octets, country, city, its
/// real center, the process story (name + pid).
type DenseRow = (
    [u8; 4],
    &'static str,
    &'static str,
    f32,
    f32,
    &'static str,
    u32,
);

/// The W2 dense table: one entry per endpoint row — the endpoint, the
/// country, the city + its real center, the process story. The Bay Area ×5
/// (MV/SF/SJ/OAK/PA — the sub-pixel-smudge cluster) and the Western Europe
/// ×5 (AMS/ROT/FRA/CGN/LON — under AB2 complete linkage the Randstad and
/// Rhine pairs stay separate and London, ~18px from Amsterdam at the sheet's
/// scale, no longer chains in) are the tight groups; Tokyo stays the
/// isolated-marker contrast. Real city centers, deterministic fixture data —
/// the showcase `CITY_TABLE` grammar.
const DENSE_ROWS: [DenseRow; 26] = [
    // Mountain View ×4 — the Bay cluster's busiest landing.
    (
        [198, 51, 100, 61],
        "US",
        "Mountain View",
        37.39,
        -122.08,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 62],
        "US",
        "Mountain View",
        37.39,
        -122.08,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 63],
        "US",
        "Mountain View",
        37.39,
        -122.08,
        "firefox",
        4300,
    ),
    (
        [198, 51, 100, 64],
        "US",
        "Mountain View",
        37.39,
        -122.08,
        "firefox",
        4300,
    ),
    // San Francisco ×3.
    (
        [198, 51, 100, 65],
        "US",
        "San Francisco",
        37.77,
        -122.42,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 66],
        "US",
        "San Francisco",
        37.77,
        -122.42,
        "firefox",
        4300,
    ),
    (
        [198, 51, 100, 67],
        "US",
        "San Francisco",
        37.77,
        -122.42,
        "git",
        3700,
    ),
    // San Jose ×2.
    (
        [198, 51, 100, 68],
        "US",
        "San Jose",
        37.34,
        -121.89,
        "firefox",
        4300,
    ),
    (
        [198, 51, 100, 69],
        "US",
        "San Jose",
        37.34,
        -121.89,
        "steam",
        4200,
    ),
    // Oakland + Palo Alto ×1 each.
    (
        [198, 51, 100, 70],
        "US",
        "Oakland",
        37.80,
        -122.27,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 71],
        "US",
        "Palo Alto",
        37.44,
        -122.14,
        "git",
        3700,
    ),
    // Amsterdam ×3 + Rotterdam ×1 — the Randstad pair (AB2: complete
    // linkage keeps it a pair; the Rhine pair stays separate).
    (
        [198, 51, 100, 72],
        "NL",
        "Amsterdam",
        52.37,
        4.90,
        "git",
        3700,
    ),
    (
        [198, 51, 100, 73],
        "NL",
        "Amsterdam",
        52.37,
        4.90,
        "git",
        3700,
    ),
    (
        [198, 51, 100, 74],
        "NL",
        "Amsterdam",
        52.37,
        4.90,
        "steam",
        4200,
    ),
    (
        [198, 51, 100, 75],
        "NL",
        "Rotterdam",
        51.92,
        4.48,
        "steam",
        4200,
    ),
    // Frankfurt ×4 — the EU cluster's busiest landing + Cologne ×2.
    (
        [198, 51, 100, 76],
        "DE",
        "Frankfurt",
        50.11,
        8.68,
        "git",
        3700,
    ),
    (
        [198, 51, 100, 77],
        "DE",
        "Frankfurt",
        50.11,
        8.68,
        "git",
        3700,
    ),
    (
        [198, 51, 100, 78],
        "DE",
        "Frankfurt",
        50.11,
        8.68,
        "git",
        3700,
    ),
    (
        [198, 51, 100, 79],
        "DE",
        "Frankfurt",
        50.11,
        8.68,
        "steam",
        4200,
    ),
    (
        [198, 51, 100, 80],
        "DE",
        "Cologne",
        50.94,
        6.96,
        "firefox",
        4300,
    ),
    (
        [198, 51, 100, 81],
        "DE",
        "Cologne",
        50.94,
        6.96,
        "firefox",
        4300,
    ),
    // London ×3 + Tokyo ×2 — the spread contrast (isolated markers).
    (
        [198, 51, 100, 82],
        "GB",
        "London",
        51.51,
        -0.13,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 83],
        "GB",
        "London",
        51.51,
        -0.13,
        "chrome",
        4100,
    ),
    (
        [198, 51, 100, 84],
        "GB",
        "London",
        51.51,
        -0.13,
        "firefox",
        4300,
    ),
    (
        [198, 51, 100, 85],
        "JP",
        "Tokyo",
        35.68,
        139.69,
        "steam",
        4200,
    ),
    (
        [198, 51, 100, 86],
        "JP",
        "Tokyo",
        35.68,
        139.69,
        "git",
        3700,
    ),
];

/// The W2 fixture's EST rows: one row per [`DENSE_ROWS`] endpoint (the
/// `home_tcp` grammar — fixed local ports so every row stays distinct).
fn dense_rows() -> Vec<SocketRow> {
    DENSE_ROWS
        .iter()
        .enumerate()
        .map(|(k, row)| home_tcp(51850 + k as u16, row.0, 443, (row.6, row.5)))
        .collect()
}

/// W2: the dense-city geo backend — every [`DENSE_ROWS`] endpoint answers
/// with its city + coordinates (`db_kind = City`); anything else is an
/// honest miss (the fixture is self-contained — no standard rows ride it).
struct DenseCityGeo;

impl GeoDb for DenseCityGeo {
    fn lookup(&self, ip: IpAddr) -> Option<GeoHit> {
        if let IpAddr::V4(v4) = ip {
            if let Some((_, cc, city, lat, lon, _, _)) = DENSE_ROWS
                .iter()
                .find(|(o, _, _, _, _, _, _)| Ipv4Addr::from(*o) == v4)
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
        None
    }

    fn db_kind(&self) -> GeoDbKind {
        GeoDbKind::City
    }
}

/// W2 verification state: the dense fixture over the City DB — the Bay Area
/// ×5 tight cluster + the Western Europe pairs plot at their real city
/// centers (the Option 4 primary-ring / micro-pinpoint story; AB2 bundles
/// each cluster behind one trunk), Tokyo stays the isolated contrast.
pub(super) fn state() -> GlobalNetworkState {
    let rows = dense_rows();
    let mut resolver = GeoResolver::with_backend(Box::new(DenseCityGeo));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}
