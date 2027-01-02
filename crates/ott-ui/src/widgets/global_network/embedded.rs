//! GN6: the compact embedded dashboard lens — the glanceable preview of the
//! Global Network surface inside a [`Panel::GlobalNet`](crate::layout::Panel::GlobalNet)
//! slot, with the sharp pop-out trigger that launches the full
//! 1280×760 `detail_shell` over the **same** [`GlobalNetworkState`] (rows,
//! filters, lens mode — the state is shared, never copied).
//!
//! Contract (the BA3 compact-card grammar over the GN4 lens):
//!
//! - **Identity band (T4):** the shared framing tag rule — the `GLOBAL NET`
//!   title with the single live `<N> ACTIVE` metric (the count of
//!   established remote connections — NC6 declutter: the cryptic
//!   `EST · LIS · UDP · TW` four-number run is retired) as its stat, cut
//!   into the 1px hairline exactly like the `MEMORY` / `DISK` / `GPU` title
//!   bars (this widget carries its own identity, so the panel-level shared
//!   tag rule stays off). The pop-out trigger chip rides the rule's right
//!   edge as its keep-out; the framing M3 guard drops the count on narrow
//!   rects — never the tag or the trigger. The filter story reads through
//!   the lens body's dim-not-hide dimming and the pop-out toolbar.
//! - **Lens preview:** the GN4 dot-matrix continents + bezier arcs over the
//!   same [`map_2d`] projection primitives, stripped to the glance grammar
//!   (no graticule / cc labels / home caption — those belong to the full
//!   lens). The continents ride V1 opt 1's adaptive coarse dot matrix at
//!   this compact scale (the 2° pitch would fuse into solid mush — see
//!   [`map_2d::land_mesh`]); dim-not-hide: non-matching arcs dim under the
//!   active filter, exactly like the full sheet.
//! - **Bundled trunks (AB2 + W3):** the compact scale folds dense metros
//!   fast — the same complete-linkage [`clusters::group_dense`] seam as the
//!   full [`map_2d`] lens runs over the arc plan ([`bundled_trunks`]), so a
//!   tight cluster renders **one** HOME→hub trunk (crisp ORed across its
//!   members) + **one** clean hub ring + micro-pinpoints for the bundled
//!   neighbours: zero overlapping rings, zero overlapping arcs, zero static
//!   text. W3 aligns the cluster grammar with the detail 2D map: the idle
//!   √-weighted halos + the focus floor ride the shared
//!   [`map_2d::halo::focus_and_idle_halos`] seam at the compact lens scale
//!   ([`map_2d::halo::HALO_SCALE_COMPACT`]) — a multi-city hover dims every
//!   other trunk / marker / ring to the quiet [`map_2d::halo::FOCUS_DIM_INK`]
//!   floor and fans the shared roster readout at the pointer (the anchored
//!   bloom + roster panel belong to the full sheet's body), an isolated
//!   marker keeps the single-target grammar.
//! - **Hover lock (QW5d):** the pointer over the lens body locks the nearest
//!   arc sweep / endpoint dot — the row highlights together and the crisp
//!   tooltip (the shared sharp-tooltip grammar) rides inside the frame.
//! - **GEO-OFFLINE (E15 §3.4):** continents + arcs hide behind the short
//!   drop-path note (the full hint rides the pop-out); `#c40606` never
//!   fires (no critical net state in this feature).
//! - **Pop-out trigger:** a sharp 1px chip hugging the header's right edge
//!   (expand-arrow strokes, `PointingHand` on hover) — the click opens the
//!   full surface; `Esc`/✕ closes it back to this preview.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::GeoStatus;

use crate::{
    theme,
    widgets::{
        file_usage::viz,
        framing,
        global_network::{clusters, label_node, map_2d, GlobalNetworkState},
        processes,
    },
};

/// Side inset of the header/body content (the r2 card's 12px inset).
pub const PAD_X: f32 = 12.0;
/// Vertical padding below the lens frame (the frame's bottom inset).
pub const PAD_Y: f32 = 6.0;
/// Pop-out trigger chip size (sharp rect, expand-arrow strokes inside).
pub const TRIGGER_W: f32 = 26.0;
pub const TRIGGER_H: f32 = 18.0;
/// Minimum lens body extent for the dot-matrix content (degenerate rects
/// keep the frame only — the production floor never comes close).
pub const BODY_MIN: f32 = 60.0;
/// The identity tag (the dashboard section-tag vocabulary).
pub const TAG: &str = "GLOBAL NET";
/// The compact GEO-OFFLINE note (the full drop-path hint rides the
/// pop-out's lens frame).
pub const GEO_NOTE: &str = "GEO DB NOT LOADED";

