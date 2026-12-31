//! U2 unit tests: the elevated great-circle geometry — endpoints pinned
//! exactly on the sphere surface (matching the surface seam [`Ortho::project`]),
//! the clean mid-arc lift within the omega-scaled ceiling, the camera-frame
//! occlusion rule (behind the opaque disc vs. arching above the limb) and the
//! "lines above the globe" arch riding over the rim inside the body.

use eframe::egui::{pos2, vec2, Rect};

use super::arcs::{self, LIFT_MAX, LIFT_MIN, LIFT_SPAN};
use super::{arc_plan, GlobeView, Ortho};
use crate::widgets::global_network::{map_2d, GlobalNetworkState};

/// The design home geography — every globe sweep starts here (QW6b).
const HOME_GEO: (f32, f32) = (map_2d::HOME_LAT, map_2d::HOME_LON);

/// A fixed 740×500 lens body at the origin (the `tests.rs` geometry).
fn ortho() -> Ortho {
    Ortho::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(740.0, 500.0)),
        GlobeView::default(),
    )
}

/// The world-space unit vector of `(lat, lon)` degrees — the `arcs::unit`
/// frame, rebuilt here so the seam stays private.
fn world(lat: f32, lon: f32) -> [f64; 3] {
    let (p, l) = (lat.to_radians() as f64, lon.to_radians() as f64);
    [p.cos() * l.cos(), p.cos() * l.sin(), p.sin()]
}

/// The world-space norm of a sample (the distance from the sphere centre).
fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The sharpest interior turn (degrees) of a polyline — the tent detector:
/// a few-sample triangle folds 60°–135° at its apex, while a densely
/// subdivided smooth curve stays gentle everywhere.
fn max_turn_deg(pts: &[[f64; 3]]) -> f64 {
    let mut worst: f64 = 0.0;
    for w in pts.windows(3) {
        let v1 = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let v2 = [w[2][0] - w[1][0], w[2][1] - w[1][1], w[2][2] - w[1][2]];
        let cos = (v1[0] * v2[0] + v1[1] * v2[1] + v1[2] * v2[2]) / (norm(v1) * norm(v2));
        worst = worst.max(cos.clamp(-1.0, 1.0).acos().to_degrees());
    }
    worst
}

/// The mock fixture's destination list (lat, lon) centroids.
fn dest(cc: &str) -> (f32, f32) {
    map_2d::centroid(cc).expect("the centroid table carries the cc")
}

/// U2 (a): the sine envelope pins both endpoints strictly on the sphere
/// surface — the first/last samples carry unit norm, and the run starts and
/// ends **exactly** on the surface seam's projections (the marker pixels):
/// the elevated arc never starts or ends in space.
#[test]
fn arc_endpoints_sit_exactly_on_the_sphere_surface() {
    let o = ortho();
    let home_at = o
        .project(map_2d::HOME_LON, map_2d::HOME_LAT)
        .expect("home is the view centre");
    // Near-side destinations: the run's two ends ARE the marker pixels.
    for to in [dest("GB"), dest("BR"), (10.0, -60.0)] {
        let pts = arcs::elevated_arc(HOME_GEO, to);
        assert!(
            (norm(pts[0]) - 1.0).abs() < 1e-12,
            "the start sample sits on the surface"
        );
        let last = pts.last().expect("the arc carries samples");
        assert!(
            (norm(*last) - 1.0).abs() < 1e-12,
            "the end sample sits on the surface"
        );
        let runs = arcs::great_circle_runs(&o, HOME_GEO, to);
        assert_eq!(runs.len(), 1, "a near-side sweep draws one run");
        let run = &runs[0];
        assert!(
            (run[0] - home_at).length() < 1e-3,
            "the run starts exactly on the home marker"
        );
        let landing = o.project(to.1, to.0).expect("the landing is near");
        let end = run.last().expect("the run carries points");
        assert!(
            (*end - landing).length() < 1e-3,
            "the run ends exactly on the landing marker"
        );
    }
    // The far-side landing samples stay on the surface too — only the
    // projection occludes it (the run dives behind the disc, never floats).
    let pts = arcs::elevated_arc(HOME_GEO, dest("JP"));
    assert!((norm(pts[0]) - 1.0).abs() < 1e-12);
    assert!((norm(*pts.last().expect("samples")) - 1.0).abs() < 1e-12);
}

