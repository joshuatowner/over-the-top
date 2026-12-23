//! FU3 sunburst tests: `Σθ = 2π` conservation, `θ ∝ v` scaling,
//! monotone size→angle order, the minimum-cutoff floor (feasible clamp +
//! infeasible fallback), zero-value degradation, and the sqrt-depth
//! area-honest ring radii (FU1 §5.2 worked checks).

use std::f64::consts::TAU;

use super::{sunburst_ring_radii, sunburst_rings, sunburst_spans};

const EPS: f64 = 1e-9;

/// R05 ring-1 story: the seven sized home entries, size-desc.
const HOME: &[f64] = &[52.3, 31.0, 18.4, 11.4, 9.6, 4.2, 1.1];

#[test]
fn spans_conserve_the_full_turn_and_scale_with_value() {
    let arcs = sunburst_spans(HOME, 0.0);
    assert_eq!(arcs.len(), HOME.len());
    assert!((arcs[0].start).abs() <= EPS, "ring starts at 12 o'clock");
    let sum: f64 = arcs.iter().map(|a| a.span()).sum();
    assert!((sum - TAU).abs() <= EPS, "Σθ = 2π, got {sum}");
    let total: f64 = HOME.iter().sum();
    let k = TAU / total;
    for (a, v) in arcs.iter().zip(HOME) {
        assert!(
            (a.span() - v * k).abs() <= EPS,
            "θ ∝ v: {} vs {}",
            a.span(),
            v * k
        );
    }
}

#[test]
fn spans_are_monotone_clockwise_for_sorted_input() {
    let arcs = sunburst_spans(HOME, 0.0);
    for w in arcs.windows(2) {
        assert!(w[0].span() >= w[1].span(), "size→angle order");
        assert!(w[0].end <= w[1].start + EPS, "arcs tile without overlap");
        assert!(
            (w[0].end - w[1].start).abs() <= EPS,
            "arcs tile without gaps"
        );
    }
}

#[test]
fn min_arc_floors_small_slices_and_renormalizes_the_kept() {
    // Feasible floor: [80,10,5,2,1,1,1] @ 5° floors the three 1s; the
    // kept four renormalize into 360−15 = 345°.
    let values = [80.0, 10.0, 5.0, 2.0, 1.0, 1.0, 1.0];
    let min = 5.0f64.to_radians();
    let arcs = sunburst_spans(&values, min);
    let sum: f64 = arcs.iter().map(|a| a.span()).sum();
    assert!((sum - TAU).abs() <= EPS, "Σθ = 2π after floor, got {sum}");
    for a in &arcs {
        assert!(a.span() >= min - EPS, "no slice below the floor");
    }
    // Clamped slices sit exactly at the floor; kept ones scale uniformly
    // into the remainder: span_i = v_i·(2π − 3·min) / Σ_kept_v.
    let kept_total = (TAU - 3.0 * min) / 97.0;
    for (a, v) in arcs.iter().zip(&values[0..4]) {
        assert!(
            (a.span() - v * kept_total).abs() <= EPS,
            "kept renormalize: {} vs {}",
            a.span(),
            v * kept_total
        );
    }
    for a in &arcs[4..] {
        assert!((a.span() - min).abs() <= EPS, "floored at min_arc");
    }
    // Monotone order survives the floor.
    for w in arcs.windows(2) {
        assert!(w[0].span() >= w[1].span() - EPS);
    }
}

#[test]
fn min_arc_infeasible_falls_back_to_raw_proportions() {
    // 200 sub-floor slices @ 2° cannot fit the circle (400° > 360°):
    // honest degradation to raw θ ∝ v, still conserving Σθ = 2π.
    let mut values = vec![100.0];
    values.extend(std::iter::repeat_n(1.0, 200));
    let arcs = sunburst_spans(&values, 2.0f64.to_radians());
    let total: f64 = values.iter().sum();
    for (a, v) in arcs.iter().zip(&values) {
        assert!(
            (a.span() - TAU * v / total).abs() <= EPS,
            "infeasible floor degrades to raw θ ∝ v"
        );
    }
    let sum: f64 = arcs.iter().map(|a| a.span()).sum();
    assert!((sum - TAU).abs() <= EPS);
}

