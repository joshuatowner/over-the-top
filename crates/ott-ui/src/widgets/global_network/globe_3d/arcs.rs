//! U2: the globe's pure arc geometry — **true 3D elevated great circles**.
//! The user loved the old "lines going above the globe", but the screen-space
//! bezier bow bulged past the rim and its fans ended in space. The fix: every
//! arc is a great-circle slerp radially elevated in true 3D and projected
//! through the camera's orthographic frame ([`Ortho::project_vec`]).
//!
//! Contract:
//!
//! - **Elevated, never floating:** `p(t) = (1 + h·sin(PI·t)) · slerp(a, b, t)`
//!   with the lift `h` scaling smoothly with the sweep angle `omega`
//!   ([`lift`]). `sin(0) == sin(PI) == 0` pins both endpoints **strictly on
//!   the sphere surface** (`r == 1.0` — the run starts and ends exactly on
//!   its markers, never in space), while the mid-sweep arches to `1 + h`.
//! - **Smooth, never tenting (Q3):** every arc carries at least
//!   [`ARC_MIN_STEPS`] segments however short its span — the old 3°-only
//!   step count sampled a 3° sweep at 3 points, folding it into a
//!   straight-edged triangle; the floor keeps short hops crisp smooth
//!   curves under the smoothly omega-scaled lift.
//! - **Camera-frame visibility:** a sample draws on the front hemisphere
//!   (`z > 0`) **or** while arching visibly above the silhouette limb
//!   (`x² + y² > 1`); it is occluded ONLY behind the opaque globe disc
//!   (`z <= 0 && x² + y² <= 1`), where it breaks the run — an arch diving
//!   behind the globe vanishes cleanly at the horizon instead of cutting
//!   across the disc or ending in space.
//! - **Contained, not clipped:** [`super::Ortho::new`] reserves the max lift
//!   in the disc radius, so every drawn sample of every arch stays `RIM_PAD`
//!   inside the lens body — the arcs never clip against the frame border.
//! - **One landing per destination (G1):** the deduped destination lands
//!   directly on its exact coordinates, so the marker ring never flies off
//!   the disc and the elevated arc ends exactly on it.

use eframe::egui::Pos2;

use super::Ortho;

/// Sample step along each great circle (degrees of arc — the graticule's
/// sampling grammar).
pub const ARC_SAMPLE_DEG: f32 = 3.0;
/// Q3: the smooth minimum subdivision — every arc carries at least this many
/// segments regardless of its (possibly tiny) angular span, so a short hop
/// never degenerates into the straight-edged triangle the coarse 3° step
/// count produced. The per-degree grammar still governs long arcs (they take
/// the larger of the two).
pub const ARC_MIN_STEPS: usize = 16;
/// U2: the lift floor — every arc rises at least this fraction of the globe
/// radius off the surface, so even a short hop reads as an arch.
pub const LIFT_MIN: f64 = 0.06;
/// U2: the lift span — the rise grows linearly with the sweep angle.
pub const LIFT_SPAN: f64 = 0.18;
/// U2: the lift ceiling — the tallest arch (a near-antipodal sweep). The
/// disc radius reserves this factor of headroom (see [`super::Ortho::new`]).
pub const LIFT_MAX: f64 = 0.26;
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

/// U2: the radial lift for a sweep of `omega` radians — `0.06 → 0.24`
/// linearly in `omega / PI`, clamped to [`LIFT_MIN`, `LIFT_MAX`]: a short
/// hop barely rises, a hemisphere-crossing arc arches high above the limb.
pub fn lift(omega: f64) -> f64 {
    (LIFT_MIN + LIFT_SPAN * (omega / std::f64::consts::PI)).clamp(LIFT_MIN, LIFT_MAX)
}

/// U2: the elevated great-circle samples in world space (globe radius 1.0),
/// `t = 0 → 1` along the minor arc: each point is the slerp radially lifted
/// by `1 + h·sin(PI·t)` — the sine envelope pins both endpoints exactly on
/// the unit sphere and arches the mid-sweep to `1 + h`. Q3: the step count
/// carries a smooth minimum ([`ARC_MIN_STEPS`]) on top of the per-degree
/// grammar, so even a short hop samples as a crisp smooth curve instead of a
/// straight-edged triangle. Coincident or antipodal endpoints have no unique
/// great circle and sample nothing (the marker still paints).
pub fn elevated_arc(from: (f32, f32), to: (f32, f32)) -> Vec<[f64; 3]> {
    let a = unit(from.0, from.1);
    let b = unit(to.0, to.1);
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    if omega <= COINCIDENT_EPS || omega > std::f64::consts::PI - ANTIPODAL_EPS {
        return Vec::new();
    }
    let by_deg = (omega.to_degrees() / ARC_SAMPLE_DEG as f64).ceil() as usize;
    let steps = by_deg.max(ARC_MIN_STEPS);
    let sin_w = omega.sin();
    let h = lift(omega);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let wa = ((1.0 - t) * omega).sin() / sin_w;
        let wb = (t * omega).sin() / sin_w;
        let s = 1.0 + h * (std::f64::consts::PI * t).sin();
        pts.push([
            s * (wa * a[0] + wb * b[0]),
            s * (wa * a[1] + wb * b[1]),
            s * (wa * a[2] + wb * b[2]),
        ]);
    }
    pts
}

/// The great-circle runs from `(lat0, lon0)` to `(lat1, lon1)` (degrees):
/// every elevated sample projects through the camera frame
/// ([`Ortho::project_vec`]) — front-hemisphere points and arches visibly
/// above the silhouette limb draw, and a sample behind the opaque disc
/// breaks the run. Each returned polyline is a contiguous visible stretch:
/// the arc starts exactly on its start marker, ends exactly on its landing
/// (or dives behind the horizon), and never floats in space.
pub fn great_circle_runs(ortho: &Ortho, from: (f32, f32), to: (f32, f32)) -> Vec<Vec<Pos2>> {
    let mut runs = Vec::new();
    let mut run: Vec<Pos2> = Vec::new();
    for v in elevated_arc(from, to) {
        match ortho.project_vec(v) {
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
