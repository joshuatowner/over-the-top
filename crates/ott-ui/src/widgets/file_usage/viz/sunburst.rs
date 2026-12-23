//! FU5 sunburst painter: concentric area-honest rings over the shared
//! [`VizData`] cells (FU3 solver) — ring 0 = the current node's sized
//! children from 12 o'clock clockwise, ring 1 = the subdivision branch
//! remapped into its parent's arc, a faint dashed hint circle for the
//! unexpanded rest, the hub identity readout and the bottom legend row.
//! Monochrome fills from the [`super::rank_color`] ladder; the hovered arc
//! gets a sharp white outline + tooltip; clicks drill via
//! [`FileUsageState::drill_into_deep`]. `#c40606` never fires here.

use std::f64::consts::TAU;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use ott_core::{sunburst_ring_radii, sunburst_spans, SunburstArc};

use crate::{
    theme,
    widgets::{
        file_usage::{gb1, label_node, rank_color, viz, FileUsageState, ScanState},
        processes,
    },
};

/// Hole radius as a fraction of the outer radius (the r2 hub proportion).
pub const HOLE_FRAC: f32 = 0.34;
/// Plot padding inside the body rect.
pub const PAD: f32 = 12.0;
/// Legend row height at the body bottom.
pub const LEGEND_H: f32 = 22.0;
/// Gutter between the plot (dashed hint circle) and the legend row (PA5
/// FU-6: the legend sat flush against the floor with no breathing room).
pub const LEGEND_GUTTER: f32 = 8.0;
/// Legend swatch side.
pub const SWATCH: f32 = 8.0;
/// Gap between legend entries.
pub const LEGEND_GAP: f32 = 14.0;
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
/// Arc span below which the in-arc label is dropped (rad).
pub const LABEL_MIN_SPAN: f64 = 0.5;
/// Band thickness below which the in-arc label is dropped (px).
pub const LABEL_MIN_BAND: f32 = 14.0;
/// Fill brightness above which the in-arc label inverts to the dark ink.
pub const BRIGHT_FLOOR: u8 = 140;

/// The polar frame of one sunburst plot (square-fitted circle).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geom {
    /// Circle center.
    pub center: Pos2,
    /// Outer radius (ring 1 outer boundary).
    pub outer: f32,
    /// Hole radius (hub).
    pub hole: f32,
    /// Ring-0/ring-1 boundary radius.
    pub r1: f32,
}