#[test]
fn zero_and_negative_values_get_zero_width_arcs() {
    let arcs = sunburst_spans(&[5.0, 0.0, -2.0, 5.0], 0.5f64.to_radians());
    assert!((arcs[0].span() - TAU / 2.0).abs() <= EPS);
    assert!(
        (arcs[1].start - arcs[1].end).abs() <= EPS,
        "zero slice empty"
    );
    assert!(
        (arcs[2].start - arcs[2].end).abs() <= EPS,
        "negative slice empty"
    );
    assert!((arcs[3].span() - TAU / 2.0).abs() <= EPS);
    let sum: f64 = arcs.iter().map(|a| a.span()).sum();
    assert!((sum - TAU).abs() <= EPS);
}

#[test]
fn empty_and_all_zero_inputs_degenerate_cleanly() {
    assert!(sunburst_spans(&[], 0.0).is_empty());
    let arcs = sunburst_spans(&[0.0, 0.0], 1.0);
    assert_eq!(arcs.len(), 2);
    assert!(arcs.iter().all(|a| a.span() == 0.0), "no fake angle");
}

#[test]
fn ring_radii_are_sqrt_spaced_and_hole_clamped() {
    // d3 equal-width bands would give r = hole + (R−hole)·d/D; the
    // area-honest spacing keeps Δ(r²) constant per band instead.
    let r = sunburst_ring_radii(1.0, 0.25, 3);
    assert_eq!(r.len(), 4);
    assert!((r[0] - 0.25).abs() <= EPS, "inner boundary = hole");
    assert!((r[3] - 1.0).abs() <= EPS, "outer boundary = R");
    let bands: Vec<f64> = r.windows(2).map(|w| w[1] * w[1] - w[0] * w[0]).collect();
    for w in bands.windows(2) {
        assert!(
            (w[0] - w[1]).abs() <= 1e-12,
            "Δ(r²) constant per band: {bands:?}"
        );
    }
    let d0 = sunburst_ring_radii(1.0, 0.3, 0);
    assert_eq!(d0, vec![0.3], "zero rings = single boundary");
    let clamped = sunburst_ring_radii(1.0, 4.0, 2);
    assert!((clamped[0] - 1.0).abs() <= EPS, "hole clamped to outer");
}

#[test]
fn bands_are_area_honest_across_depths() {
    // Same value at every depth → same band area (d3 equal-width bands
    // would under-represent inner rings by the 1:3:5 odd factor).
    let rings = sunburst_rings(&[&[100.0], &[100.0], &[100.0]], 1.0, 0.0, 0.0);
    let areas: Vec<f64> = rings
        .iter()
        .map(|ring| {
            ring.arcs
                .iter()
                .map(|a| a.span() / 2.0 * (ring.outer * ring.outer - ring.inner * ring.inner))
                .sum::<f64>()
        })
        .collect();
    for a in &areas[1..] {
        assert!((areas[0] - a).abs() <= 1e-12, "band areas equal: {areas:?}");
    }
    // Area ∝ value holds per band: 2:1 values → 2:1 areas at any depth.
    let rings = sunburst_rings(&[&[2.0, 1.0], &[2.0, 1.0]], 1.0, 0.0, 0.0);
    for ring in &rings {
        let a0 = ring.arcs[0].span() / 2.0 * (ring.outer * ring.outer - ring.inner * ring.inner);
        let a1 = ring.arcs[1].span() / 2.0 * (ring.outer * ring.outer - ring.inner * ring.inner);
        assert!((a0 / a1 - 2.0).abs() <= 1e-12, "sector area ∝ bytes");
    }
}

#[test]
fn rings_bundle_matches_spans_and_radii() {
    let ring_vals: [&[f64]; 2] = [HOME, &[31.7, 18.5, 2.1]];
    let rings = sunburst_rings(&ring_vals, 240.0, 48.0, 0.01);
    assert_eq!(rings.len(), 2);
    let radii = sunburst_ring_radii(240.0, 48.0, 2);
    for (d, ring) in rings.iter().enumerate() {
        assert!((ring.inner - radii[d]).abs() <= EPS);
        assert!((ring.outer - radii[d + 1]).abs() <= EPS);
        assert_eq!(ring.arcs, sunburst_spans(ring_vals[d], 0.01));
    }
    assert!(
        !rings[0].arcs.is_empty(),
        "rings carry their arc allocation"
    );
    assert_eq!(rings[1].arcs.len(), 3, "ring 2 = drilled branch children");
}