/// Resolved embedded layout (measure-then-paint, the BA3 grammar): every
/// anchor the painter consumes, with the framing M3 narrow-rect drop guard
/// already applied — the painter stays dumb and the contract stays
/// unit-testable.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedLayout {
    /// Pixel-snapped y of the identity tag rule (the framing grammar snap —
    /// the glyphs straddle it, exactly like the `MEMORY` title bar).
    pub rule_y: f32,
    /// The rule's span: the rect's left edge and the right limit clamped left
    /// of the trigger chip keep-out (framing QW8a-H1).
    pub rule_x0: f32,
    pub rule_x1: f32,
    /// `LEFT_CENTER` anchor + text of the live count readout
    /// (`None` = dropped by the framing M3 guard: no room beside the tag).
    pub counts: Option<String>,
    /// The pop-out trigger chip rect (header's right edge, centred on the
    /// rule — the rule's keep-out).
    pub trigger: Rect,
    /// The lens body rect (inside the frame padding, below the title bar on
    /// the shared [`framing::TITLE_CONTENT_GAP`] rhythm).
    pub body: Rect,
}

/// The live count readout: `<N> ACTIVE` — one clear metric, the count of
/// established remote connections (NC6 declutter: the old
/// `EST · LIS · UDP · TW` four-number run is retired; the full hero
/// counts stay on the pop-out shell's header meta).
pub fn counts_readout(state: &GlobalNetworkState) -> String {
    let (est, _, _, _) = state.counts();
    format!("{est} ACTIVE")
}

/// Measure-then-layout for [`paint_embedded`]: the framing tag-rule span
/// (with the trigger chip as its keep-out), the M3 count drop guard and the
/// lens body rect on the shared title-bar rhythm.
pub fn embedded_layout(
    ctx: &egui::Context,
    rect: Rect,
    state: &GlobalNetworkState,
) -> EmbeddedLayout {
    // T4: the identity band IS the shared framing tag rule — the same snap,
    // span math and M3 guard as the `MEMORY` / `DISK` / `GPU` title bars.
    let rule_y = rect.min.y.round() + 0.5;
    let trigger = Rect::from_min_size(
        Pos2::new(rect.max.x - PAD_X - TRIGGER_W, rule_y - TRIGGER_H / 2.0),
        Vec2::new(TRIGGER_W, TRIGGER_H),
    );
    let rule_x0 = rect.min.x;
    let rule_x1 = framing::tag_rule_right_limit(rect, Some(trigger));
    // The M3 guard decides the count readout: it paints beside the title only
    // when title + clear gap + stat fit the span; a cramped lane drops it
    // cleanly (the tag and the trigger never drop).
    let counts_text = counts_readout(state);
    let title_w = processes::measure(ctx, theme::exo_bold(theme::TAG_SIZE), TAG);
    let stat_w = processes::measure(ctx, theme::exo(theme::TAG_SIZE), &counts_text);
    let geo = framing::tag_rule_layout_at(rule_y, rule_x0, rule_x1, title_w, stat_w);
    let counts = geo.stat_visible.then_some(counts_text);
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x + PAD_X, framing::content_top(rect)),
        Pos2::new(rect.max.x - PAD_X, rect.max.y - PAD_Y),
    );
    EmbeddedLayout {
        rule_y,
        rule_x0,
        rule_x1,
        counts,
        trigger,
        body,
    }
}

/// AB2: the embedded lens's bundled-trunk plan over one arc plan — the
/// complete-linkage grouping the compact widget shares with the full
/// [`map_2d`] lens: a tight cluster folds behind **one** HOME→hub trunk +
/// **one** clean hub ring instead of N overlapping arcs/rings at the compact
/// scale. Pure (no ui, no state) so the painter stays thin and the bundling
/// contract stays unit-testable (the [`clusters`] precedent). W3: the idle
/// halo entries are NOT carried here — they ride the shared
/// [`map_2d::halo::focus_and_idle_halos`] seam at paint time (the focus gate
/// needs the hovered index), so both lenses stay on one source.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedBundles {
    /// The complete-linkage grouping over the plan's `(at, count)` markers
    /// (the [`clusters::CLUSTER_R`] hard cap — the `map_2d::world` seam).
    pub dense: clusters::DenseGroups,
    /// Plan-aligned draw gate: exactly one entry per cluster draws its
    /// HOME→hub trunk sweep — the hub, the busiest member.
    pub drawn: Vec<bool>,
    /// Per-cluster crisp gate: ORed across the cluster's members — a
    /// cluster reads crisp when ANY member matches the filter (the
    /// dim-not-hide group OR, the `dest_groups` precedent).
    pub trunk_crisp: Vec<bool>,
}

