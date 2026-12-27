//! T6b + G1 unit tests: the city GeoIP model layer — the 2D map plots the
//! City DB's exact coordinates with a country-centroid fallback for
//! Country-DB rows, same-destination rows dedupe to one arc landing directly
//! on the exact point (zero fan ring), the 3D globe lands its great-circle
//! arcs on the same coordinates, and the ledger's CC cell widens to the
//! `city, cc` places only when the panel can carry them (the E15 §3.4
//! per-field degrade contract on every surface). The hit/tooltip grammar
//! itself stays pinned in the per-lens `tests.rs` / `hover_tests.rs` files.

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

/// [`est_row`] with an explicit process name (the G1 group-crispness fixture).
fn est_row_as(remote: [u8; 4], proc: &str) -> SocketRow {
    let mut row = est_row(remote);
    row.proc_name = Some(proc.to_owned());
    row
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

/// The 2D map plots the City DB's exact coordinates directly (G1: the deduped
/// arc lands on the point — zero jitter) and falls back to the country
/// centroid only when the row carries no coordinates; the tooltip's bright
/// line rides `city, cc`.
#[test]
fn map2d_plots_city_coordinates_with_centroid_fallback() {
    let rows = vec![est_row([10, 0, 0, 1]), est_row([10, 0, 0, 2])];
    let labels = vec![city("US", "Ashburn", 39.04, -77.49), bare("US")];
    let st = state(rows, labels);
    let p = proj();
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 2, "both destinations plot");
    // The City-DB row lands on its exact coordinate (G1: zero jitter).
    assert_eq!(plan[0].at, p.project(-77.49, 39.04).expect("in crop"));
    assert_eq!(plan[0].city.as_deref(), Some("Ashburn"));
    // The coordinate-less row falls back to the US centroid — the deduped
    // landing is the point itself (no fan ring).
    let (lat, lon) = map_2d::centroid("US").expect("US centroid");
    assert_eq!(plan[1].at, p.project(lon, lat).expect("in crop"));
    assert_eq!(plan[1].city, None);
    // The tooltip's bright line rides the city-qualified place label.
    assert_eq!(map_2d::hover::tooltip_lines(&plan, 0)[0], "Ashburn, US");
    assert_eq!(map_2d::hover::tooltip_lines(&plan, 1)[0], "US");
}

/// The globe lands City-DB arcs on their exact coordinates (G1: one deduped
/// landing per destination) and falls back to the centroid without them — the
/// same honest grammar as the 2D lens.
#[test]
fn globe_lands_city_coordinates_with_centroid_fallback() {
    // Two countries so both destinations sit near-side of home.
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

/// G1(a): three EST rows to the same city dedupe to exactly one arc landing
/// on the city's exact coordinates — `count == 3`, zero jitter offset, and
/// the tooltip's bright line carries the aggregated count.
#[test]
fn map2d_dedupe_same_city_rows_to_one_arc() {
    let rows = vec![
        est_row([8, 8, 8, 1]),
        est_row([8, 8, 8, 2]),
        est_row([8, 8, 8, 3]),
    ];
    let labels = vec![
        city("US", "Mountain View", 37.39, -122.08),
        city("US", "Mountain View", 37.39, -122.08),
        city("US", "Mountain View", 37.39, -122.08),
    ];
    let st = state(rows, labels);
    let p = proj();
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 1, "one deduped arc per city");
    let arc = &plan[0];
    assert_eq!(arc.count, 3, "the aggregated count rides the arc");
    assert_eq!(arc.city.as_deref(), Some("Mountain View"));
    // Zero jitter: the marker sits on the exact city point.
    assert_eq!(arc.at, p.project(-122.08, 37.39).expect("in crop"));
    assert_eq!(
        map_2d::hover::tooltip_lines(&plan, 0)[0],
        "Mountain View, US · 3"
    );
}

/// G1(b): two rows in *different* cities of the same country produce two
/// distinct arcs at their respective exact coordinates (the dedupe key is
/// `(city, cc)`, never the bare cc).
#[test]
fn map2d_two_cities_same_country_land_distinctly() {
    let rows = vec![est_row([8, 8, 8, 4]), est_row([8, 8, 8, 5])];
    let labels = vec![
        city("US", "Ashburn", 39.04, -77.49),
        city("US", "Mountain View", 37.39, -122.08),
    ];
    let st = state(rows, labels);
    let p = proj();
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 2, "two cities → two arcs");
    // First-appearance order, each on its own exact coordinate.
    assert_eq!(plan[0].at, p.project(-77.49, 39.04).expect("in crop"));
    assert_eq!(plan[1].at, p.project(-122.08, 37.39).expect("in crop"));
    assert_ne!(plan[0].at, plan[1].at);
    assert_eq!(plan[0].count, 1);
    assert_eq!(plan[1].count, 1);
}

/// G1 filter semantics: a deduped arc is crisp when *any* row in its group
/// matches the active filter (dim-not-hide at the group level).
#[test]
fn deduped_arc_is_crisp_when_any_group_row_matches() {
    let rows = vec![
        est_row_as([8, 8, 8, 6], "discord"),
        est_row_as([8, 8, 8, 7], "firefox"),
    ];
    let labels = vec![
        city("US", "Ashburn", 39.04, -77.49),
        city("US", "Ashburn", 39.04, -77.49),
    ];
    let mut st = state(rows, labels);
    let p = proj();
    // No filter → the single deduped arc is crisp.
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 1);
    assert!(plan[0].crisp);
    // The discord filter: the group holds a discord row → still crisp.
    st.set_process(Some("discord"));
    let plan = map_2d::arc_plan(&st, p);
    assert!(plan[0].crisp, "any group row match keeps the arc crisp");
    // A filter the group does not carry → dimmed, never hidden.
    st.set_process(Some("node"));
    let plan = map_2d::arc_plan(&st, p);
    assert_eq!(plan.len(), 1, "the lens hides nothing");
    assert!(!plan[0].crisp);
}

/// G1 on the globe: same-city rows fold into one near-side arc at the exact
/// landing (count 3); a same-city group on the far side stays one far tally.
#[test]
fn globe_dedupe_same_city_rows() {
    let rows = vec![
        est_row([8, 8, 8, 1]),
        est_row([8, 8, 8, 2]),
        est_row([8, 8, 8, 3]),
    ];
    let labels = vec![
        city("US", "Mountain View", 37.39, -122.08),
        city("US", "Mountain View", 37.39, -122.08),
        city("US", "Mountain View", 37.39, -122.08),
    ];
    let st = state(rows, labels);
    let o = ortho();
    let plan = globe_3d::arc_plan(&st, &o);
    assert_eq!(plan.near.len(), 1, "one deduped arc per city");
    assert_eq!(plan.near[0].to, (37.39, -122.08), "the exact landing");
    assert_eq!(plan.near[0].count, 3);
    assert!(plan.far.is_empty());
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
