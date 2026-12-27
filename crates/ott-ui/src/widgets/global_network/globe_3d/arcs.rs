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
//! - **One landing per destination (G1):** the same-country fan ring is
//!   retired — deduped destinations land directly on their exact coordinates,
//!   so the marker ring can never fly off the disc and the slerp arc ends
//!   exactly on it.

use eframe::egui::Pos2;

use super::Ortho;

/// Sample step along each great circle (degrees of arc — the graticule's
/// sampling grammar).
pub const ARC_SAMPLE_DEG: f32 = 3.0;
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
