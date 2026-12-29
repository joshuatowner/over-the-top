//! FU3 sunburst painter: the Option A redesign — concentric area-honest
//! rings over the arena tree (ring 0 = the current node's sized children
//! from 12 o'clock clockwise; every deeper ring subdivides its parent's
//! arc by the θ ∝ v telescope), Option A's muted dark-HUD branch hues
//! fading gently outward by ring depth ([`super::palette`] — the single
//! approved colour exception), the hub identity readout and a wrapped
//! legend computed strictly inside the pane. The hovered arc gets a sharp
//! white outline + tooltip; clicks drill via
//! [`FileUsageState::drill_into_deep`]. `#c40606` never fires here.

use std::f64::consts::TAU;

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use ott_core::{sunburst_ring_radii, sunburst_spans, MAX_SUNBURST_DEPTH, MIN_SUNBURST_DEPTH};

use crate::{
    theme,
    widgets::{
        file_usage::{gb1, label_node, viz, FileUsageState, ScanState},
        processes,
    },
};

/// Hole radius as a fraction of the outer radius (the r2 hub proportion).
pub const HOLE_FRAC: f32 = 0.34;
/// Plot padding inside the body rect.
pub const PAD: f32 = 12.0;
/// Gutter between the plot (dashed hint circle) and the legend zone (PA5
/// FU-6: the legend sat flush against the floor with no breathing room).
pub const LEGEND_GUTTER: f32 = 8.0;
/// Legend swatch side.
pub const SWATCH: f32 = 8.0;
/// Gap between legend entries.
pub const LEGEND_GAP: f32 = 14.0;
/// Legend row pitch (the mock's 16px wrapped rows).
pub const LEGEND_ROW_H: f32 = 16.0;
/// Bottom padding under the last legend row.
pub const LEGEND_BOT_PAD: f32 = 6.0;
/// Side padding the wrapped legend rows must stay inside (FU3
/// containment: never past the modal border).
pub const LEGEND_PAD_X: f32 = 12.0;
/// Wrapped-legend row cap — entries past it drop honestly (never a
/// crushed legend, never an overflowing one).
pub const LEGEND_MAX_ROWS: usize = 3;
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
/// Arc span below which the in-arc label is dropped (rad) — the mock's
/// 0.9 caption gate: only the widest ring-0 arcs carry an in-arc name
/// (narrower arcs would bleed their text past the radial separators).
pub const LABEL_MIN_SPAN: f64 = 0.9;
/// Band thickness below which the in-arc label is dropped (px).
pub const LABEL_MIN_BAND: f32 = 14.0;

/// The legend zone height for `rows` wrapped rows.
pub fn legend_height(rows: usize) -> f32 {
    rows as f32 * LEGEND_ROW_H + LEGEND_BOT_PAD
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
/// the depth limit) caps its span.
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

/// Paints the sunburst body: the wrapped legend zone reserves the floor
/// first, then the hint circle, ring fills, separators, in-arc labels,
/// hub and the hover/click interaction box.
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState, depth: usize) {
    let data = viz::data(state);
    if data.kids.is_empty() {
        viz::paint_no_data(ui, rect);
        return;
    }
    let depth = depth.clamp(MIN_SUNBURST_DEPTH, MAX_SUNBURST_DEPTH);
    let rows = legend_layout(ui, rect.width(), &data);
    let plot = Rect::from_min_size(
        rect.min,
        Vec2::new(
            rect.width(),
            (rect.height() - legend_height(rows.len()) - LEGEND_GUTTER).max(0.0),
        ),
    );
    let g = geom(plot, depth);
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
    paint_arc_labels(ui, &g, &paints, state);
    paint_hub(ui, &g, state);
    paint_legend_rows(ui, rect, &rows);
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

/// The ring fills (one convex quad fan per arc) + the BG separators (a
/// ring rule at every internal boundary + a radial rule at every arc
/// boundary — the mock's `SEP` grammar).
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
    for &r in &g.radii[1..g.radii.len() - 1] {
        painter.circle_stroke(g.center, r, Stroke::new(1.0, theme::BG));
    }
    for q in paints {
        painter.line_segment(
            [point_at(g, q.inner, q.start), point_at(g, q.outer, q.start)],
            Stroke::new(1.0, theme::BG),
        );
    }
}