/// The bundled-trunk plan for [`paint_embedded`]: the complete-linkage
/// grouping over the plan's markers, the drawn-trunk gate (one hub per
/// cluster) and the per-cluster ORed crisp gate.
pub fn bundled_trunks(plan: &[map_2d::ArcPlan]) -> EmbeddedBundles {
    let markers: Vec<(Pos2, usize)> = plan.iter().map(|a| (a.at, a.count)).collect();
    let dense = clusters::group_dense(&markers, clusters::CLUSTER_R);
    let drawn: Vec<bool> = (0..plan.len()).map(|i| dense.is_hub(i)).collect();
    let mut trunk_crisp = vec![false; dense.cluster_count()];
    for (i, arc) in plan.iter().enumerate() {
        if arc.crisp {
            trunk_crisp[dense.cluster(i)] = true;
        }
    }
    EmbeddedBundles {
        dense,
        drawn,
        trunk_crisp,
    }
}

/// Paints the embedded lens into `rect` and returns `true` when the pop-out
/// trigger was clicked this frame (the app layer opens the full shell; the
/// shared [`GlobalNetworkState`] carries the snapshot + filters across).
pub fn paint_embedded(ui: &mut egui::Ui, rect: Rect, state: &GlobalNetworkState) -> bool {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return false;
    }
    // Owned context clone: `ui.ctx()` borrows `ui`, and the trigger
    // allocation below needs `ui` mutably.
    let ctx = ui.ctx().clone();
    let layout = embedded_layout(&ctx, rect, state);

    // Pop-out trigger first: the click allocation takes `ui` mutably, so it
    // lands before the painter borrow below.
    let resp = ui
        .allocate_rect(layout.trigger, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // QW5d: the lens body's hover allocation — the pointer position drives
    // the arc/dot highlight + tooltip inside the `Loaded` branch below.
    let body_hover = ui.allocate_rect(layout.body, Sense::hover());
    let painter = ui.painter();

    // Identity band: the shared framing tag rule (title + count stat cut
    // into the hairline) — the same grammar as every other panel title bar.
    paint_identity_band(&ctx, painter, &layout);

    // Pop-out chip: sharp 1px frame, expand-arrow strokes, pointing hand.
    if resp.hovered() {
        painter.rect_filled(
            layout.trigger,
            theme::RADIUS_SHARP,
            processes::over(theme::BG, 0.1),
        );
    }
    painter.rect_stroke(
        layout.trigger,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::INK_DIM),
        StrokeKind::Middle,
    );
    let ink = if resp.hovered() {
        theme::PRIMARY
    } else {
        theme::INK_SUB
    };
    paint_expand_icon(painter, layout.trigger.center(), ink);
    label_node(&ctx, "Open Global Network");

    // Lens body: sharp frame + the GN4 preview (or the GEO-OFFLINE note).
    if layout.body.width() <= BODY_MIN || layout.body.height() <= BODY_MIN {
        return resp.clicked();
    }
    painter.rect_stroke(
        layout.body,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
        StrokeKind::Middle,
    );
    match state.geo() {
        GeoStatus::Loaded { .. } => {
            let proj = map_2d::Projection::new(layout.body);
            let plan = map_2d::arc_plan(state, proj);
            // NC5: the locator-resolved home (design default until it
            // settles) — the embedded lens rides the same answer as the
            // full lenses; the projected point feeds the trunks, the hover
            // hit test and the home dot alike.
            let (home_lat, home_lon) = state.home_geo();
            let home = map_2d::contained(
                proj.project(home_lon, home_lat)
                    .unwrap_or_else(|| proj.body.center()),
                proj.body,
                map_2d::HOME_PAD,
            );
            // AB2: the complete-linkage bundling over the plan's markers —
            // dense regions fold behind one HOME→hub trunk + one hub ring
            // instead of N overlapping arcs/rings at the compact scale.
            let bundles = bundled_trunks(&plan);
            // QW5d: nearest-target selection — the hovered row's arc +
            // marker light up together (hover is the explicit intent, it
            // outranks the filter's dim-not-hide dimming). AB2: the arc
            // candidates ride the drawn trunks only, so the hit region rides
            // the sweep pixel-for-pixel (endpoint dots stay ungated — every
            // marker paints, ring or micro-pinpoint).
            let hover: Option<(usize, Pos2)> = body_hover.hover_pos().and_then(|p| {
                map_2d::hover::hit_test_drawn(p, &plan, home, &proj, &bundles.drawn)
                    .map(|h| (h.index(), p))
            });
            // QW5b belt-and-braces: the lens content clips to the frame body
            // (the frame stroke itself stays unclipped so its hairline rides
            // the rect edge centred). Owned clone: the ui reference would not
            // survive the borrow below.
            let mut lens = ui.painter().clone();
            lens.set_clip_rect(proj.body);
            paint_dot_matrix(&lens, &proj);
            paint_arc_preview(&lens, &proj, &plan, home, &bundles, hover.map(|(i, _)| i));
            paint_home_dot(&lens, home);
            // QW5d: the crisp tooltip rides last — clamped inside the body
            // (the shared sharp-tooltip grammar). W3: the readout rides the
            // one [`map_2d::hover_tooltip`] seam — a multi-city hover fans
            // the roster at the pointer, an isolated city its single-city.
            if let Some((idx, p)) = hover {
                let lines = map_2d::hover_tooltip(&plan, &bundles.dense, idx);
                viz::paint_tooltip(ui, proj.body, p, &lines);
            }
        }
        _ => {
            label_node(&ctx, GEO_NOTE);
            painter.text(
                layout.body.center(),
                Align2::CENTER_CENTER,
                GEO_NOTE,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_DIM,
            );
        }
    }
    resp.clicked()
}

