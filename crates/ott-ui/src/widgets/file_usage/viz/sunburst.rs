//! FU3 sunburst painter: the Option A redesign — concentric area-honest
//! rings over the arena tree (ring 0 = the current node's sized children
//! from 12 o'clock clockwise; every deeper ring subdivides its parent's
//! arc by the θ ∝ v telescope), Option A's muted dark-HUD branch hues
//! fading gently outward by ring depth ([`super::palette`] — the single
//! approved colour exception). FUP1: the sunburst owns the full frame
//! height (the bottom legend is retired — arc names/sizes live cleanly in
//! the hover tooltip and the right-hand ledger), sub-pixel slivers never
//! allocate or mesh, and the ring fills ride one explicit untextured
//! [`egui::Mesh`] instead of `Shape::convex_polygon`, so epaint's AA
//! feather miter expansion can never explode a thin sliver into an
//! off-screen streak. The hovered arc gets a sharp white outline +
//! tooltip; clicks drill via [`FileUsageState::drill_into_deep`].
//! `#c40606` never fires here.

use std::f64::consts::TAU;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use ott_core::{sunburst_ring_radii, sunburst_spans, MAX_SUNBURST_DEPTH, MIN_SUNBURST_DEPTH};

use crate::{
    theme,
    widgets::file_usage::{gb1, label_node, viz, FileUsageState, ScanState},
};

/// Hole radius as a fraction of the outer radius (the r2 hub proportion).
pub const HOLE_FRAC: f32 = 0.34;
/// Plot padding inside the body rect.
pub const PAD: f32 = 12.0;
/// Minimum arc floor handed to the FU3 solver (rad).
pub const MIN_ARC: f64 = 0.03;
/// Tessellation step (rad, ~1.7°) and the segment clamp.
pub const ARC_STEP: f64 = 0.03;
pub const MAX_SEGS: usize = 512;
/// Angular overlap between adjacent quads of one sector: adjacent opaque
/// fills each contribute partial AA coverage at their shared edge, so a
/// hairline of background bleeds through unless the next quad starts a
/// touch early (same fill colour — invisible, seam-free).
pub const QUAD_OVERLAP: f64 = 0.02;
/// Dashed hint-circle offset outside the outer radius.
pub const HINT_GAP: f32 = 6.0;
/// FUP1 sub-pixel sliver gate (px of outer-edge arc length): an arc
/// thinner than this never allocates, recurses or meshes — epaint cannot
/// hold a sub-pixel sliver without AA artifacts (the giant vertical
/// streak bug).
pub const MIN_ARC_PX: f64 = 1.2;
/// FUP1 separator gate (px of outer-edge arc length): a radial boundary
/// rule is drawn only when the arc is at least this wide — hairline arcs
/// would smear their separator into a spoke.
pub const SEP_MIN_PX: f64 = 4.0;

/// Whether an arc `[start, end)` is a sub-pixel sliver at radius `outer`
/// (FUP1): its outer-edge arc length falls below [`MIN_ARC_PX`].
fn is_sliver(start: f64, end: f64, outer: f64) -> bool {
    (end - start) * outer < MIN_ARC_PX
}

/// The polar frame of one sunburst plot (square-fitted circle).
#[derive(Debug, Clone, PartialEq)]
pub struct Geom {
    /// Circle center.
    pub center: Pos2,
    /// Outer radius (outermost ring boundary).
    pub outer: f32,
    /// Hole radius (hub).
    pub hole: f32,
    /// Ring boundaries `r_0..=r_depth` (sqrt-depth, area-honest).
    pub radii: Vec<f32>,
}

/// Pure polar frame over a plot rect for `depth` rings.
pub fn geom(plot: Rect, depth: usize) -> Geom {
    let center = plot.center();
    let outer = ((plot.width().min(plot.height()) / 2.0) - PAD).max(1.0);
    let hole = outer * HOLE_FRAC;
    let radii = sunburst_ring_radii(outer as f64, hole as f64, depth)
        .into_iter()
        .map(|r| r as f32)
        .collect();
    Geom {
        center,
        outer,
        hole,
        radii,
    }
}