/// In-arc labels where span + band fit (horizontal, contrast-safe).
/// **One caption ring (PA5 FU-5):** only ring-0 arcs carry an in-arc
/// caption — deeper-ring truth stays in the hover tooltip and the
/// one-drill-away ledger. The ink follows the Option A
/// [`super::palette::ink_on`] rule
/// (dark on the bright inner ring, white on the faded outer bands).
fn paint_arc_labels(ui: &mut egui::Ui, g: &Geom, paints: &[Paint], state: &FileUsageState) {
    for q in paints {
        if q.ring == 0
            && q.end - q.start >= LABEL_MIN_SPAN
            && (q.outer - q.inner) as f32 >= LABEL_MIN_BAND
        {
            let mid = (q.start + q.end) / 2.0;
            let r = (q.inner + q.outer) / 2.0;
            if let Some(node) = state.node(q.idx) {
                let text = format!("{} {}", node.name.to_uppercase(), gb1(node.size_bytes));
                let ink = super::palette::ink_on(q.fill);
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

/// One measured legend entry (swatch + `NAME GB`).
#[derive(Debug, Clone)]
pub struct LegendItem {
    /// The ring-0 branch hue swatch.
    pub fill: Color32,
    /// The `NAME GB` caption.
    pub text: String,
    /// Swatch + gap + text width (the inter-entry gap rides the row).
    pub width: f32,
}

/// One wrapped legend row (centered inside the pane when painted).
#[derive(Debug, Clone, Default)]
pub struct LegendRow {
    /// The row's entries, in ring-0 order.
    pub items: Vec<LegendItem>,
    /// Sum of the entry widths plus the inter-entry gaps.
    pub total: f32,
}

/// Greedy wrap of the ring-0 legend entries into rows that fit the pane
/// width ([`LEGEND_PAD_X`] per side, the mock's `_legend_layout`): entries
/// past [`LEGEND_MAX_ROWS`] rows — or a single entry wider than the pane —
/// drop honestly, so the legend can never overflow the pane (FU3
/// containment: never past the modal border).
pub fn legend_layout(ui: &egui::Ui, pane_w: f32, data: &viz::VizData) -> Vec<LegendRow> {
    let font = theme::exo(theme::MICRO_SIZE);
    let avail = (pane_w - 2.0 * LEGEND_PAD_X).max(0.0);
    let mut rows: Vec<LegendRow> = vec![LegendRow::default()];
    for c in &data.kids {
        let text = format!("{} {}", c.name.to_uppercase(), gb1(c.bytes));
        let w = SWATCH + 6.0 + processes::measure(ui.ctx(), font.clone(), &text);
        if w > avail {
            continue; // wider than the whole pane: drop honestly
        }
        let last = rows.last().expect("seeded row");
        let fits = last.items.is_empty() || last.total + LEGEND_GAP + w <= avail;
        if !fits {
            if rows.len() == LEGEND_MAX_ROWS {
                break; // row cap: the remaining entries drop honestly
            }
            rows.push(LegendRow::default());
        }
        let row = rows.last_mut().expect("pushed row");
        row.total = if row.items.is_empty() {
            w
        } else {
            row.total + LEGEND_GAP + w
        };
        row.items.push(LegendItem {
            fill: super::palette::ring_fill(c.rank, 0),
            text,
            width: w,
        });
    }
    rows.retain(|r| !r.items.is_empty());
    rows
}

/// The bottom legend: wrapped rows centered inside the pane, bottom-
/// anchored above the body floor (the mock's `_legend_emit` grammar).
fn paint_legend_rows(ui: &mut egui::Ui, rect: Rect, rows: &[LegendRow]) {
    let font = theme::exo(theme::MICRO_SIZE);
    let top = rect.max.y - LEGEND_BOT_PAD - rows.len() as f32 * LEGEND_ROW_H;
    for (r, row) in rows.iter().enumerate() {
        let mut x = rect.center().x - row.total / 2.0;
        let cy = top + r as f32 * LEGEND_ROW_H + LEGEND_ROW_H / 2.0;
        for item in &row.items {
            let sw = Rect::from_min_size(Pos2::new(x, cy - SWATCH / 2.0), Vec2::splat(SWATCH));
            ui.painter().rect_filled(sw, theme::RADIUS_SHARP, item.fill);
            label_node(ui.ctx(), &item.text);
            ui.painter().text(
                Pos2::new(x + SWATCH + 6.0, cy),
                Align2::LEFT_CENTER,
                &item.text,
                font.clone(),
                theme::INK_SUB,
            );
            x += item.width + LEGEND_GAP;
        }
    }
}
