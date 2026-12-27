//! QW6b: the globe's pure arc geometry — the fix for the user-reported
//! *"lines going into space"*. The old screen-space quadratic bezier pushed
//! its control point away from the disc centre (up to `BOW_MAX` px), so the
//! curve bulged past the rim on any chord running near the limb; the
//! same-country fan flung endpoint rings off the disc with no containment.
//!
//! Contract:
//!
//! - **Surface, not chord:** every arc is a true great-circle (slerp) between
//!   two sphere points, sampled and projected through [`Ortho::project`].
//!   A near-side sphere point's screen distance from the disc centre is
//!   `radius · sin θ` with `θ < 90°` — strictly inside the disc, so no drawn
//!   pixel can ever leave the rim.
//! - **Limb splits (hidden, not warped):** far-side samples break the run —
//!   the graticule's run grammar — so a great circle that dips behind the
//!   globe vanishes cleanly at the horizon instead of cutting across the disc.
//! - **Fan on the sphere:** the same-country fan-out rotates the centroid
//!   vector ([`fan_latlon`]), keeping every landing point on the surface —
//!   the marker can never fly off the disc and the slerp arc ends exactly on it.

use eframe::egui::Pos2;

use super::Ortho;

/// Sample step along each great circle (degrees of arc — the graticule's
/// sampling grammar).
pub const ARC_SAMPLE_DEG: f32 = 3.0;
/// Same-country fan radius base (degrees of arc — the reference-disc px
/// grammar `6 + 5k` px at ~4.1 px/°, QW6b).
pub const FAN_DEG_BASE: f32 = 1.5;
/// Same-country fan radius step per ordinal (degrees of arc).
pub const FAN_DEG_STEP: f32 = 1.2;
/// Coincident-endpoint guard (radians): a zero-length great circle has no
/// sweep — the marker already paints the point.
const COINCIDENT_EPS: f64 = 1e-6;
/// Antipodal-endpoint guard (radians): the great circle through exactly
/// antipodal points is not unique — no geometry draws (the marker still does).
const ANTIPODAL_EPS: f64 = 1e-4;

/// The Cartesian unit vector of a `(lat, lon)` point (degrees).
fn unit(lat: f32, lon: f32) -> [f64; 3] {
    let (p, l) = (lat.to_radians() as f64, lon.to_radians() as f64);
    [p.cos() * l.cos(), p.cos() * l.sin(), p.sin()]
}

/// [`unit`] inverted: the `(lat, lon)` degrees of a (near-unit) vector.
fn latlon(v: [f64; 3]) -> (f32, f32) {
    let lat = v[2].clamp(-1.0, 1.0).asin().to_degrees() as f32;
    let lon = v[1].atan2(v[0]).to_degrees() as f32;
    (lat, lon)
}

/// QW6b fan-out, on the sphere: later same-country rows walk a deterministic
/// ring around the centroid — `FAN_DEG_BASE + FAN_DEG_STEP·k` degrees of arc
/// at direction `k·2.4` rad (the 2D map's angle grammar, measured as a
/// rotation of the centroid vector along the geographic north/east tangent
/// basis). The landing point stays on the surface, so the marker ring can
/// never fly off the disc and the great-circle arc ends exactly on it.
/// Ordinal 1 sits on the centroid itself.
pub fn fan_latlon(centroid: (f32, f32), ordinal: usize) -> (f32, f32) {
    if ordinal <= 1 {
        return centroid;
    }
    let k = ordinal as f32;
    let rho = (FAN_DEG_BASE + FAN_DEG_STEP * k) as f64;
    let rho = rho.to_radians();
    let angle = (k * 2.4) as f64;
    let (lat, lon) = centroid;
    let v = unit(lat, lon);
    let (p, l) = ((lat.to_radians()) as f64, (lon.to_radians()) as f64);
    // Geographic tangent basis at the centroid: north + east, orthonormal
    // with `v` everywhere (the pole keeps a valid meridian tangent).
    let north = [-p.sin() * l.cos(), -p.sin() * l.sin(), p.cos()];
    let east = [-l.sin(), l.cos(), 0.0];
    let dir = [
        angle.cos() * north[0] + angle.sin() * east[0],
        angle.cos() * north[1] + angle.sin() * east[1],
        angle.cos() * north[2] + angle.sin() * east[2],
    ];
    let v2 = [
        rho.cos() * v[0] + rho.sin() * dir[0],
        rho.cos() * v[1] + rho.sin() * dir[1],
        rho.cos() * v[2] + rho.sin() * dir[2],
    ];
    latlon(v2)
}

/// The great-circle runs from `(lat0, lon0)` to `(lat1, lon1)` (degrees):
/// every sample is a sphere point projected through the orthographic seam,
/// and the far side breaks the run. Each returned polyline is a contiguous
/// near-side stretch that hugs the surface and hides cleanly behind the
/// horizon. Coincident or antipodal endpoints have no unique great circle
/// and draw nothing (the marker still paints).
pub fn great_circle_runs(ortho: &Ortho, from: (f32, f32), to: (f32, f32)) -> Vec<Vec<Pos2>> {
    let a = unit(from.0, from.1);
    let b = unit(to.0, to.1);
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    if omega <= COINCIDENT_EPS || omega > std::f64::consts::PI - ANTIPODAL_EPS {
        return Vec::new();
    }
    let steps = (omega.to_degrees() / ARC_SAMPLE_DEG as f64).ceil() as usize;
    let sin_w = omega.sin();
    let mut runs = Vec::new();
    let mut run: Vec<Pos2> = Vec::new();
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let wa = ((1.0 - t) * omega).sin() / sin_w;
        let wb = (t * omega).sin() / sin_w;
        let v = [
            wa * a[0] + wb * b[0],
            wa * a[1] + wb * b[1],
            wa * a[2] + wb * b[2],
        ];
        let (lat, lon) = latlon(v);
        match ortho.project(lon, lat) {
            Some(p) => run.push(p),
            None => flush(&mut runs, &mut run),
        }
    }
    flush(&mut runs, &mut run);
    runs
}

/// Flush one contiguous visible run (a lone point never forms a line — the
/// graticule's grammar).
fn flush(runs: &mut Vec<Vec<Pos2>>, run: &mut Vec<Pos2>) {
    if run.len() >= 2 {
        runs.push(std::mem::take(run));
    } else {
        run.clear();
    }
}