/// Screen point at radius `r`, angle `a` (rad, clockwise from 12 o'clock —
/// the FU3 solver convention).
pub fn point_at(g: &Geom, r: f64, a: f64) -> Pos2 {
    Pos2::new(
        g.center.x + (r * a.sin()) as f32,
        g.center.y - (r * a.cos()) as f32,
    )
}

/// One allocated arc, ready to paint + hit-test.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    /// Arena index of the cell.
    pub idx: u32,
    /// Option A fill: the branch hue faded by the ring step.
    pub fill: Color32,
    /// Ring index from the hub (0 = the drilled node's children).
    pub ring: usize,
    /// Inner radius (solver space).
    pub inner: f64,
    /// Outer radius.
    pub outer: f64,
    /// Arc start (rad, clockwise from 12 o'clock).
    pub start: f64,
    /// Arc end.
    pub end: f64,
}

impl Paint {
    /// Segment count for the tessellation (≥2, clamped for sanity).
    pub fn segs(&self) -> usize {
        (((self.end - self.start) / ARC_STEP).ceil() as usize).clamp(2, MAX_SEGS)
    }
}

/// Pure polar hit-test: the paint whose band + arc contain `p` (`None` in
/// the hole, outside the outer radius, or over a zero-width arc).
pub fn hit_at(g: &Geom, p: Pos2, paints: &[Paint]) -> Option<Paint> {
    let dx = (p.x - g.center.x) as f64;
    let dy = (p.y - g.center.y) as f64;
    let r = (dx * dx + dy * dy).sqrt();
    let mut theta = dx.atan2(-dy);
    if theta < 0.0 {
        theta += TAU;
    }
    paints.iter().copied().find(|q| {
        r >= q.inner && r <= q.outer && q.end > q.start && theta >= q.start && theta < q.end
    })
}

/// The sector's convex-quad tessellation along the arc (the FU1 §5.2
/// annular-sector recipe: inner-arc + outer-arc point pairs).
pub fn sector_quads(g: &Geom, q: &Paint) -> Vec<[Pos2; 4]> {
    let d = (q.end - q.start) / q.segs() as f64;
    (0..q.segs())
        .map(|s| {
            let t0 = q.start + s as f64 * d;
            let t1 =
                (q.start + (s + 1) as f64 * d + if s + 1 < q.segs() { QUAD_OVERLAP } else { 0.0 })
                    .min(q.end);
            [
                point_at(g, q.inner, t0),
                point_at(g, q.outer, t0),
                point_at(g, q.outer, t1),
                point_at(g, q.inner, t1),
            ]
        })
        .collect()
}

/// The closed sector outline (hover stroke): outer arc out, inner arc back.
pub fn sector_outline(g: &Geom, q: &Paint) -> Vec<Pos2> {
    let at = |s: usize, r: f64| {
        point_at(
            g,
            r,
            q.start + (q.end - q.start) * s as f64 / q.segs() as f64,
        )
    };
    let mut pts: Vec<Pos2> = (0..=q.segs()).map(|s| at(s, q.outer)).collect();
    pts.extend((0..=q.segs()).rev().map(|s| at(s, q.inner)));
    pts
}

/// Ring allocation over the arena tree: ring 0 = the sized children of
/// the current node in one full turn; every deeper ring subdivides its
/// parent's arc by the θ ∝ v telescope, so a childless node (or one at
/// the depth limit) caps its span. FUP1: sub-pixel slivers neither
/// allocate nor recurse — their whole subtree would telescope into the
/// same invisible speck.
pub fn allocate(state: &FileUsageState, g: &Geom, depth: usize) -> Vec<Paint> {
    let mut out = Vec::new();
    let root = Job {
        idx: state.current(),
        start: 0.0,
        span: TAU,
        ring: 0,
        branch: 0,
    };
    walk(state, g, depth, &root, &mut out);
    out
}

