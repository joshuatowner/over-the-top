//! GN4 unit tests: the plate-carrée projection + crop, the rasterised land
//! mask contract, the EST-only country tally, the arc plan (fan-out jitter,
//! dim-not-hide crispness) and the bezier bow/tessellation seams.

use eframe::egui::{pos2, vec2, Rect};

use super::{
    arc_plan, bezier_points, bow_controls, centroid, est_tally, mask, Projection, HOME_LAT,
    HOME_LON, LAT_BOT, LAT_TOP,
};
use crate::widgets::global_network::{GlobalNetworkState, LOCAL, UNRESOLVED};

/// The deterministic E15 §6 mock sheet.
fn mock() -> GlobalNetworkState {
    GlobalNetworkState::mock()
}

/// A fixed 720×400 body at the origin (the 2:1-ish lens geometry).
fn proj() -> Projection {
    Projection::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0)))
}

/// The projection is true plate carrée inside the +78..−58 crop and honest
/// `None` outside it (the r2 sheet's framing).
#[test]
fn projection_maps_the_crop_honestly() {
    let p = proj();
    let home = p.project(HOME_LON, HOME_LAT).expect("home in crop");
    // lon −74 → (106/360)·720 = 212; lat 40.7 → ((78−40.7)/136)·400 ≈ 109.7.
    assert!((home.x - 212.0).abs() < 0.5, "home x = {home}");
    assert!((home.y - 109.7).abs() < 0.5, "home y = {home}");
    assert!(p.project(0.0, LAT_TOP).is_some(), "crop top is inside");
    assert!(p.project(0.0, 85.0).is_none(), "above the crop");
    assert!(p.project(0.0, LAT_BOT - 1.0).is_none(), "below the crop");
    // The equator lands mid-crop.
    let eq = p.project(0.0, 0.0).expect("equator");
    assert!((eq.y - (LAT_TOP / (LAT_TOP - LAT_BOT)) * 400.0).abs() < 0.5);
}

/// The rasterised mask recognises the continents and the open ocean.
#[test]
fn land_mask_marks_continents_and_oceans() {
    // DE (~10.5°E, 49.5°N), US (~−100.5°W, 40.5°N), AU (~133.5°E, −25.5°S).
    assert!(mask::is_land(63, 13), "Germany is land");
    assert!(mask::is_land(26, 16), "US is land");
    assert!(mask::is_land(104, 38), "Australia is land");
    // Mid-Pacific / mid-Atlantic are ocean.
    assert!(!mask::is_land(13, 29), "mid-Pacific is ocean");
    assert!(!mask::is_land(43, 29), "mid-Atlantic is ocean");
    assert!(!mask::is_land(999, 3), "out-of-range degrades");
    // The 3° grid holds a plausible continent budget (raster = 1523).
    let dots = mask::land_dots();
    assert!(dots > 1200 && dots < 1800, "land dots = {dots}");
}

/// QW5a alignment contract: every named city projects inside the lens body
/// and its containing 3° mask cell is land — an endpoint ring can never float
/// in a mask gap (the screenshots' ocean-dot misalignment).
#[test]
fn known_cities_land_on_the_mask_inside_the_lens() {
    let p = proj();
    let cities = [
        ("New York", 40.7, -74.0),
        ("London", 51.5, -0.1),
        ("Tokyo", 35.7, 139.7),
        ("Sydney", -33.9, 151.2),
        ("San Francisco", 37.8, -122.4),
        ("São Paulo", -23.5, -46.6),
    ];
    for (name, lat, lon) in cities {
        let at = p
            .project(lon, lat)
            .unwrap_or_else(|| panic!("{name} sits in the crop"));
        assert!(
            p.body.contains(at),
            "{name} projects inside the lens body, got {at}"
        );
        let col = ((lon + 180.0) / 3.0) as usize;
        let row = ((90.0 - lat) / 3.0) as usize;
        assert!(
            mask::is_land(col, row),
            "{name} ({lat}°, {lon}°) falls on ocean cell ({row}, {col})"
        );
    }
}

/// The marker contract behind the arc plan: every centroid the table can
/// resolve sits on a land cell, so no resolvable country degrades to an
/// ocean dot on either lens (pop-out sheet or the embedded mini widget).
#[test]
fn centroid_markers_sit_on_land_cells() {
    for cc in [
        "US", "CA", "BR", "GB", "FR", "DE", "NL", "IE", "SG", "JP", "KR", "CN", "IN", "AU",
    ] {
        let (lat, lon) = centroid(cc).expect("table entry");
        let col = ((lon + 180.0) / 3.0) as usize;
        let row = ((90.0 - lat) / 3.0) as usize;
        assert!(
            mask::is_land(col, row),
            "{cc} centroid ({lat}°, {lon}°) is an ocean cell ({row}, {col})"
        );
    }
}

