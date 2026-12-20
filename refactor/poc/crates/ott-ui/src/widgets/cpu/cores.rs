//! Per-core annulus (SPEC §5.1 / v1 `CpuCoreUsageGraph` +
//! `CpuCoreUsageGraphBar`): N usage-scaled white pie wedges on the `0.4r →
//! 0.6r` band, separated by 4px background-colored negative-space frame
//! strokes plus mid-radius and boundary guide circles.

use eframe::egui::epaint::{Mesh, PathShape, PathStroke};
use eframe::egui::{Color32, Painter, Pos2, Stroke, Vec2};

use crate::theme;

use super::{radial, VIEWBOX_RADIUS};

/// Per-core annulus band as fractions of the dial radius (`0.4r → 0.6r`, §5.1).
pub const CORE_INNER_FRACTION: f32 = 0.4;
pub const CORE_OUTER_FRACTION: f32 = 0.6;
/// v1 insets the per-core bars ±2 viewBox units from the band edges
/// (`cores/index.tsx` `innerRadius + 2` / `outerRadius - 2`); scaled with the
/// dial so the inset stays proportional at any widget size.
const CORE_BAR_INSET_VIEWBOX: f32 = 2.0;
/// v1 `.cpu-cores-frame-segment`: 4px **background**-colored strokes are the
/// negative-space separators between per-core wedges (not borders, §3.3).
pub const CORE_FRAME_STROKE: f32 = 4.0;
/// Angular step for wedge arc sampling: keeps the chord sagitta of the
/// annulus-sector sub-intervals sub-pixel at instrument scale (cf. T9 bars).
const WEDGE_ARC_STEP: f32 = 0.05;
/// Half-width of the wedge fill's anti-aliasing feather, mirroring epaint's
/// filled-path feathering (`TessellationOptions::feathering_size_in_pixels`
/// defaults to `1.0`, and `fill_closed_path` offsets each outline point by
/// `0.5 · feathering` on either side).
const WEDGE_FEATHER: f32 = 0.5;

/// One per-core annulus wedge: an angular slot on the `0.4r → 0.6r` band
/// whose white fill grows radially with the core's usage (v1 scales a filled
/// pie slice by `(inner + (outer-inner)·usage) / outer` about the center,
/// which is exactly an annulus-sector bar from the inset inner edge outward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoreWedge {
    /// Slot angles (radians; v1 `getStartAngle`/`getEndAngle`: no rotation,
    /// wedge `i` spans `[2π·i/N, 2π·(i+1)/N]`, 0 = 3 o'clock clockwise).
    pub start: f32,
    pub end: f32,
    /// Inset band inner radius (`0.4r + inset`); the fill never starts inside.
    pub inner: f32,
    /// Usage-scaled fill outer radius (≤ `0.6r - inset`).
    pub fill_outer: f32,
    /// Sanitized core usage (0.0..=1.0).
    pub usage: f32,
}

/// The ±2 viewBox-unit bar inset (SPEC §5.1: "bars inset ±2px"), scaled with
/// the dial radius so proportions hold at any widget size.
fn core_bar_inset(r: f32) -> f32 {
    CORE_BAR_INSET_VIEWBOX * r / VIEWBOX_RADIUS
}

/// Clamp a raw per-core usage into 0.0..=1.0; non-finite samples read as 0
/// (an idle core) instead of poisoning the fill geometry.
pub(super) fn clamp_usage(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The N per-core wedges for `per_core`, one wedge per core.
///
/// Wedge `i` owns the angular slot `[2π·i/N, 2π·(i+1)/N]` (v1
/// `getStartAngle`/`getEndAngle`, no rotation) and its white fill grows from
/// the inset inner edge (`0.4r + inset`) outward to `0.4r + inset +
/// band·usage`, never past the inset outer edge (`0.6r - inset`) — the v1
/// "radial bar per core" effect, strictly inside the `0.4r → 0.6r` band.
pub fn core_wedges(r: f32, per_core: &[f32]) -> Vec<CoreWedge> {
    let inset = core_bar_inset(r);
    let inner = CORE_INNER_FRACTION * r + inset;
    let outer = CORE_OUTER_FRACTION * r - inset;
    let n = per_core.len().max(1) as f32;
    let seg = std::f32::consts::TAU / n;
    per_core
        .iter()
        .enumerate()
        .map(|(i, &core)| {
            let usage = clamp_usage(core);
            CoreWedge {
                start: seg * i as f32,
                end: seg * (i as f32 + 1.0),
                inner,
                fill_outer: inner + (outer - inner) * usage,
                usage,
            }
        })
        .collect()
}

/// Shared boundary vertices of one wedge's filled annulus sector: the inner
/// arc (`start → end`) followed by the usage-scaled fill-outer arc
/// (`end → start`), each arc sampled at ≤ [`WEDGE_ARC_STEP`] radians so the
/// chord sagitta stays sub-pixel. Adjacent sub-intervals reference the *same*
/// vertices, so the whole wedge rasterizes from a single mesh with zero
/// internal anti-aliased edges — the per-quad `PathShape` hairline seams
/// (epaint feathering each separate shape's shared edge) are gone.
fn wedge_outline(center: Pos2, wedge: &CoreWedge) -> Vec<Pos2> {
    let span = wedge.end - wedge.start;
    let steps = ((span / WEDGE_ARC_STEP).ceil() as usize).clamp(1, 256);
    let mut points = Vec::with_capacity(2 * (steps + 1));
    for k in 0..=steps {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            wedge.inner,
        ));
    }
    for k in (0..=steps).rev() {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            wedge.fill_outer,
        ));
    }
    points
}