/// One node's allocation job: the wedge `[start, start + span)` its sized
/// kids land in at `ring`. `branch` is the ring-0 rank whose hue family
/// the subtree rides (ring 0's kids seed it with their own rank).
struct Job {
    idx: u32,
    start: f64,
    span: f64,
    ring: usize,
    branch: usize,
}

/// One recursive ring pass: allocate `job.idx`'s sized kids into its
/// wedge at `job.ring`, then descend into each kid.
fn walk(state: &FileUsageState, g: &Geom, depth: usize, job: &Job, out: &mut Vec<Paint>) {
    if job.ring >= depth {
        return;
    }
    let kids = viz::sized_kids(state, job.idx);
    let vals: Vec<f64> = kids
        .iter()
        .map(|&i| state.node(i).map(|n| n.size_bytes).unwrap_or(0) as f64)
        .collect();
    let spans = sunburst_spans(&vals, MIN_ARC);
    for (rank, (&k, a)) in kids.iter().zip(&spans).enumerate() {
        let s = job.start + a.start / TAU * job.span;
        let e = job.start + a.end / TAU * job.span;
        // FUP1: the sliver gate holds at every ring — a telescoped arc
        // under [`MIN_ARC_PX`] of outer-edge length is never allocated.
        if is_sliver(s, e, g.outer as f64) {
            continue;
        }
        let b = if job.ring == 0 { rank } else { job.branch };
        out.push(Paint {
            idx: k,
            fill: super::palette::ring_fill(b, job.ring),
            ring: job.ring,
            inner: g.radii[job.ring] as f64,
            outer: g.radii[job.ring + 1] as f64,
            start: s,
            end: e,
        });
        let kid = Job {
            idx: k,
            start: s,
            span: e - s,
            ring: job.ring + 1,
            branch: b,
        };
        walk(state, g, depth, &kid, out);
    }
}