/// U2 (b): the mid-arc lifts cleanly above the surface — the sample nearest
/// t=0.5 rides at ~`1 + h` (the full lift), no sample dips below the surface
/// or exceeds the [`LIFT_MAX`] ceiling, and the lift scales with the sweep
/// angle (clamped at both ends).
#[test]
fn mid_arc_lifts_above_the_surface_within_the_ceiling() {
    for cc in ["GB", "BR", "JP"] {
        let to = dest(cc);
        let pts = arcs::elevated_arc(HOME_GEO, to);
        let a = world(HOME_GEO.0, HOME_GEO.1);
        let b = world(to.0, to.1);
        let omega = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
            .clamp(-1.0, 1.0)
            .acos();
        let h = arcs::lift(omega);
        // The middle sample sits within half a step of t=0.5 — the sine
        // envelope keeps it at ≥ 99% of the full lift.
        let mid = pts[pts.len() / 2];
        assert!(
            norm(mid) > 1.0 + h * 0.99,
            "{cc}: the mid-arc lifts to ~1 + h ({:.4})",
            norm(mid)
        );
        for v in &pts {
            assert!(
                norm(*v) >= 1.0 - 1e-12,
                "{cc}: no sample dips below the surface"
            );
            assert!(
                norm(*v) <= 1.0 + LIFT_MAX + 1e-12,
                "{cc}: no sample exceeds the lift ceiling"
            );
        }
    }
    // The lift floor → span → ceiling grammar.
    assert!((arcs::lift(0.0) - LIFT_MIN).abs() < 1e-12, "the floor");
    assert!(
        arcs::lift(0.25 * std::f64::consts::PI) < arcs::lift(0.5 * std::f64::consts::PI),
        "the lift grows with the sweep"
    );
    assert!(
        arcs::lift(0.5 * std::f64::consts::PI) < arcs::lift(0.9 * std::f64::consts::PI),
        "the lift keeps growing"
    );
    assert!(
        (arcs::lift(std::f64::consts::PI) - (LIFT_MIN + LIFT_SPAN)).abs() < 1e-12,
        "a hemisphere sweep rides the span"
    );
    assert!(
        (arcs::lift(2.0 * std::f64::consts::PI) - LIFT_MAX).abs() < 1e-12,
        "the ceiling clamps"
    );
}

/// U2 (c): the camera-frame occlusion rule — a sample behind the opaque disc
/// (`z <= 0 && x² + y² <= 1`) is occluded (`None`); a sample arching above
/// the silhouette limb (`x² + y² > 1`) draws even on the far side; and on
/// the surface the rule rides [`Ortho::project`] exactly (one seam, one
/// projection).
#[test]
fn behind_disc_points_occlude_and_limb_arches_draw() {
    let o = ortho();
    // The view axis points at the design home; its antipode sits dead behind
    // the disc centre (z = −1, x² + y² = 0) — occluded.
    let antipode = world(-map_2d::HOME_LAT, map_2d::HOME_LON + 180.0);
    assert!(
        o.project_vec(antipode).is_none(),
        "the antipode hides behind the disc"
    );
    // On the silhouette, lifted 10% above the surface: the arch clears the
    // limb (x² + y² = 1.21 > 1) and draws at 1.1 × radius from the centre.
    let e = world(0.0, map_2d::HOME_LON + 90.0);
    let lifted_rim = [1.1 * e[0], 1.1 * e[1], 1.1 * e[2]];
    let p = o
        .project_vec(lifted_rim)
        .expect("the limb arch draws — x² + y² > 1");
    let d = (p - o.at).length();
    assert!(
        (d - 1.1 * o.radius).abs() < 0.01 * o.radius,
        "the limb arch rides at 1.1R ({d:.1} vs {:.1})",
        1.1 * o.radius
    );
    // 130° from the axis (deep far side): lifted 5% the sample is still
    // behind the disc (x² + y² = 0.65 ≤ 1) — occluded; lifted 35% it clears
    // the limb (x² + y² = 1.07 > 1) — the far-side arch draws above the rim.
    let deep = world(-89.3, map_2d::HOME_LON);
    assert!(
        o.project_vec([1.05 * deep[0], 1.05 * deep[1], 1.05 * deep[2]])
            .is_none(),
        "a low lift stays behind the disc"
    );
    let far_arch = o
        .project_vec([1.35 * deep[0], 1.35 * deep[1], 1.35 * deep[2]])
        .expect("a high lift arches above the limb");
    assert!(
        (far_arch - o.at).length() > o.radius,
        "the far-side arch rides above the rim"
    );
    // On the near-side surface the two seams agree exactly.
    let near = world(10.0, -60.0);
    let via_vec = o.project_vec(near).expect("the near side draws");
    let via_ll = o.project(-60.0, 10.0).expect("the near side draws");
    assert!(
        (via_vec - via_ll).length() < 1e-3,
        "project_vec rides project exactly on the surface"
    );
}