/// Outward unit normal of the closed outline at vertex `i`: the miter-averaged
/// perpendicular of the two adjacent edges, signed by the loop's winding so it
/// always points out of the wedge (reflex inner-arc vertices included — the
/// outward normal there points toward the dial center, into the hole).
fn outline_normals(outline: &[Pos2]) -> Vec<Vec2> {
    let n = outline.len();
    let mut area = 0.0;
    for i in 0..n {
        let p = outline[i];
        let q = outline[(i + 1) % n];
        area += p.x * q.y - q.x * p.y;
    }
    // Screen coords (y-down): a negatively signed area means the outward edge
    // perpendicular of `(dx, dy)` is `(-dy, dx)`; flip for the other winding.
    let sign = if area < 0.0 { 1.0 } else { -1.0 };
    let edge = |i: usize| {
        let d = outline[(i + 1) % n] - outline[i];
        let len = d.length();
        if len <= f32::EPSILON {
            Vec2::ZERO
        } else {
            Vec2::new(-d.y, d.x) * (sign / len)
        }
    };
    (0..n)
        .map(|i| {
            let m = edge((i + n - 1) % n) + edge(i);
            let len = m.length();
            if len <= f32::EPSILON {
                edge(i)
            } else {
                m / len
            }
        })
        .collect()
}

/// One seamless triangle mesh per wedge:
/// 1. an exact annulus-sector triangle strip — two triangles per angular
///    sub-interval over the shared [`wedge_outline`] vertices. Edges shared
///    between triangles of a *single* mesh never anti-alias (the rasterizer's
///    fill rule covers them once), so the internal sub-interval boundaries are
///    pure coverage with no hairline seam;
/// 2. epaint's filled-path feather ring (`fill_closed_path`: a `0.5px`
///    opaque→transparent gradient band around the closed outline) so the
///    usage edge keeps its anti-aliasing exactly as a `PathShape` fill would.
fn wedge_mesh(center: Pos2, wedge: &CoreWedge) -> Mesh {
    let outline = wedge_outline(center, wedge);
    let n = outline.len();
    let normals = outline_normals(&outline);
    let color = usage_color(wedge.usage);

    let mut mesh = Mesh::default();
    // Feather ring: one opaque inner + one transparent outer vertex per
    // outline point (stride 2, epaint's layout), joined as a quad strip.
    mesh.reserve_vertices(3 * n);
    mesh.reserve_triangles(2 * n + 2 * (n / 2 - 1));
    let ring = mesh.vertices.len() as u32;
    for (i, &p) in outline.iter().enumerate() {
        let nrm = normals[i];
        mesh.colored_vertex(p - WEDGE_FEATHER * nrm, color);
        mesh.colored_vertex(p + WEDGE_FEATHER * nrm, Color32::TRANSPARENT);
    }
    let mut i0 = (n - 1) as u32;
    for i1 in 0..n as u32 {
        let (inner0, outer0) = (ring + i0 * 2, ring + i0 * 2 + 1);
        let (inner1, outer1) = (ring + i1 * 2, ring + i1 * 2 + 1);
        mesh.add_triangle(inner1, inner0, outer0);
        mesh.add_triangle(outer0, outer1, inner1);
        i0 = i1;
    }

    // Exact interior strip: the same outline vertices a second time, so every
    // triangle corner is an exactly shared boundary vertex.
    let interior = mesh.vertices.len() as u32;
    for &p in &outline {
        mesh.colored_vertex(p, color);
    }
    // Outline layout: `[in_0..in_S, out_S..out_0]`, so `out_j` sits at
    // index `2S + 1 − j` and `in_j` at index `j`.
    let steps = (n / 2 - 1) as u32; // angular sub-intervals per arc
    for k in 0..steps {
        let (in0, in1) = (interior + k, interior + k + 1);
        let (out1, out0) = (interior + 2 * steps - k, interior + 2 * steps + 1 - k);
        mesh.add_triangle(in0, out0, out1);
        mesh.add_triangle(in0, out1, in1);
    }
    mesh
}