/// The ring fills as ONE explicit untextured [`egui::Mesh`]: every quad
/// splits into the direct triangle pair `[i0, o0, o1, i0, o1, i1]` on
/// `WHITE_UV` vertices (FUP1). Bypassing `Shape::convex_polygon` means
/// epaint's AA-feather miter expansion never runs on these fills, so a
/// thin sliver can only ever rasterize as a thin sliver — never an
/// off-screen spike. Sub-pixel arcs are dropped by the same
/// [`MIN_ARC_PX`] gate the allocator uses (belt and braces).
pub fn ring_mesh(g: &Geom, paints: &[Paint]) -> egui::Mesh {
    let outer = g.outer as f64;
    let mut mesh = egui::Mesh::default();
    for q in paints {
        if is_sliver(q.start, q.end, outer) {
            continue;
        }
        for [i0, o0, o1, i1] in sector_quads(g, q) {
            let base = mesh.vertices.len() as u32;
            for p in [i0, o0, o1, i1] {
                mesh.colored_vertex(p, q.fill);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }
    mesh
}

/// Paints the sunburst body: the hint circle, the mesh ring fills, the
/// separators, the hub and the hover/click interaction box. FUP1: the
/// plot rides the full `rect` (no legend zone reserves the floor).
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState, depth: usize) {
    let data = viz::data(state);
    if data.kids.is_empty() {
        viz::paint_no_data(ui, rect);
        return;
    }
    let depth = depth.clamp(MIN_SUNBURST_DEPTH, MAX_SUNBURST_DEPTH);
    let g = geom(rect, depth);
    let paints = allocate(state, &g, depth);
    // The arcs are polar, not rectilinear: one click box over the whole plot
    // circle, the manual [`hit_at`] deciding hover/click targets.
    let box_r = Rect::from_center_size(g.center, Vec2::splat((g.outer + HINT_GAP + 2.0) * 2.0));
    let resp = ui
        .allocate_rect(box_r, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
    let hover = pointer
        .filter(|p| box_r.contains(*p))
        .and_then(|p| hit_at(&g, p, &paints));
    let painter = ui.painter();
    paint_hint_circle(painter, &g);
    paint_rings(painter, &g, &paints);
    // Hover highlight: sharp white sector outline.
    if let Some(h) = hover {
        painter.add(Shape::closed_line(
            sector_outline(&g, &h),
            Stroke::new(1.0, theme::PRIMARY),
        ));
    }
    paint_hub(ui, &g, state);
    if resp.hovered() {
        if let (Some(h), Some(p)) = (hover, pointer) {
            viz::paint_tooltip(ui, rect, p, &viz::tooltip_lines(state, h.idx));
        }
    }
    if resp.clicked() {
        if let Some(h) = hover {
            state.drill_into_deep(h.idx);
        }
    }
}

/// The faint dashed hint circle just outside the outer radius: the
/// unexpanded rest of the circle (r2 grammar).
fn paint_hint_circle(painter: &egui::Painter, g: &Geom) {
    let hint_r = (g.outer + HINT_GAP) as f64;
    let ring_pts: Vec<Pos2> = (0..=96)
        .map(|s| point_at(g, hint_r, TAU * s as f64 / 96.0))
        .collect();
    painter.extend(Shape::dashed_line(
        &ring_pts,
        Stroke::new(1.0, theme::INK_DIM),
        4.0,
        3.0,
    ));
}

/// The ring fills (one untextured mesh for every arc — [`ring_mesh`]) +
/// the BG separators (a ring rule at every internal boundary + a radial
/// rule at every arc boundary wide enough to carry it — the mock's `SEP`
/// grammar, FUP1-gated so hairline arcs never smear a spoke).
fn paint_rings(painter: &egui::Painter, g: &Geom, paints: &[Paint]) {
    let mesh = ring_mesh(g, paints);
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
    for &r in &g.radii[1..g.radii.len() - 1] {
        painter.circle_stroke(g.center, r, Stroke::new(1.0, theme::BG));
    }
    let outer = g.outer as f64;
    for q in paints {
        if (q.end - q.start) * outer < SEP_MIN_PX {
            continue;
        }
        painter.line_segment(
            [point_at(g, q.inner, q.start), point_at(g, q.outer, q.start)],
            Stroke::new(1.0, theme::BG),
        );
    }
}

/// The hub identity readout: current dir name, subtree GB, dir count.
fn paint_hub(ui: &mut egui::Ui, g: &Geom, state: &FileUsageState) {
    let cur = state.current();
    let (name, bytes, dirs) = match state.node(cur) {
        Some(n) => (n.name.clone(), n.size_bytes, n.dir_count),
        None => (state.root_label().to_owned(), 0, 0),
    };
    // PA5 FU-1 honesty: while the walk is in flight the arena snapshot is
    // not the final word — the hub marks its totals `~` (indeterminate) so
    // the frame never shows two conflicting truths against the live band.
    let scanning = matches!(state.state(), ScanState::Scanning);
    let tilde = if scanning { "~" } else { "" };
    let gb = format!("{tilde}{} GB", gb1(bytes));
    let dir_meta = format!("{tilde}{} DIRS", crate::widgets::file_usage::comma(dirs));
    let ctx = ui.ctx();
    label_node(ctx, &name);
    ui.painter().text(
        g.center + Vec2::new(0.0, -14.0),
        Align2::CENTER_CENTER,
        &name,
        theme::exo(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
    label_node(ctx, &gb);
    ui.painter().text(
        g.center + Vec2::new(0.0, 2.0),
        Align2::CENTER_CENTER,
        &gb,
        theme::exo_bold(theme::LABEL_SIZE),
        theme::PRIMARY,
    );
    label_node(ctx, &dir_meta);
    ui.painter().text(
        g.center + Vec2::new(0.0, 18.0),
        Align2::CENTER_CENTER,
        &dir_meta,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}