/// U2: the "lines above the globe" are back — the far destinations' elevated
/// stubs in the default view arch visibly above the rim (the run leaves the
/// disc), while every drawn sample stays inside the reserved headroom and the
/// lens body (the disc radius carries the lift, so nothing clips the frame).
#[test]
fn far_stubs_arch_above_the_rim_inside_the_body() {
    let o = ortho();
    let plan = arc_plan(&GlobalNetworkState::mock(), &o);
    assert!(!plan.far_arcs.is_empty(), "the mock hides JP + SG far-side");
    let mut arched = 0;
    for fa in &plan.far_arcs {
        for run in arcs::great_circle_runs(&o, HOME_GEO, fa.to) {
            for p in &run {
                assert!(o.body.contains(*p), "the arch stays inside the body");
                assert!(
                    (*p - o.at).length() as f64 <= (1.0 + LIFT_MAX) * o.radius as f64 + 0.5,
                    "the arch stays inside the reserved headroom"
                );
            }
            if run.iter().any(|p| (*p - o.at).length() > o.radius) {
                arched += 1;
            }
        }
    }
    assert!(
        arched > 0,
        "the far sweep arches above the rim — the 3D lines are back"
    );
}

/// Q3: the smooth minimum subdivision — every arc, however short its angular
/// span, carries at least [`arcs::ARC_MIN_STEPS`] segments (the old 3°-only
/// step count sampled a 3° sweep at 3 points — a straight-edged triangle),
/// and once the per-degree grammar clears the floor it keeps governing (the
/// long arcs keep their 3° sampling). The degenerate guards still sample
/// nothing. Equator hops carry the exact sweep (Δlon on the equator = ω).
#[test]
fn every_arc_carries_a_smooth_minimum_subdivision() {
    assert_eq!(arcs::ARC_MIN_STEPS, 16, "the minimum subdivision floor");
    // The floor governs every short span …
    for hop_deg in [0.5, 1.0, 2.0, 3.0, 6.0, 12.0, 24.0, 45.0] {
        let pts = arcs::elevated_arc((0.0, 0.0), (0.0, hop_deg as f32));
        assert!(
            pts.len() > arcs::ARC_MIN_STEPS,
            "a {hop_deg}° hop carries the floor ({} samples)",
            pts.len()
        );
    }
    // … and the 3° grammar takes over once it clears the floor.
    for (hop_deg, min_samples) in [(60.0, 21usize), (90.0, 31), (170.0, 58)] {
        let pts = arcs::elevated_arc((0.0, 0.0), (0.0, hop_deg as f32));
        assert!(
            pts.len() >= min_samples,
            "a {hop_deg}° hop keeps the 3° grammar ({} samples)",
            pts.len()
        );
    }
    // The coincident guard still samples nothing (the marker paints it).
    assert!(arcs::elevated_arc((0.0, 0.0), (0.0, 0.0)).is_empty());
}

/// Q3: short hops read as crisp smooth curves, not straight-edged triangles
/// — the old 3°-only tessellation folded a 6° sweep into 4 samples with a
/// ~60° apex fold (a 3° sweep: 3 samples, a ~135° triangle). With the
/// minimum subdivision every interior vertex turns gently and the arch keeps
/// its full lift under the smoothly omega-scaled [`arcs::lift`].
#[test]
fn short_hops_curve_smoothly_instead_of_tenting() {
    for hop_deg in [6.0f64, 12.0, 20.0] {
        let pts = arcs::elevated_arc((0.0, 0.0), (0.0, hop_deg as f32));
        // The arch is present: the mid-sample rides the full lift.
        let mid = pts[pts.len() / 2];
        assert!(
            norm(mid) > 1.0 + arcs::lift(hop_deg.to_radians()) * 0.99,
            "the {hop_deg}° hop arches (norm {:.4})",
            norm(mid)
        );
        // Smooth: no interior vertex folds sharply (the old tents folded
        // 44°–135°; a densely subdivided curve stays gentle everywhere).
        let worst = max_turn_deg(&pts);
        assert!(
            worst < 30.0,
            "the {hop_deg}° hop curves smoothly (worst fold {worst:.1}°)"
        );
    }
}