/// Closed outline of one wedge's **full-band** annulus segment (v1
/// `CpuCoreUsageGraphFrame`): inner arc `0.4r`, radial edge, outer arc
/// `0.6r`, radial edge back to the start. Stroked with the 4px background
/// color it becomes the negative-space separator between wedges.
fn frame_outline_points(center: Pos2, radius: f32, wedge: &CoreWedge) -> Vec<Pos2> {
    let inner = CORE_INNER_FRACTION * radius;
    let outer = CORE_OUTER_FRACTION * radius;
    let span = wedge.end - wedge.start;
    let steps = ((span / WEDGE_ARC_STEP).ceil() as usize).clamp(1, 256);
    let mut points = Vec::with_capacity(2 * (steps + 1) + 1);
    for k in 0..=steps {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            inner,
        ));
    }
    for k in (0..=steps).rev() {
        points.push(radial(
            center,
            wedge.start + span * (k as f32 / steps as f32),
            outer,
        ));
    }
    points.push(points[0]); // Close the leading radial edge.
    points
}

/// Sample color: the v1 monochrome HUD paints every usage stroke in
/// `PRIMARY` white (pastel accents removed in T7).
fn usage_color(_fraction: f32) -> Color32 {
    theme::PRIMARY
}

/// Per-core annulus (SPEC §5.1 / v1 `CpuCoreUsageGraph`, draw order
/// background → bars → frame):
/// 1. the mid-radius guide circle (v1 `cpu-cores-background-guide`,
///    `GUIDE_SECONDARY`) behind the wedges;
/// 2. the N usage-scaled `PRIMARY` white wedges;
/// 3. the 4px `BG`-colored frame strokes that cut the negative-space
///    separators between wedges, then the inner/outer boundary circles
///    (`GUIDE_SECONDARY` / `GUIDE_PRIMARY`) on top.
///
/// The band (0.4r → 0.6r) sits strictly between the temp orbit (0.3r) and
/// the speed arc (0.65r): zero overlap on either side.
pub(super) fn paint_core_annulus(painter: &Painter, center: Pos2, radius: f32, per_core: &[f32]) {
    let wedges = core_wedges(radius, per_core);
    if wedges.is_empty() {
        return;
    }

    // Mid-radius guide circle (v1 background guide), behind the wedges.
    let mid = (CORE_INNER_FRACTION + CORE_OUTER_FRACTION) * 0.5 * radius;
    painter.circle_stroke(center, mid, Stroke::new(1.0, theme::GUIDE_SECONDARY));

    // Usage-scaled white wedges (v1 `.cpu-cores-bar`: fill $primary, no
    // stroke). One seamless mesh per wedge: the shared-vertex triangle strip
    // has no internal anti-aliased edges (the per-quad `PathShape` fills
    // feathered every sub-sector edge and left hairline seams between them),
    // while the outline feather ring keeps the usage edge anti-aliased.
    for wedge in &wedges {
        if wedge.fill_outer <= wedge.inner {
            continue; // Zero-usage core: nothing to paint.
        }
        painter.add(wedge_mesh(center, wedge));
    }

    // 4px background-colored frame segments: negative-space separators, not
    // borders (v1 `.cpu-cores-frame-segment`, §3.3).
    for wedge in &wedges {
        painter.add(PathShape::line(
            frame_outline_points(center, radius, wedge),
            PathStroke::new(CORE_FRAME_STROKE, theme::BG),
        ));
    }

    // Band boundary circles on top of the frame strokes (v1
    // `.cpu-cores-background-inner` / `-outer`).
    painter.circle_stroke(
        center,
        CORE_INNER_FRACTION * radius,
        Stroke::new(1.0, theme::GUIDE_SECONDARY),
    );
    painter.circle_stroke(
        center,
        CORE_OUTER_FRACTION * radius,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use crate::widgets::cpu::speed::SPEED_INNER_FRACTION;
    use crate::widgets::cpu::temp::{TEMP_DOT_RADIUS_VIEWBOX, TEMP_ORBIT_FRACTION};

    use super::*;

    #[test]
    fn usage_color_is_monochrome_white() {
        // T7: pastel accent + alert hues are gone — every usage tier is white.
        assert_eq!(usage_color(0.5), theme::PRIMARY);
        assert_eq!(usage_color(0.90), theme::PRIMARY);
        assert_eq!(usage_color(0.95), theme::PRIMARY);
    }

    #[test]
    fn core_wedges_match_core_count_and_partition_full_circle() {
        let r = 100.0;
        for n in [1usize, 4, 8, 16] {
            let wedges = core_wedges(r, &vec![0.5; n]);
            // Wedge count equals the core count.
            assert_eq!(wedges.len(), n);
            let seg = std::f32::consts::TAU / n as f32;
            let mut total = 0.0;
            for (i, w) in wedges.iter().enumerate() {
                // v1 getStartAngle/getEndAngle: no rotation, wedge i spans
                // [2π·i/N, 2π·(i+1)/N].
                assert!((w.start - seg * i as f32).abs() < 1e-4);
                assert!((w.end - seg * (i as f32 + 1.0)).abs() < 1e-4);
                total += w.end - w.start;
                // Contiguous slots: each wedge starts where the previous ended.
                if i > 0 {
                    assert!((w.start - wedges[i - 1].end).abs() < 1e-4);
                }
            }
            // The N wedges partition the full 2π.
            assert!((total - std::f32::consts::TAU).abs() < 1e-3);
        }
    }

    #[test]
    fn core_wedge_radii_stay_within_the_forty_to_sixty_percent_band() {
        let r = 133.4;
        // v1 insets the bars ±2 viewBox units from the band edges.
        let inset = core_bar_inset(r);
        assert!((inset - 2.0 * r / 145.0).abs() < 1e-6);

        for usage in [0.0, 0.25, 0.5, 0.87, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            assert!((w.inner - (0.4 * r + inset)).abs() < 1e-4);
            let band = (0.6 * r - inset) - w.inner;
            assert!((w.fill_outer - (w.inner + band * usage)).abs() < 1e-4);
            // Every wedge radius lies within the SPEC band 0.4r → 0.6r.
            assert!(w.inner >= 0.4 * r - 1e-4 && w.inner <= 0.6 * r + 1e-4);
            assert!(w.fill_outer >= w.inner - 1e-4 && w.fill_outer <= 0.6 * r + 1e-4);
        }

        // Full usage reaches exactly the inset outer edge; idle cores fill
        // nothing; out-of-range (and non-finite) samples clamp into the band.
        assert!((core_wedges(r, &[1.0])[0].fill_outer - (0.6 * r - inset)).abs() < 1e-4);
        assert_eq!(
            core_wedges(r, &[0.0])[0].fill_outer,
            core_wedges(r, &[0.0])[0].inner
        );
        assert_eq!(clamp_usage(-1.0), 0.0);
        assert_eq!(clamp_usage(2.0), 1.0);
        assert_eq!(clamp_usage(f32::NAN), 0.0);
        assert_eq!(
            core_wedges(r, &[f32::NAN])[0].fill_outer,
            core_wedges(r, &[0.0])[0].inner
        );
        // Monotonic growth with usage.
        let half = core_wedges(r, &[0.5])[0].fill_outer;
        let full = core_wedges(r, &[1.0])[0].fill_outer;
        assert!(half > core_wedges(r, &[0.0])[0].fill_outer && full > half);
    }

    #[test]
    fn core_wedge_outline_is_a_shared_vertex_loop_within_the_band() {
        let center = egui::pos2(5.0, -5.0);
        let r = 133.4;
        for usage in [0.0, 0.5, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            if w.fill_outer <= w.inner {
                continue;
            }
            let outline = wedge_outline(center, w);
            assert_eq!(outline.len() % 2, 0);
            let half = outline.len() / 2;
            // First half: the inner arc exactly at `inner`; second half: the
            // fill-outer arc exactly at `fill_outer`, in reverse angular
            // order — one shared vertex per boundary sample, none duplicated.
            for p in &outline[..half] {
                assert!((*p - center).length() - w.inner < 1e-3);
            }
            for p in &outline[half..] {
                assert!((*p - center).length() - w.fill_outer < 1e-3);
            }
            assert_ne!(outline[half - 1], outline[half]); // radial edge closes the loop
        }
    }

    #[test]
    fn core_wedge_mesh_feather_ring_straddles_the_outline() {
        let center = egui::pos2(5.0, -5.0);
        let r = 133.4;
        for usage in [0.0, 0.5, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            if w.fill_outer <= w.inner {
                continue;
            }
            let outline = wedge_outline(center, w);
            // The mesh: a feather ring (2n vertices, 2n triangles) around the
            // outline plus an exact interior strip reusing the same n outline
            // vertices (2·steps triangles). Every interior triangle corner is
            // an exactly shared boundary vertex — the property that removes
            // the per-quad hairline seams.
            let mesh = wedge_mesh(center, w);
            let n = outline.len();
            assert_eq!(mesh.vertices.len(), 3 * n);
            let ring = &mesh.vertices[..2 * n];
            // Ring layout: opaque/transparent pairs straddling each outline
            // point at the epaint feather half-width.
            for (i, &p) in outline.iter().enumerate() {
                let (inner, outer) = (ring[2 * i], ring[2 * i + 1]);
                assert_eq!(inner.color, theme::PRIMARY);
                assert_eq!(outer.color, Color32::TRANSPARENT);
                assert!((inner.pos - p).length() < WEDGE_FEATHER + 1e-3);
                assert!((p - outer.pos).length() < WEDGE_FEATHER + 1e-3);
                assert!((inner.pos - p).length() + (p - outer.pos).length() > WEDGE_FEATHER);
            }
        }
    }

    #[test]
    fn core_wedge_mesh_interior_strip_reuses_the_outline_vertices() {
        let center = egui::pos2(5.0, -5.0);
        let r = 133.4;
        for usage in [0.0, 0.5, 1.0] {
            let w = &core_wedges(r, &[usage])[0];
            if w.fill_outer <= w.inner {
                continue;
            }
            let outline = wedge_outline(center, w);
            let mesh = wedge_mesh(center, w);
            let n = outline.len();
            let steps = n / 2 - 1;
            assert_eq!(mesh.indices.len(), 3 * (2 * n + 2 * steps));
            let interior = &mesh.vertices[2 * n..];
            // Interior corners reference the outline positions exactly.
            let ring_verts = 2 * n as u32;
            for tri in mesh.indices[6 * n..].chunks(3) {
                for &idx in tri {
                    assert!(idx >= ring_verts);
                    let j = (idx - ring_verts) as usize;
                    assert!((interior[j].pos - outline[j]).length() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn core_frame_is_four_pixel_background_negative_space() {
        // v1 `.cpu-cores-frame-segment`: 4px background-colored stroke —
        // negative space between wedges, never a border color (§3.3).
        assert_eq!(CORE_FRAME_STROKE, 4.0);
        let r = 133.4;
        let w = core_wedges(r, &[0.5])[0];
        let pts = frame_outline_points(egui::pos2(0.0, 0.0), r, &w);
        // The outline closes on itself and spans the full band radii.
        let (first, last) = (pts[0], *pts.last().unwrap());
        assert!((first.x - last.x).abs() < 1e-6 && (first.y - last.y).abs() < 1e-6);
        for p in &pts {
            let dist = (p.x * p.x + p.y * p.y).sqrt();
            assert!(dist >= 0.4 * r - 1e-3 && dist <= 0.6 * r + 1e-3);
        }
    }

    #[test]
    fn core_band_never_touches_the_speed_arc() {
        // The 4px frame stroke centered on the 0.6r band edge extends 2px
        // past it; the speed arc inner edge sits at 0.65r — zero overlap.
        let r = 133.4;
        let outer_edge = CORE_OUTER_FRACTION * r;
        assert!(outer_edge + CORE_FRAME_STROKE / 2.0 < SPEED_INNER_FRACTION * r);
        // …and the temp orbit dots (0.3r ring + the scaled 2-unit dot
        // radius) stay clear of the core band inner edge (0.4r).
        let orbit_outer = TEMP_ORBIT_FRACTION * r + TEMP_DOT_RADIUS_VIEWBOX * r / VIEWBOX_RADIUS;
        assert!(orbit_outer < CORE_INNER_FRACTION * r);
    }
}
