//! GN6: the compact embedded dashboard lens — the glanceable preview of the
//! Global Network surface inside a [`Panel::GlobalNet`](crate::layout::Panel::GlobalNet)
//! slot, with the sharp pop-out trigger that launches the full
//! 1280×760 `detail_shell` over the **same** [`GlobalNetworkState`] (rows,
//! filters, lens mode — the state is shared, never copied).
//!
//! Contract (the BA3 compact-card grammar over the GN4 lens):
//!
//! - **Identity band:** the `GLOBAL NET` tag (the framing dashboard-tag
//!   grammar — this widget carries its own identity, so the shared tag rule
//!   stays off) + the live `EST · LIS · UDP` count readout (+ `TW` while
//!   the churn-demo state is present) + the filter caption while a filter
//!   is active (the shared-state tell). Narrow rects drop the count, then
//!   the caption — never the tag or the trigger.
//! - **Lens preview:** the GN4 dot-matrix continents + bezier arcs over the
//!   same [`map_2d`] projection primitives, stripped to the glance grammar
//!   (no graticule / cc labels / home caption — those belong to the full
//!   lens). Dim-not-hide: non-matching arcs dim under the active filter,
//!   exactly like the full sheet.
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
        global_network::{
            label_node,
            map_2d::{self, mask},
            GlobalNetworkState,
        },
        processes,
    },
};

/// Identity band height (the compact card's header grammar).
pub const HEADER_H: f32 = 28.0;
/// Side inset of the header/body content (the r2 card's 12px inset).
pub const PAD_X: f32 = 12.0;
/// Vertical padding between the identity band and the lens frame.
pub const PAD_Y: f32 = 6.0;
/// Pop-out trigger chip size (sharp rect, expand-arrow strokes inside).
pub const TRIGGER_W: f32 = 26.0;
pub const TRIGGER_H: f32 = 18.0;
/// Gap between the tag and the count readout.
pub const TAG_GAP: f32 = 10.0;
/// Minimum rect width for the live count readout (drops below it).
pub const COUNTS_MIN_W: f32 = 320.0;
/// Minimum rect width for the filter caption (drops below it; the pop-out
/// always carries the full filter story).
pub const FILTER_MIN_W: f32 = 460.0;
/// Minimum lens body extent for the dot-matrix content (degenerate rects
/// keep the frame only — the production floor never comes close).
pub const BODY_MIN: f32 = 60.0;
/// The identity tag (the dashboard section-tag vocabulary).
pub const TAG: &str = "GLOBAL NET";
/// The compact GEO-OFFLINE note (the full drop-path hint rides the
/// pop-out's lens frame).
pub const GEO_NOTE: &str = "GEO DB NOT LOADED";

/// Resolved embedded layout (measure-then-paint, the BA3 grammar): every
/// anchor the painter consumes, with the narrow-rect drop guards already
/// applied — the painter stays dumb and the contract stays unit-testable.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedLayout {
    /// `LEFT_CENTER` anchor of the `GLOBAL NET` tag.
    pub tag: Pos2,
    /// `LEFT_CENTER` anchor + text of the live count readout
    /// (`None` = dropped: no room beside the tag).
    pub counts: Option<(Pos2, String)>,
    /// `LEFT_CENTER` anchor + text of the filter caption
    /// (`None` = no filter active, or dropped: no room).
    pub filter: Option<(Pos2, String)>,
    /// The pop-out trigger chip rect (header's right edge).
    pub trigger: Rect,
    /// The lens body rect (inside the frame padding, below the band).
    pub body: Rect,
}

/// The live count readout: `EST {e} · LIS {l} · UDP {u}`, plus ` · TW {t}`
/// while TIME_WAIT rows are present (the r2 churn-demo state — the hero
/// counts stay EST/LIS/UDP otherwise, E15 §6).
pub fn counts_readout(state: &GlobalNetworkState) -> String {
    let (est, listen, udp, twait) = state.counts();
    let mut out = format!("EST {est} · LIS {listen} · UDP {udp}");
    if twait > 0 {
        out.push_str(&format!(" · TW {twait}"));
    }
    out
}

