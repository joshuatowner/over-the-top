//! T6b unit tests: the city GeoIP model layer — the 2D map plots the City
//! DB's exact coordinates with a country-centroid fallback for Country-DB
//! rows, the 3D globe lands its great-circle arcs on the same coordinates,
//! and the ledger's CC cell widens to the `city, cc` places only when the
//! panel can carry them (the E15 §3.4 per-field degrade contract on every
//! surface). The hit/tooltip grammar itself stays pinned in the per-lens
//! `tests.rs` / `hover_tests.rs` files.

use std::net::{IpAddr, Ipv4Addr};

use eframe::egui::{self, pos2, vec2, Rect};

use ott_core::{GeoDbKind, GeoStatus, Proto, SocketRow, SocketState};

use super::{globe_3d, ledger, map_2d, GeoLabel, GlobalNetworkState};

/// One ESTABLISHED row from the mock home (the §6 `home_tcp` grammar).
fn est_row(remote: [u8; 4]) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42)),
        lport: 51833,
        raddr: Some(IpAddr::V4(Ipv4Addr::from(remote))),
        rport: Some(443),
        state: SocketState::Established,
        uid: Some(1000),
        pid: Some(4200),
        proc_name: Some("demo".to_owned()),
    }
}

/// A City-DB label for `cc` at an exact city coordinate.
fn city(cc: &str, name: &str, lat: f32, lon: f32) -> GeoLabel {
    GeoLabel {
        cc: cc.to_owned(),
        city: Some(name.to_owned()),
        lat: Some(lat),
        lon: Some(lon),
    }
}

/// A bare cc label (the Country-DB / miss grammar — no city, no coords).
fn bare(cc: &str) -> GeoLabel {
    GeoLabel {
        cc: cc.to_owned(),
        ..GeoLabel::default()
    }
}

/// Build a state over the given rows + labels (the GEO LOADED City lens).
fn state(rows: Vec<SocketRow>, labels: Vec<GeoLabel>) -> GlobalNetworkState {
    GlobalNetworkState::build(
        "ott-hud",
        "josh",
        rows,
        GeoStatus::Loaded {
            db: GeoDbKind::City,
        },
        labels,
    )
}

/// The 2D map's 720×400 test projection (the `map_2d::tests` grammar).
fn proj() -> map_2d::Projection {
    map_2d::Projection::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0)))
}

/// The globe's 740×500 home-centred ortho (the `globe_3d::tests` grammar).
fn ortho() -> globe_3d::Ortho {
    globe_3d::Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        globe_3d::GlobeView::default(),
    )
}

/// The 2D lens plots the City DB's exact coordinates directly (fan ordinal 1
/// sits on the point) and falls back to the country centroid only when the
/// row carries no coordinates; the tooltip's bright line rides `city, cc`.
#[test]
fn map2d_plots_city_coordinates_with_centroid_fallback() {
    let rows = vec![est_row([10, 0, 0, 1]), est_row([10, 0, 0, 2])];
    let labels = vec![city("US", "Ashburn", 39.04, -77.49), bare("US")];
    let st = state(rows, labels);
    let p = proj();
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 2, "both EST rows plot");
    // The City-DB row lands on its exact coordinate (ordinal 1 = no jitter).
    assert_eq!(plan[0].at, p.project(-77.49, 39.04).expect("in crop"));
    assert_eq!(plan[0].city.as_deref(), Some("Ashburn"));
    // The coordinate-less row falls back to the US centroid + fan ring.
    let (lat, lon) = map_2d::centroid("US").expect("US centroid");
    let expected = map_2d::jitter(p.project(lon, lat).expect("in crop"), 2, p.body);
    assert_eq!(plan[1].at, expected);
    assert_eq!(plan[1].city, None);
    // The tooltip's bright line rides the city-qualified place label.
    assert_eq!(map_2d::hover::tooltip_lines(&plan, 0)[0], "Ashburn, US");
    assert_eq!(map_2d::hover::tooltip_lines(&plan, 1)[0], "US");
}

/// The globe lands City-DB arcs on their exact coordinates (fan ordinal 1 =
/// the point itself) and falls back to the centroid without them — the same
/// honest grammar as the 2D lens.
#[test]
fn globe_lands_city_coordinates_with_centroid_fallback() {
    // Two countries so each row takes fan ordinal 1 (the point itself — a
    // same-country second row would ride the fan ring instead).
    let rows = vec![est_row([10, 0, 0, 1]), est_row([10, 0, 0, 2])];
    let labels = vec![city("US", "Ashburn", 39.04, -77.49), bare("DE")];
    let st = state(rows, labels);
    let o = ortho();
    let plan = globe_3d::arc_plan(&st, &o);
    assert_eq!(plan.near.len(), 2, "both rows sit near-side of home");
    // The City-DB row lands exactly on its coordinate.
    assert_eq!(plan.near[0].to, (39.04, -77.49));
    assert_eq!(plan.near[0].city.as_deref(), Some("Ashburn"));
    // The coordinate-less row falls back to the DE centroid.
    let (lat, lon) = map_2d::centroid("DE").expect("DE centroid");
    assert_eq!(plan.near[1].to, (lat, lon));
    assert_eq!(plan.near[1].city, None);
}

/// The ledger's CC cell widens to the `city, cc` places exactly when the
/// panel can carry them (the REMOTE / STATE floors stay intact); a
/// country-only sample or a starved panel keeps the bare cc token — the
/// column never overlaps its neighbour.
#[test]
fn ledger_city_column_widens_only_when_it_fits() {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let rows = vec![est_row([10, 0, 0, 1]), est_row([10, 0, 0, 2])];
    let st = state(
        rows,
        vec![city("US", "Mountain View", 37.39, -122.08), bare("US")],
    );
    // The place grammar: `city, cc` (the ledger cell + tooltip vocabulary).
    assert_eq!(st.rows()[0].place().as_deref(), Some("Mountain View, US"));
    assert_eq!(st.rows()[1].place(), None);
    let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(700.0, 433.0));
    let cc_w = ledger::cc_column(&ctx, wide, st.rows()).expect("700px carries it");
    assert!(cc_w > ledger::COL_CC, "the city column widens");
    // A country-only sample (no city anywhere) never widens.
    let country = state(vec![est_row([10, 0, 0, 3])], vec![bare("US")]);
    assert!(ledger::cc_column(&ctx, wide, country.rows()).is_none());
    // A starved panel degrades to the bare cc token (never an overlap).
    let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(360.0, 433.0));
    assert!(ledger::cc_column(&ctx, narrow, st.rows()).is_none());
}
