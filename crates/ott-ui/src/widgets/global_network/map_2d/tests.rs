//! GN4 unit tests: the plate-carrée projection + crop, the rasterised land
//! mask contract, the EST-only country tally, the arc plan (fan-out jitter,
//! dim-not-hide crispness) and the bezier bow/tessellation seams.

use eframe::egui::{pos2, vec2, Rect};

use super::{
    arc_plan, bezier_points, bow_controls, bow_controls_fit, centroid, contained, est_tally,
    jitter, mask, Projection, ARC_PAD, HOME_LAT, HOME_LON, HOME_PAD, LAT_BOT, LAT_TOP, MARKER_PAD,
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
    assert!(mask::is_land(95, 19), "Germany is land");
    assert!(mask::is_land(40, 25), "US is land");
    assert!(mask::is_land(156, 57), "Australia is land");
    // Mid-Pacific / mid-Atlantic are ocean.
    assert!(!mask::is_land(20, 44), "mid-Pacific is ocean");
    assert!(!mask::is_land(65, 44), "mid-Atlantic is ocean");
    assert!(!mask::is_land(999, 3), "out-of-range degrades");
    // The 2° grid holds a plausible continent budget (raster = 6287).
    let dots = mask::land_dots();
    assert!(dots > 5500 && dots < 7000, "land dots = {dots}");
}

/// QW5a alignment contract: every named city projects inside the lens body
/// and its containing 2° mask cell is land — an endpoint ring can never float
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
        // QW5c: the coastline-legibility set on the upgraded 2° mask.
        ("Dublin", 53.35, -6.26),
        ("Osaka", 34.69, 135.5),
        ("Rome", 41.89, 12.49),
    ];
    for (name, lat, lon) in cities {
        let at = p
            .project(lon, lat)
            .unwrap_or_else(|| panic!("{name} sits in the crop"));
        assert!(
            p.body.contains(at),
            "{name} projects inside the lens body, got {at}"
        );
        let col = ((lon + 180.0) / mask::STEP) as usize;
        let row = ((90.0 - lat) / mask::STEP) as usize;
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
        let col = ((lon + 180.0) / mask::STEP) as usize;
        let row = ((90.0 - lat) / mask::STEP) as usize;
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

/// QW5b containment contract: extreme high-latitude (CA/GB/IE/NL/DE) and
/// cross-ocean (AU/SG/BR) endpoints keep every marker and arc pixel inside
/// the lens body — at the full sheet's geometry, the screenshot's compact
/// mini (593×203), a starved compact rect and a degenerate 60×60 body alike.
#[test]
fn arcs_and_markers_stay_inside_the_lens_body() {
    let bodies = [
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1276.0, 672.0)),
        Rect::from_min_size(pos2(22.0, 47.0), vec2(593.0, 203.0)),
        Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 120.0)),
        Rect::from_min_size(pos2(0.0, 0.0), vec2(60.0, 60.0)),
    ];
    let all_cc = [
        "US", "CA", "BR", "GB", "FR", "DE", "NL", "IE", "SG", "JP", "KR", "CN", "IN", "AU",
    ];
    for body in bodies {
        let p = Projection::new(body);
        let home = contained(
            p.project(HOME_LON, HOME_LAT)
                .expect("home sits in the crop"),
            body,
            HOME_PAD,
        );
        // The crosshair ticks reach 11px + stroke: the contained centre
        // keeps them all inside the frame.
        assert!(
            body.shrink(11.5).contains(home),
            "home {home} escapes the crosshair budget in {body}"
        );
        for cc in all_cc {
            let (lat, lon) = centroid(cc).expect("table entry");
            let Some(base) = p.project(lon, lat) else {
                continue;
            };
            for ordinal in 1..=14 {
                let at = jitter(base, ordinal, body);
                assert!(
                    body.shrink(MARKER_PAD - 1.0).contains(at),
                    "{cc} #{ordinal} marker {at} escapes {body}"
                );
                let (c0, c1) = bow_controls_fit(home, at, body);
                let pts = bezier_points(home, c0, c1, at);
                assert!(
                    pts.iter().all(|q| body.shrink(1.0).contains(*q)),
                    "{cc} #{ordinal} arc escapes {body}"
                );
            }
        }
    }
}

/// The bow-fit seam is lossless when the sweep fits (the full sheet keeps
/// its exact r2 arcs) and pulls the controls back inside a starved body
/// otherwise (QW5b: the ideal sweep left the top edge there).
#[test]
fn bow_fit_is_lossless_when_it_fits_and_tightens_otherwise() {
    let roomy = Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 400.0));
    let (p0, p1) = (pos2(212.0, 110.0), pos2(314.0, 83.0));
    let ideal = bow_controls(p0, p1);
    let fitted = bow_controls_fit(p0, p1, roomy);
    assert!(
        (ideal.0.x - fitted.0.x).abs() < 0.001
            && (ideal.0.y - fitted.0.y).abs() < 0.001
            && (ideal.1.x - fitted.1.x).abs() < 0.001
            && (ideal.1.y - fitted.1.y).abs() < 0.001,
        "a roomy body keeps the ideal bow byte-identical: {ideal:?} vs {fitted:?}"
    );
    let tight = Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 40.0));
    let (t0, t1) = bow_controls_fit(pos2(35.0, 11.0), pos2(100.0, 7.0), tight);
    assert!(
        tight.shrink(ARC_PAD).contains(t0) && tight.shrink(ARC_PAD).contains(t1),
        "the starved body pulls the sweep back inside: c0 {t0}, c1 {t1}"
    );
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