/// The identity band: the shared framing tag rule — the `GLOBAL NET` title
/// with the live count readout as its stat, cut into the 1px hairline with
/// the edge stubs and clear gaps (T4: the same grammar, snap and M3 drop
/// guard as the `MEMORY` / `DISK` / `GPU` title bars; the trigger chip owns
/// the rule's right keep-out).
fn paint_identity_band(ctx: &egui::Context, painter: &egui::Painter, layout: &EmbeddedLayout) {
    framing::paint_tag_rule_at(
        ctx,
        painter,
        layout.rule_y,
        layout.rule_x0,
        layout.rule_x1,
        TAG,
        layout.counts.as_deref().unwrap_or(""),
    );
}

/// The dot-matrix continents: P1 — the cached land-dot mesh (the embedded
/// lens's own cache slot, keyed on this body rect + ppp; the GN4 square-pitch
/// resampling lives verbatim in `map_2d::land_mesh`, and at this compact
/// scale the mesh's lattice resolves to V1 opt 1's adaptive coarse dot
/// matrix — 4.5px pitch, ≥50% mask coverage — instead of the 2° mush),
/// stripped to land dots — no graticule, no labels at the compact scale.
/// Rebuilds only on resize/move/DPI change; steady-state frames pay one
/// `Shape::Mesh` add.
fn paint_dot_matrix(painter: &egui::Painter, proj: &map_2d::Projection) {
    map_2d::land_mesh::paint_embedded_dots(painter, proj.body);
}

