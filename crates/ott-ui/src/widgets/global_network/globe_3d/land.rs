//! QW6a: the globe's country dot surface — the same 2° Natural Earth land
//! mask as the GN4 map ([`map_2d::mask`]), resampled onto the orthographic
//! sphere: every near-side land cell centre projects to a depth-faded dot,
//! so continents read on the disc instead of a bare wireframe (the user
//! feedback: *"the 3d globe should have the dot surface be countries"*).
//!
//! Contract:
//!
//! - **Back-face culling:** far-side cells cull through [`Ortho::project`]'s
//!   `None` — the far side never paints a wrong dot.
//! - **Depth fade:** the ink scales from [`FADE_FLOOR`] of `INK_DIM` at the
//!   limb to full at the sub-view point — the sphere shades toward its rim.
//! - **GEO-OFFLINE (E15 §3.4):** continent geometry hides until the geo DB
//!   reports `Loaded` — the gate the GN4 world painter rides (the graticule
//!   is chrome, not geography, and always stays).

use eframe::egui::{Color32, Painter, Pos2};
use ott_core::GeoStatus;

use crate::{theme, widgets::global_network::map_2d};

use super::Ortho;

/// Dot radius on the sphere — a step above the 2D map's 1.2: the disc's
/// ~9px cell pitch reads airy at the flat-map radius.
pub const DOT_R: f32 = 1.4;
/// Depth-fade floor: the rim-most dots keep this fraction of `INK_DIM`
/// (the limb shades toward the background, never blanks out).
const FADE_FLOOR: f32 = 0.35;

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

/// The pure surface plan: every near-side land cell centre, projected.
pub fn land_dots(ortho: &Ortho) -> Vec<LandDot> {
    let mut out = Vec::new();
    for row in 0..map_2d::mask::ROWS {
        let lat = 90.0 - (row as f32 + 0.5) * map_2d::mask::STEP;
        for col in 0..map_2d::mask::COLS {
            if !map_2d::mask::is_land(col, row) {
                continue;
            }
            let lon = -180.0 + (col as f32 + 0.5) * map_2d::mask::STEP;
            if let Some(at) = ortho.project(lon, lat) {
                out.push(LandDot {
                    at,
                    depth: ortho.cos_c(lon, lat),
                });
            }
        }
    }
    out
}

/// The depth-faded surface ink: `INK_DIM` scaled by the sphere depth with
/// [`FADE_FLOOR`], so the limb shades toward the background instead of
/// hard-cutting at the rim. The alpha stays opaque — a translucent dot
/// would blend into the disc fill and blank out at the limb.
pub fn surface_ink(depth: f32) -> Color32 {
    let t = FADE_FLOOR + (1.0 - FADE_FLOOR) * depth.clamp(0.0, 1.0);
    let faded = theme::INK_DIM.gamma_multiply(t);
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