/// Pure polar frame over a plot rect.
pub fn geom(plot: Rect) -> Geom {
    let center = plot.center();
    let outer = ((plot.width().min(plot.height()) / 2.0) - PAD).max(1.0);
    let hole = outer * HOLE_FRAC;
    let radii = sunburst_ring_radii(outer as f64, hole as f64, 2);
    Geom {
        center,
        outer,
        hole,
        r1: radii[1] as f32,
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
    /// Luminance fill.
    pub fill: Color32,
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

/// Ring allocation over the shared data: ring 0 = the sized children in one
/// full turn, ring 1 = the subdivision branch remapped proportionally into
/// its parent's arc (the FU3 `θ ∝ v` telescope at both depths).
pub fn allocate(data: &viz::VizData, g: &Geom) -> Vec<Paint> {
    let n0 = data.kids.len();
    let vals0: Vec<f64> = data.kids.iter().map(|c| c.bytes as f64).collect();
    let spans0 = sunburst_spans(&vals0, MIN_ARC);
    let mut out: Vec<Paint> = data
        .kids
        .iter()
        .zip(&spans0)
        .map(|(c, a)| Paint {
            idx: c.idx,
            fill: rank_color(c.rank, n0),
            inner: g.hole as f64,
            outer: g.r1 as f64,
            start: a.start,
            end: a.end,
        })
        .collect();
    if let (Some(sub), Some(parent)) = (&data.sub, sub_arc(data, &spans0)) {
        let vals1: Vec<f64> = sub.kids.iter().map(|c| c.bytes as f64).collect();
        let spans1 = sunburst_spans(&vals1, MIN_ARC);
        let n1 = sub.kids.len();
        let span = parent.span();
        out.extend(sub.kids.iter().zip(&spans1).map(|(c, a)| Paint {
            idx: c.idx,
            fill: rank_color(c.rank, n1),
            inner: g.r1 as f64,
            outer: g.outer as f64,
            start: parent.start + a.start / TAU * span,
            end: parent.start + a.end / TAU * span,
        }));
    }
    out
}

/// The parent's ring-0 arc for the subdivision branch (`None` when the
/// branch is not among the allocated kids).
fn sub_arc(data: &viz::VizData, spans0: &[SunburstArc]) -> Option<SunburstArc> {
    let sub_idx = data.sub.as_ref()?.idx;
    let pos = data.kids.iter().position(|c| c.idx == sub_idx)?;
    spans0.get(pos).copied()
}

/// Paints the sunburst body: hint circle, ring fills, separators, in-arc
/// labels, hub, legend + the hover/click interaction box.
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) {
    let data = viz::data(state);
    if data.kids.is_empty() {
        viz::paint_no_data(ui, rect);
        return;
    }
    let plot = Rect::from_min_size(
        rect.min,
        Vec2::new(
            rect.width(),
            (rect.height() - LEGEND_H - LEGEND_GUTTER).max(0.0),
        ),
    );
    let g = geom(plot);
    let paints = allocate(&data, &g);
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
    paint_arc_labels(ui, &g, &paints, state);
    paint_hub(ui, &g, state);
    paint_legend(ui, rect, &g, &data);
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

/// The ring fills (one convex quad fan per arc) + the BG separators (the
/// ring rule + radial rules at every arc boundary).
fn paint_rings(painter: &egui::Painter, g: &Geom, paints: &[Paint]) {
    for q in paints {
        for quad in sector_quads(g, q) {
            painter.add(Shape::convex_polygon(
                quad.to_vec(),
                q.fill,
                Stroke::new(0.0, Color32::TRANSPARENT),
            ));
        }
    }
    painter.circle_stroke(g.center, g.r1, Stroke::new(1.0, theme::BG));
    for q in paints {
        painter.line_segment(
            [point_at(g, q.inner, q.start), point_at(g, q.outer, q.start)],
            Stroke::new(1.0, theme::BG),
        );
    }
}

/// In-arc labels where span + band fit (horizontal, contrast-safe).
/// **One caption ring (PA5 FU-5):** only ring-0 arcs carry an in-arc caption;
/// the subdivision ring's pair at a foreign outer radius read as a scattered
/// inner/outer alternation around the circle. Ring-1 truth stays in the hover
/// tooltip and the one-drill-away ledger.
fn paint_arc_labels(ui: &mut egui::Ui, g: &Geom, paints: &[Paint], state: &FileUsageState) {
    for q in paints {
        let ring0 = q.outer <= g.r1 as f64 + 0.5;
        if ring0
            && q.end - q.start >= LABEL_MIN_SPAN
            && (q.outer - q.inner) as f32 >= LABEL_MIN_BAND
        {
            let mid = (q.start + q.end) / 2.0;
            let r = (q.inner + q.outer) / 2.0;
            if let Some(node) = state.node(q.idx) {
                let text = format!("{} {}", node.name.to_uppercase(), gb1(node.size_bytes));
                let ink = if q.fill.r() >= BRIGHT_FLOOR {
                    theme::BG
                } else {
                    theme::PRIMARY
                };
                label_node(ui.ctx(), &text);
                ui.painter().text(
                    point_at(g, r, mid),
                    Align2::CENTER_CENTER,
                    &text,
                    theme::exo(theme::MICRO_SIZE),
                    ink,
                );
            }
        }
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

/// The bottom legend row: swatch + `NAME GB` per ring-0 cell, centered;
/// overflow entries drop honestly (never a crushed legend).
fn paint_legend(ui: &mut egui::Ui, rect: Rect, g: &Geom, data: &viz::VizData) {
    let font = theme::exo(theme::MICRO_SIZE);
    let items: Vec<(Color32, String)> = data
        .kids
        .iter()
        .map(|c| {
            (
                rank_color(c.rank, data.kids.len()),
                format!("{} {}", c.name.to_uppercase(), gb1(c.bytes)),
            )
        })
        .collect();
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, t)| SWATCH + 6.0 + processes::measure(ui.ctx(), font.clone(), t))
        .collect();
    let total: f32 =
        widths.iter().sum::<f32>() + LEGEND_GAP * (widths.len().saturating_sub(1)) as f32;
    let mut x = g.center.x - total / 2.0;
    let cy = rect.max.y - LEGEND_H / 2.0;
    for ((fill, text), w) in items.iter().zip(&widths) {
        if x + *w > rect.max.x - 4.0 {
            break;
        }
        let sw = Rect::from_min_size(Pos2::new(x, cy - SWATCH / 2.0), Vec2::splat(SWATCH));
        ui.painter().rect_filled(sw, theme::RADIUS_SHARP, *fill);
        label_node(ui.ctx(), text);
        ui.painter().text(
            Pos2::new(x + SWATCH + 6.0, cy),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            theme::INK_SUB,
        );
        x += *w + LEGEND_GAP;
    }
}