/// The bundled arc preview (AB2 + W3): the arc plan folded through
/// [`bundled_trunks`] — one HOME→hub trunk per cluster (crisp ORed across
/// its members) + one clean hub ring per cluster, the bundled neighbours
/// dropping to micro-pinpoints: zero overlapping rings, zero overlapping
/// arcs and zero static text at the compact scale. U3 Option A: the ink +
/// width ride [`map_2d::arc_style`] — the same 2-tier contrast grammar as
/// the full lenses (soft white active / pure white hovered / quiet dim), so
/// the arcs pop at the compact scale too. QW5d: the hovered entry's whole
/// cluster lights together (the `same_cluster` gate); isolated markers keep
/// the single-target grammar.
///
/// W3 (the detail 2D map's cluster grammar, one source): the subtle idle
/// √-weighted halos + the focus floor ride [`map_2d::halo::focus_and_idle_halos`]
/// at the compact lens scale ([`map_2d::halo::HALO_SCALE_COMPACT`]) — a
/// multi-city hover opens the floor (every non-hot trunk / marker / ring
/// steps down to the quiet [`map_2d::halo::FOCUS_DIM_INK`] tier, the focused
/// hub's idle ring yields; the anchored bloom + roster panel belong to the
/// full sheet's body — the floor + the full-ink cluster carry the compact
/// hover), an isolated hover opens nothing. The embedded lens has no ledger,
/// so the floor gates on the pointer focus alone. The argument count rides
/// the workspace's `too_many_arguments` lint (the `map_2d::world` painters'
/// precedent).
#[allow(clippy::too_many_arguments)]
fn paint_arc_preview(
    painter: &egui::Painter,
    proj: &map_2d::Projection,
    plan: &[map_2d::ArcPlan],
    home: Pos2,
    bundles: &EmbeddedBundles,
    hot: Option<usize>,
) {
    // W3: the shared focus gate + idle halo entries (the focused hub's ring
    // yields; isolated markers never carry a ring) at the compact tune.
    let (focus, halo_entries) =
        map_2d::halo::focus_and_idle_halos(&bundles.dense, hot, |i| plan[i].at);
    let floor = focus.is_some();
    // AB3 idle grammar: the subtle √-weighted halo rings under the trunks
    // (the shared collision guard skips clashing rings honestly).
    map_2d::halo::paint_idle_halos(
        painter,
        &halo_entries,
        floor,
        map_2d::halo::HALO_SCALE_COMPACT,
    );
    let hot_of = |i: usize| hot.is_some_and(|h| h == i || bundles.dense.same_cluster(h, i));
    for (i, arc) in plan.iter().enumerate() {
        if bundles.drawn[i] {
            // The bundled trunk: HOME → hub, the cluster's crisp gate ORed
            // across its members (the dim-not-hide group OR). W3: under an
            // open floor every non-hot trunk steps down to the quiet
            // background ink, so the hovered cluster pops (the detail 2D
            // map's focus-floor grammar).
            let (ink, w) = if floor && !hot_of(i) {
                (map_2d::halo::FOCUS_DIM_INK, 1.0)
            } else {
                map_2d::arc_style(bundles.trunk_crisp[bundles.dense.cluster(i)], hot_of(i))
            };
            let (c0, c1) = map_2d::bow_controls_fit(home, arc.at, proj.body);
            painter.add(egui::epaint::PathShape::line(
                map_2d::bezier_points(home, c0, c1, arc.at),
                Stroke::new(w, ink),
            ));
        }
        // The markers: the hub keeps the ring grammar (its trunk's landing),
        // the bundled neighbours drop to clean micro-pinpoints (the shared
        // Option 4 roles — no competing outer ring at the compact scale).
        // W3: the open floor steps every non-hot marker down with the trunks.
        let lit = hot_of(i);
        if bundles.dense.role(i) == clusters::MarkerRole::Micro {
            let ink = if floor && !lit {
                map_2d::halo::FOCUS_DIM_INK
            } else {
                map_2d::micro_ink(arc.crisp, lit)
            };
            painter.circle_filled(arc.at, clusters::MICRO_R, ink);
        } else {
            let (ink, _) = if floor && !lit {
                (map_2d::halo::FOCUS_DIM_INK, 1.0)
            } else {
                map_2d::arc_style(arc.crisp, lit)
            };
            painter.circle_stroke(arc.at, 3.0, Stroke::new(if lit { 1.6 } else { 1.0 }, ink));
            painter.circle_filled(arc.at, 1.2, ink);
        }
        if lit {
            // The lock ring: one step outside the marker grammar (never
            // dimmed — the hot cluster keeps its full grammar).
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
    }
}

/// The home marker at the compact scale: the ringed dot only (the full
/// lens's crosshair ticks + caption belong to the 1280px sheet). NC5: the
/// projected home point rides the caller's locator-resolved answer (the
/// same point the trunks sweep from).
fn paint_home_dot(painter: &egui::Painter, home: Pos2) {
    painter.circle_stroke(home, 5.0, Stroke::new(1.2, theme::PRIMARY));
    painter.circle_filled(home, 1.5, theme::PRIMARY);
}

/// The expand-arrow icon: one diagonal with arrowhead strokes at both ends
/// (the font-glyph-independent expand grammar, detail_shell's ✕ pattern).
fn paint_expand_icon(painter: &egui::Painter, center: Pos2, ink: eframe::egui::Color32) {
    let stroke = Stroke::new(1.2, ink);
    let (a, b) = (
        Pos2::new(center.x - 3.5, center.y + 3.5),
        Pos2::new(center.x + 3.5, center.y - 3.5),
    );
    painter.line_segment([a, b], stroke);
    // Arrowheads: back-ticks at both ends of the diagonal.
    painter.line_segment([b, Pos2::new(b.x - 3.0, b.y)], stroke);
    painter.line_segment([b, Pos2::new(b.x, b.y + 3.0)], stroke);
    painter.line_segment([a, Pos2::new(a.x + 3.0, a.y)], stroke);
    painter.line_segment([a, Pos2::new(a.x, a.y - 3.0)], stroke);
}
