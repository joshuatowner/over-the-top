//! QW6a/T2: the globe's country dot surface — an equal-area Fibonacci-sphere
//! point distribution filtered through the same 2° Natural Earth land mask as
//! the GN4 map ([`map_2d::mask`]): every near-side land sample projects to a
//! depth-faded dot, so continents read on the disc instead of a bare
//! wireframe. The T2 fix: the old lat/lon-grid resample converged toward the
//! poles (0.35° meridian spacing at 80°N vs 2° at the equator) and read as
//! vertical meridian lines; the equal-area resample keeps one physical pitch
//! (~2°, the grid's own equatorial density) on every part of the sphere,
//! poles included.
//!
//! Contract:
//!
//! - **Equal-area source:** [`fib_latlon`] walks a Fibonacci sphere — the
//!   standard equal-area point set — so dot spacing never depends on latitude.
//! - **Back-face culling:** far-side samples cull through [`Ortho::project`]'s
//!   `None` — the far side never paints a wrong dot.
//! - **Depth fade:** the ink scales from [`FADE_FLOOR`] of `LAND_INK` at the
//!   limb to full at the sub-view point — the sphere shades toward its rim.
//! - **GEO-OFFLINE (E15 §3.4):** continent geometry hides until the geo DB
//!   reports `Loaded` — the gate the GN4 world painter rides (the graticule
//!   is chrome, not geography, and always stays).

use eframe::egui::{Color32, Painter, Pos2};
use ott_core::GeoStatus;

use crate::widgets::global_network::map_2d;

use super::Ortho;

/// Dot radius on the sphere — a step above the 2D map's 1.2: the disc's
/// ~10px equal-area pitch reads airy at the flat-map radius.
pub const DOT_R: f32 = 1.4;
/// Fibonacci-sphere sample count — equal-area cells of ~4.1°², the 2° grid's
/// equatorial cell area, so the surface keeps the grid's equatorial density
/// everywhere instead of converging at the poles.
pub const FIB_COUNT: usize = 10_000;
/// Depth-fade floor: the rim-most dots keep this fraction of `LAND_INK`
/// (the limb shades toward the background, never blanks out).
const FADE_FLOOR: f32 = 0.35;
/// Golden angle (rad): π(3 − √5) ≈ 137.5078° — the equal-area spiral step.
const GOLDEN_ANGLE: f64 = 2.399_963_229_728_653;

/// One surface dot: its screen position + the sphere depth (`cos` of the
/// great-circle angle from the view centre — 1 at the sub-view point, 0 at
/// the limb; the ink-fade input).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandDot {
    /// Screen position (always inside the disc).
    pub at: Pos2,
    /// Depth in `(0, 1]`.
    pub depth: f32,
}

/// The i-th equal-area Fibonacci-sphere sample as `(lat, lon)` degrees
/// (f64 math: the golden-angle spiral loses nothing to f32 at 10k samples).
pub fn fib_latlon(i: usize) -> (f32, f32) {
    let n = FIB_COUNT as f64;
    let z = 1.0 - (2.0 * i as f64 + 1.0) / n;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let theta = GOLDEN_ANGLE * i as f64;
    (
        z.asin().to_degrees() as f32,
        (r * theta.sin()).atan2(r * theta.cos()).to_degrees() as f32,
    )
}

/// Whether sample `(lat, lon)` falls in a land 2° mask cell (the
/// `map_2d::mask` cell grammar; defensive out-of-range → `false`).
pub(super) fn is_land_cell(lat: f32, lon: f32) -> bool {
    let col = ((lon + 180.0) / map_2d::mask::STEP) as usize;
    let row = ((90.0 - lat) / map_2d::mask::STEP) as usize;
    map_2d::mask::is_land(col, row)
}

/// The pure surface plan: every near-side land sample, projected.
pub fn land_dots(ortho: &Ortho) -> Vec<LandDot> {
    let mut out = Vec::new();
    for i in 0..FIB_COUNT {
        let (lat, lon) = fib_latlon(i);
        if !is_land_cell(lat, lon) {
            continue;
        }
        if let Some(at) = ortho.project(lon, lat) {
            out.push(LandDot {
                at,
                depth: ortho.cos_c(lon, lat),
            });
        }
    }
    out
}

/// The depth-faded surface ink: `map_2d::LAND_INK` (the U3 Option A quiet
/// land tier — the same ink the 2D lenses ride) scaled by the sphere depth
/// with [`FADE_FLOOR`], so the limb shades toward the background instead of
/// hard-cutting at the rim. The alpha stays opaque — a translucent dot
/// would blend into the disc fill and blank out at the limb.
pub fn surface_ink(depth: f32) -> Color32 {
    let t = FADE_FLOOR + (1.0 - FADE_FLOOR) * depth.clamp(0.0, 1.0);
    let faded = map_2d::LAND_INK.gamma_multiply(t);
    Color32::from_rgb(faded.r(), faded.g(), faded.b())
}

/// Paint the country dot surface over the wireframe: the near-side land
/// dots, depth-faded, under the arcs/markers. GEO-OFFLINE (E15 §3.4) hides
/// the continent geometry — the same gate the GN4 world painter rides.
pub fn paint_surface(painter: &Painter, ortho: &Ortho, geo: &GeoStatus) {
    if !matches!(geo, GeoStatus::Loaded { .. }) {
        return;
    }
    for dot in land_dots(ortho) {
        painter.circle_filled(dot.at, DOT_R, surface_ink(dot.depth));
    }
}