/// The tally counts ESTABLISHED rows only (the r2 `US 3` not `US 4`),
/// count-desc first-appearance, LOCAL then unresolved last.
#[test]
fn est_tally_is_established_only() {
    let tally = est_tally(&mock());
    let labels: Vec<&str> = tally.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(
        labels,
        vec!["US", "JP", "DE", "SG", "BR", "GB", "FR", LOCAL, UNRESOLVED]
    );
    assert_eq!(tally[0].1, 3);
    assert_eq!(tally[1].1, 2);
    assert_eq!(tally.iter().map(|(_, n)| n).sum::<usize>(), 12);
}

/// The arc plan plots every resolvable EST row (10 of 12: LOCAL + the
/// TEST-NET-3 unresolved stay ledger-only) and fans same-country rows out.
#[test]
fn arc_plan_fans_out_same_country_rows() {
    let plan = arc_plan(&mock(), proj());
    assert_eq!(plan.len(), 10);
    assert!(plan.iter().all(|a| a.cc != LOCAL && a.cc != UNRESOLVED));
    let jp: Vec<_> = plan.iter().filter(|a| a.cc == "JP").collect();
    assert_eq!(jp.len(), 2);
    assert_ne!(jp[0].at, jp[1].at, "same-country rows fan out");
    assert!(plan.iter().all(|a| a.crisp), "no filter → all crisp");
}

/// GN7 fan-out regression: every marker pair keeps clear of the 6px marker
/// diameter so the r2 sheet's dense clusters (US ×3 beside home, JP ×2) never
/// collide with each other, their cc labels or the home caption band.
#[test]
fn fan_out_markers_stay_separated() {
    let plan = arc_plan(&mock(), proj());
    for (i, a) in plan.iter().enumerate() {
        for b in &plan[i + 1..] {
            let d = (a.at - b.at).length();
            assert!(d > 8.0, "{} and {} markers only {d:.1}px apart", a.cc, b.cc);
        }
    }
}

/// Dim-not-hide on the map: the discord filter keeps 4 crisp arcs and dims
/// (never removes) the other 6.
#[test]
fn arc_plan_dims_without_hiding() {
    let mut state = mock();
    state.set_process(Some("discord"));
    let plan = arc_plan(&state, proj());
    assert_eq!(plan.len(), 10, "nothing is filtered out of the lens");
    assert_eq!(plan.iter().filter(|a| a.crisp).count(), 4);
    assert_eq!(plan.iter().filter(|a| a.crisp && a.cc == "DE").count(), 1);
}

/// The bow sweeps upward for horizontal targets and east for downward ones
/// (the r2 arcs' great-circle-like sweep); the bezier tessellation pins its
/// endpoints.
#[test]
fn bow_and_tessellation_seams() {
    let (c0, c1) = bow_controls(pos2(0.0, 0.0), pos2(200.0, 0.0));
    assert!(c0.y < 0.0 && c1.y < 0.0, "horizontal arcs bow up");
    let (c0, c1) = bow_controls(pos2(0.0, 0.0), pos2(0.0, 200.0));
    assert!(c0.x > 0.0 && c1.x > 0.0, "downward arcs bow east");
    let pts = bezier_points(
        pos2(1.0, 2.0),
        pos2(3.0, 0.0),
        pos2(5.0, 4.0),
        pos2(7.0, 6.0),
    );
    assert_eq!(pts.first(), Some(&pos2(1.0, 2.0)));
    assert_eq!(pts.last(), Some(&pos2(7.0, 6.0)));
}

/// Centroids resolve the r2 story's countries and degrade honestly on an
/// unknown cc (no marker, ledger-only — never a wrong dot).
#[test]
fn centroid_table_degrades_honestly() {
    for cc in ["US", "DE", "JP", "SG", "BR", "GB", "FR"] {
        assert!(centroid(cc).is_some(), "{cc} has a centroid");
    }
    assert!(centroid("ZZ").is_none());
    assert!(centroid(UNRESOLVED).is_none());
    assert!(centroid(LOCAL).is_none());
}
