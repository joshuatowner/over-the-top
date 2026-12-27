//! T2: the equal-area Fibonacci land surface — the spacing contract. The old
//! 2° lat/lon-grid resample converged toward the poles (0.35° meridian
//! spacing at 80°N vs 2° at the equator → vertical meridian lines); the
//! Fibonacci resample keeps nearest-neighbour angular spacing uniform across
//! every latitude band, land points and raw generator alike.

use super::land::{fib_latlon, is_land_cell, FIB_COUNT};

/// Unit vector of `(lat, lon)` degrees — the great-circle distance input.
fn unit(lat: f32, lon: f32) -> [f32; 3] {
    let (p, l) = (lat.to_radians(), lon.to_radians());
    [p.cos() * l.cos(), p.cos() * l.sin(), p.sin()]
}

/// All Fibonacci land points as `(lat, lon)` degrees — the surface's source
/// set through the 2° mask.
fn land_points() -> Vec<(f32, f32)> {
    (0..FIB_COUNT)
        .map(fib_latlon)
        .filter(|&(lat, lon)| is_land_cell(lat, lon))
        .collect()
}

/// Median nearest-neighbour angular distance (degrees) of the band's points
/// (strided to keep the brute-force sweep cheap) against *every* point of
/// `pts` — the local-spacing measure; pass the raw samples to test the
/// generator mask-independent.
fn median_nn_deg(pts: &[(f32, f32)], band: impl Fn(f32) -> bool, stride: usize) -> f32 {
    let all: Vec<[f32; 3]> = pts.iter().map(|&(lat, lon)| unit(lat, lon)).collect();
    let mut nn: Vec<f32> = pts
        .iter()
        .enumerate()
        .filter(|(i, &(lat, _))| i % stride == 0 && band(lat))
        .map(|(_, &(lat, lon))| {
            let v = unit(lat, lon);
            // Nearest neighbour = the largest cosine (monotone in angle):
            // skip the point itself (cos ≈ 1) and convert once at the end.
            let best = all
                .iter()
                .map(|w| v[0] * w[0] + v[1] * w[1] + v[2] * w[2])
                .filter(|d| *d < 0.999_999)
                .fold(f32::MIN, f32::max);
            best.clamp(-1.0, 1.0).acos().to_degrees()
        })
        .collect();
    nn.sort_by(f32::total_cmp);
    nn[nn.len() / 2]
}

/// T2 contract: the median nearest-neighbour spacing of equatorial
/// (`|lat| < 20°`) and high-latitude (`|lat| > 60°`) land points stays within
/// a few percent of each other — equal-area spacing on the whole sphere. The
/// old grid ran 2.0° at the equator vs 0.35° at 80°N (≈6×); this does not.
#[test]
fn land_spacing_is_uniform_across_latitude_bands() {
    let pts = land_points();
    let eq = median_nn_deg(&pts, |lat| lat.abs() < 20.0, 1);
    let hi = median_nn_deg(&pts, |lat| lat.abs() > 60.0, 1);
    assert!(
        eq > 1.0 && hi > 1.0,
        "bands carry land at a real pitch (eq {eq:.2}°, hi {hi:.2}°)"
    );
    let ratio = (hi / eq).max(eq / hi);
    assert!(
        ratio < 1.25,
        "band spacing diverges: eq {eq:.3}° vs hi {hi:.3}° (ratio {ratio:.3})"
    );
}

/// The raw generator (pre-mask) is equal-area pole-to-pole: band spacing
/// uniform, coverage down to ±90°, longitudes wrapped into [−180, 180].
#[test]
fn fib_generator_is_equal_area_and_pole_to_pole() {
    let pts: Vec<(f32, f32)> = (0..FIB_COUNT).map(fib_latlon).collect();
    assert!(
        pts.iter()
            .all(|&(lat, lon)| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)),
        "samples stay on the sphere"
    );
    let (north, south) = pts
        .iter()
        .map(|p| p.0)
        .fold((f32::MIN, f32::MAX), |(n, s), lat| (n.max(lat), s.min(lat)));
    assert!(
        north > 89.0 && south < -89.0,
        "pole-to-pole coverage: {north:.2}° / {south:.2}°"
    );
    let eq = median_nn_deg(&pts, |lat| lat.abs() < 20.0, 7);
    let hi = median_nn_deg(&pts, |lat| lat.abs() > 60.0, 7);
    let ratio = (hi / eq).max(eq / hi);
    assert!(
        ratio < 1.15,
        "raw spacing diverges: eq {eq:.3}° vs hi {hi:.3}° (ratio {ratio:.3})"
    );
}