/// Measure-then-layout for [`paint_embedded`]: the identity band anchors,
/// the drop guards and the lens body rect.
pub fn embedded_layout(
    ctx: &egui::Context,
    rect: Rect,
    state: &GlobalNetworkState,
) -> EmbeddedLayout {
    let header_cy = rect.min.y + HEADER_H / 2.0;
    let trigger = Rect::from_min_size(
        Pos2::new(
            rect.max.x - PAD_X - TRIGGER_W,
            rect.min.y + (HEADER_H - TRIGGER_H) / 2.0,
        ),
        Vec2::new(TRIGGER_W, TRIGGER_H),
    );
    let tag = Pos2::new(rect.min.x + PAD_X, header_cy);
    let mut cursor_x =
        tag.x + processes::measure(ctx, theme::exo_bold(theme::TAG_SIZE), TAG) + TAG_GAP;
    // Drop guards: the count readout goes first, then the filter caption —
    // the tag and the trigger never drop (they are the identity + the exit).
    let counts = (rect.width() >= COUNTS_MIN_W).then(|| {
        let text = counts_readout(state);
        let anchor = Pos2::new(cursor_x, header_cy);
        cursor_x += processes::measure(ctx, theme::exo(theme::TAG_SIZE), &text) + TAG_GAP;
        (anchor, text)
    });
    let filter = match state.filters().describe() {
        Some(text) if rect.width() >= FILTER_MIN_W => Some((Pos2::new(cursor_x, header_cy), text)),
        _ => None,
    };
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x + PAD_X, rect.min.y + HEADER_H + PAD_Y),
        Pos2::new(rect.max.x - PAD_X, rect.max.y - PAD_Y),
    );
    EmbeddedLayout {
        tag,
        counts,
        filter,
        trigger,
        body,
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

    // Identity band: the dashboard-tag grammar (bold caps, dim ink) + the
    // live count + the filter caption.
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
            let home = map_2d::contained(
                proj.project(map_2d::HOME_LON, map_2d::HOME_LAT)
                    .unwrap_or_else(|| proj.body.center()),
                proj.body,
                map_2d::HOME_PAD,
            );
            // QW5d: nearest-target selection — the hovered row's arc +
            // marker light up together (hover is the explicit intent, it
            // outranks the filter's dim-not-hide dimming).
            let hover: Option<(usize, Pos2)> = body_hover.hover_pos().and_then(|p| {
                map_2d::hover::hit_test(p, &plan, home, proj.body).map(|h| (h.index(), p))
            });
            // QW5b belt-and-braces: the lens content clips to the frame body
            // (the frame stroke itself stays unclipped so its hairline rides
            // the rect edge centred). Owned clone: the ui reference would not
            // survive the borrow below.
            let mut lens = ui.painter().clone();
            lens.set_clip_rect(proj.body);
            paint_dot_matrix(&lens, &proj);
            paint_arc_preview(&lens, &proj, &plan, home, hover.map(|(i, _)| i));
            paint_home_dot(&lens, &proj);
            // QW5d: the crisp tooltip rides last — clamped inside the body
            // (the shared sharp-tooltip grammar).
            if let Some((idx, p)) = hover {
                viz::paint_tooltip(ui, proj.body, p, &map_2d::hover::tooltip_lines(&plan, idx));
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

/// The identity band: the `GLOBAL NET` tag (bold caps, dim ink — the
/// dashboard-tag grammar), the live count readout (primary ink) and the
/// filter caption (dim micro ink), each at its measured anchor with the
/// narrow-rect drop guards already applied by [`embedded_layout`].
fn paint_identity_band(ctx: &egui::Context, painter: &egui::Painter, layout: &EmbeddedLayout) {
    label_node(ctx, TAG);
    painter.text(
        layout.tag,
        Align2::LEFT_CENTER,
        TAG,
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    if let Some((anchor, text)) = &layout.counts {
        label_node(ctx, text);
        painter.text(
            *anchor,
            Align2::LEFT_CENTER,
            text,
            theme::exo(theme::TAG_SIZE),
            theme::PRIMARY,
        );
    }
    if let Some((anchor, text)) = &layout.filter {
        label_node(ctx, text);
        painter.text(
            *anchor,
            Align2::LEFT_CENTER,
            text,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
}

/// The dot-matrix continents: the GN4 square-pitch rhythm (the row count
/// derived from the column pitch), stripped to land dots — no graticule, no
/// labels at the compact scale.
fn paint_dot_matrix(painter: &egui::Painter, proj: &map_2d::Projection) {
    let pitch = proj.body.width() / mask::COLS as f32;
    let rows = ((proj.body.height() / pitch).round().max(1.0)) as usize;
    let dlat = (map_2d::LAT_TOP - map_2d::LAT_BOT) / rows as f32;
    for row in 0..rows {
        let lat = map_2d::LAT_TOP - (row as f32 + 0.5) * dlat;
        let mrow = (((90.0 - lat) / mask::STEP) as usize).min(mask::ROWS - 1);
        for col in 0..mask::COLS {
            if let Some(p) = proj.project(-180.0 + (col as f32 + 0.5) * mask::STEP, lat) {
                if mask::is_land(col, mrow) {
                    painter.circle_filled(p, map_2d::DOT_R, theme::INK_DIM);
                }
            }
        }
    }
}

/// The arc preview: the GN4 arc plan over the same projection — crisp/dim
/// per the active filter (dim-not-hide), marker rings without the cc labels
/// (the compact scale carries no text). QW5d: the hovered row's arc + marker
/// light up together (the full lens's highlight grammar, scaled to the
/// compact sheet).
fn paint_arc_preview(
    painter: &egui::Painter,
    proj: &map_2d::Projection,
    plan: &[map_2d::ArcPlan],
    home: Pos2,
    hot: Option<usize>,
) {
    for (i, arc) in plan.iter().enumerate() {
        let is_hot = hot == Some(i);
        let (c0, c1) = map_2d::bow_controls_fit(home, arc.at, proj.body);
        let ink = if arc.crisp || is_hot {
            theme::PRIMARY
        } else {
            theme::INK_DIM
        };
        painter.add(egui::epaint::PathShape::line(
            map_2d::bezier_points(home, c0, c1, arc.at),
            Stroke::new(if is_hot { 1.8 } else { 1.0 }, ink),
        ));
        painter.circle_stroke(
            arc.at,
            3.0,
            Stroke::new(if is_hot { 1.6 } else { 1.0 }, ink),
        );
        painter.circle_filled(arc.at, 1.2, ink);
        if is_hot {
            // The lock ring: one step outside the marker grammar.
            painter.circle_stroke(arc.at, 5.5, Stroke::new(1.0, theme::PRIMARY));
        }
    }
}

/// The home marker at the compact scale: the ringed dot only (the full
/// lens's crosshair ticks + caption belong to the 1280px sheet).
fn paint_home_dot(painter: &egui::Painter, proj: &map_2d::Projection) {
    let home = map_2d::contained(
        proj.project(map_2d::HOME_LON, map_2d::HOME_LAT)
            .unwrap_or_else(|| proj.body.center()),
        proj.body,
        map_2d::HOME_PAD,
    );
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
