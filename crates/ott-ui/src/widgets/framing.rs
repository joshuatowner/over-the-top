//! Section framing grammar (R2, C2 study `refactor/research/creative_explorations/framing`):
//! two crisp fill-free chrome layers that identify a dashboard section on the
//! 50px dot lattice — 2px drafting corner brackets pin the hero instruments
//! (`CPU`, `PING/WEB`) and a 1px top hairline with an inline `INK_SUB`
//! micro-caps tag frames the grid/ledger panels (`MEMORY`, `NETWORK`,
//! `PROCESS`, `DISK`). Zero rounded cards, zero fills: the dot lattice and
//! every non-negotiable (dial-ring contrast, scatter dotflow, stroked hexes)
//! read straight through the frame.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};

use crate::theme;

/// Bracket arm length in px (C2 grammar 01: 14px L-brackets).
pub const BRACKET_ARM: f32 = 14.0;
/// Bracket stroke width: crisp 2px (C2 grammar 01).
pub const BRACKET_WIDTH: f32 = 2.0;
/// Tag rule stroke width: crisp 1px hairline (C2 grammar 02).
pub const TAG_RULE_WIDTH: f32 = 1.0;
/// Side margin of the tag text inside the rect in px (C2: 10px).
pub const TAG_MARGIN: f32 = 10.0;
/// Rule stub kept at each rect edge in px (C2: 6px).
pub const TAG_STUB: f32 = 6.0;
/// Clear gap left between the tag texts and the rule segments in px (C2: 8px).
pub const TAG_GAP: f32 = 8.0;

/// Pure geometry: the four corner brackets of `rect`, ordered top-left,
/// top-right, bottom-left, bottom-right, each one continuous three-point
/// polyline (horizontal arm tip → rect corner → vertical arm tip) pinned
/// exactly at the rect corner (C2 grammar 01).
pub fn corner_bracket_polylines(rect: Rect) -> [[Pos2; 3]; 4] {
    let (tl, tr, bl, br) = (
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    );
    [
        [
            tl + Vec2::new(BRACKET_ARM, 0.0),
            tl,
            tl + Vec2::new(0.0, BRACKET_ARM),
        ],
        [
            tr + Vec2::new(-BRACKET_ARM, 0.0),
            tr,
            tr + Vec2::new(0.0, BRACKET_ARM),
        ],
        [
            bl + Vec2::new(BRACKET_ARM, 0.0),
            bl,
            bl + Vec2::new(0.0, -BRACKET_ARM),
        ],
        [
            br + Vec2::new(-BRACKET_ARM, 0.0),
            br,
            br + Vec2::new(0.0, -BRACKET_ARM),
        ],
    ]
}

/// Paint the crisp 2px `#B5B5B5` drafting corner brackets pinned exactly at
/// the rect corners — the hero-instrument frame (C2 grammar 01). Each bracket
/// is ONE continuous [`egui::Shape::line`] polyline (`PathShape::line`), so
/// the epaint tessellator miter-joins the 90° corner flush instead of meeting
/// two butt-capped `line_segment` strokes in a stepped notch. Zero fill: the
/// dot lattice reads through the corners untouched.
pub fn paint_corner_brackets(painter: &egui::Painter, rect: Rect) {
    let stroke = Stroke::new(BRACKET_WIDTH, theme::BRACKET);
    for polyline in corner_bracket_polylines(rect) {
        painter.add(egui::Shape::line(polyline.to_vec(), stroke));
    }
}

/// V-8: keep-mask for [`corner_bracket_polylines`], in its TL, TR, BL, BR
/// order — `false` suppresses that corner bracket.
pub type CornerMask = [bool; 4];

/// V-8: keep-mask for `rect` against the other framed rects of the layout.
/// A horizontally-adjacent framed sibling that shares (near-)full vertical
/// overlap — the portrait / ultra-wide top band, where CPU and PING/WEB sit
/// side by side — makes the two facing corner pairs collide into stray
/// double ticks across the gutter; the facing pair is suppressed so the band
/// reads as one framed zone pinned by its four outer corners. Stacked zones
/// (standard: dial over PING/WEB) never overlap vertically, so they keep all
/// four brackets.
pub fn framed_corner_mask(rect: Rect, siblings: &[Rect]) -> CornerMask {
    let mut keep = [true; 4];
    for other in siblings {
        let adjacent = other.min.x >= rect.max.x || other.max.x <= rect.min.x;
        if !adjacent {
            continue;
        }
        let right = other.min.x >= rect.max.x;
        // A facing corner pair collides into double ticks only when the
        // sibling's matching edge sits within a bracket arm of this one;
        // partially-aligned siblings keep their uncollided corners.
        if (other.min.y - rect.min.y).abs() <= BRACKET_ARM {
            keep[if right { 1 } else { 0 }] = false;
        }
        if (other.max.y - rect.max.y).abs() <= BRACKET_ARM {
            keep[if right { 3 } else { 2 }] = false;
        }
    }
    keep
}

/// [`paint_corner_brackets`] restricted to the kept corners of `mask`.
pub fn paint_corner_brackets_masked(painter: &egui::Painter, rect: Rect, mask: CornerMask) {
    let stroke = Stroke::new(BRACKET_WIDTH, theme::BRACKET);
    for (polyline, keep) in corner_bracket_polylines(rect).into_iter().zip(mask) {
        if keep {
            painter.add(egui::Shape::line(polyline.to_vec(), stroke));
        }
    }
}

/// Pure layout of the top hairline tag for `rect`, given the measured text
/// widths: the pixel-snapped hairline y, both text anchors and the rule
/// segments (a stub at each edge plus a middle span, dropped when the rect is
/// too narrow to keep the clear text gaps).
///
/// M3 non-overlap guard: the inner width (`rect.width() − 2·TAG_MARGIN`) is
/// the room both texts share. When `title_w + TAG_GAP + stat_w` exceeds it the
/// stat **drops cleanly** ([`TagRule::stat_visible`] is `false` — the painter
/// must not paint it), and the title owns the full inner width, ellipsizing
/// via [`TagRule::title_max_w`] only when it alone cannot fit. Title/stat
/// collisions like `512 PROCPROCESS` are therefore structurally impossible.
#[derive(Debug, Clone, PartialEq)]
pub struct TagRule {
    /// Hairline y (pixel-snapped so the 1px rule stays crisp).
    pub rule_y: f32,
    /// `LEFT_CENTER` anchor of the micro-caps title.
    pub title: Pos2,
    /// `RIGHT_CENTER` anchor of the live stat (unused when
    /// [`Self::stat_visible`] is `false`).
    pub stat: Pos2,
    /// Width the title may occupy before ellipsizing: the stat-fitted share
    /// when the stat paints, else the full inner width. The painted title is
    /// ellipsized to this width when `title_w` exceeds it.
    pub title_max_w: f32,
    /// Whether the stat fits beside the title with the clear [`TAG_GAP`];
    /// `false` on rects too narrow for both texts (the stat drops cleanly).
    pub stat_visible: bool,
    /// Rule segments as `(x0, x1)` spans, left to right.
    pub segments: Vec<(f32, f32)>,
}

/// Core layout math shared by [`tag_rule_layout`] and the explicit-rule-y
/// variant [`tag_rule_layout_at`]: the hairline at a pixel-snapped `rule_y`,
/// both text anchors on it, and the edge stubs plus the middle span knocked
/// clear of the painted texts (M3 guard included).
pub fn tag_rule_layout_at(rule_y: f32, x0: f32, x1: f32, title_w: f32, stat_w: f32) -> TagRule {
    let title = Pos2::new(x0 + TAG_MARGIN, rule_y);
    let stat = Pos2::new(x1 - TAG_MARGIN, rule_y);
    // M3: strict non-overlap guard — the stat only paints when title + clear
    // gap + stat fit the inner width; otherwise it drops and the title gets
    // the full inner width (ellipsizing only if it alone cannot fit).
    let inner_w = (x1 - x0 - 2.0 * TAG_MARGIN).max(0.0);
    let stat_visible = stat_w > 0.0 && title_w + TAG_GAP + stat_w <= inner_w;
    let title_max_w = if stat_visible {
        inner_w - TAG_GAP - stat_w
    } else {
        inner_w
    };
    let mut segments = vec![(x0, (x0 + TAG_STUB).min(x1)), ((x1 - TAG_STUB).max(x0), x1)];
    // Middle span knocked clear of the painted title (ellipsized width) and
    // the stat; with the stat dropped it runs to the right stub instead.
    let mid0 = title.x + title_w.min(title_max_w) + TAG_GAP;
    let mid1 = if stat_visible {
        stat.x - stat_w - TAG_GAP
    } else {
        segments[1].0
    };
    if mid1 > mid0 && mid0 >= segments[0].1 && mid1 <= segments[1].0 {
        segments.insert(1, (mid0, mid1));
    }
    TagRule {
        rule_y,
        title,
        stat,
        title_max_w,
        stat_visible,
        segments,
    }
}

/// Layout math of [`paint_top_tag_rule`] (pure, unit-tested): the rect-top
/// variant of [`tag_rule_layout_at`] — the hairline snaps to `rect.min.y`.
pub fn tag_rule_layout(rect: Rect, title_w: f32, stat_w: f32) -> TagRule {
    tag_rule_layout_at(
        rect.min.y.round() + 0.5,
        rect.min.x,
        rect.max.x,
        title_w,
        stat_w,
    )
}

/// Paint the C2 grammar 02 section tag with the hairline at an explicit
/// pixel-snapped `rule_y` spanning `x0..=x1`: a crisp 1px `#4D4D4D` hairline
/// with the `INK_SUB` micro-caps `title` left and the live `stat` right
/// knocked into it (`── MEMORY ──── 9.01 / 16.0 GiB ──`). Both strings
/// register as `accesskit::Role::Label` nodes (painter text never reaches the
/// widget tree on its own); an empty or non-fitting `stat` paints the title
/// alone (M3: an ellipsized title when it alone cannot fit). This is the
/// grammar [`paint_top_tag_rule`] uses at a rect top — sub-headers that ride
/// mid-widget (the memory `SWAP` tier) call this directly so every tag rule
/// in the app shares one cut-out rule language.
#[allow(clippy::too_many_arguments)]
pub fn paint_tag_rule_at(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rule_y: f32,
    x0: f32,
    x1: f32,
    title: &str,
    stat: &str,
) {
    ctx.accesskit_node_builder(egui::Id::unique(("framing_tag", title)), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(title);
    });
    let title_font = theme::exo_bold(theme::TAG_SIZE);
    let stat_font = theme::exo(theme::TAG_SIZE);
    let title_w = crate::widgets::processes::measure(ctx, title_font.clone(), title);
    let stat_w = crate::widgets::processes::measure(ctx, stat_font.clone(), stat);
    let geo = tag_rule_layout_at(rule_y, x0, x1, title_w, stat_w);
    let rule = Stroke::new(TAG_RULE_WIDTH, theme::GUIDE_PRIMARY);
    for (x0, x1) in &geo.segments {
        painter.hline(*x0..=*x1, geo.rule_y, rule);
    }
    // M3: the stat paints (and reaches the semantic tree) only when the
    // non-overlap guard keeps it beside the title; a narrow rect drops it
    // cleanly instead of colliding (`512 PROCPROCESS` / `MEMORY 9.01/16.0`).
    if geo.stat_visible {
        ctx.accesskit_node_builder(egui::Id::unique(("framing_tag", stat)), |node| {
            node.set_role(egui::accesskit::Role::Label);
            node.set_label(stat);
        });
        painter.text(
            geo.stat,
            Align2::RIGHT_CENTER,
            stat,
            stat_font,
            theme::INK_SUB,
        );
    }
    // The title ellipsizes into its fitted width when it alone cannot fit;
    // a rect with zero inner width paints no text at all.
    if geo.title_max_w > 0.0 {
        let title_shown = if title_w > geo.title_max_w {
            crate::widgets::processes::truncate(ctx, &title_font, title, geo.title_max_w)
        } else {
            title.to_owned()
        };
        painter.text(
            geo.title,
            Align2::LEFT_CENTER,
            title_shown,
            title_font,
            theme::INK_SUB,
        );
    }
}

/// QW8a-H1: half-height of the tag-rule text band around the rule — the
/// micro-caps glyphs ride the rule (C2 grammar), so this is the vertical
/// footprint a floating chrome keep-out must avoid.
pub const TAG_TEXT_HALF: f32 = 7.0;

/// T4: the title-bar → content-top rhythm — the distance (px) from the tag
/// rule's pixel-snapped y down to the top of a panel's first content row.
/// One constant every tagged panel honors so the title bars breathe with the
/// same air: the MEMORY grid and SWAP band reserve it (their §4.2 content
/// inset absorbs the first 12px), the GPU rail, the DISK chart/list composite
/// and the GLOBAL NET lens frame all start on [`content_top`].
pub const TITLE_CONTENT_GAP: f32 = 16.0;

/// T4: the content-top y of a panel rect carrying the top tag rule:
/// [`TITLE_CONTENT_GAP`] below the pixel-snapped rule y (the same snap
/// [`tag_rule_layout`] uses), so every panel's first content row clears its
/// title bar by the shared gap.
pub fn content_top(rect: Rect) -> f32 {
    rect.min.y.round() + TITLE_CONTENT_GAP
}

/// QW8a-H1: the right-edge limit of a tag rule that must dodge a floating
/// chrome keep-out — the OFF-state alerts reopen chip owns the top-right
/// corner while the bar is OFF and the lattice reflows up to y=0 (the
/// zero-gap identity keeps the reservation at 0), so a top-row panel's
/// right-aligned stat would print straight under the chip. The limit clamps
/// the rule's span left of the keep-out with the clear [`TAG_GAP`]; the
/// identity `rect.max.x` when the keep-out is absent, vertically clear of
/// the tag band, or left of this rect (the M3 guard then drops the stat
/// honestly on the starved span).
pub fn tag_rule_right_limit(rect: Rect, keepout: Option<Rect>) -> f32 {
    let Some(k) = keepout else {
        return rect.max.x;
    };
    let band = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y - TAG_TEXT_HALF),
        Pos2::new(rect.max.x, rect.min.y + TAG_TEXT_HALF),
    );
    if !band.intersects(k) || rect.max.x <= k.min.x {
        return rect.max.x;
    }
    (k.min.x - TAG_GAP).max(rect.min.x)
}

/// Paint the C2 grammar 02 section tag at the top of `rect` — the rect-top
/// shorthand for [`paint_tag_rule_at`].
pub fn paint_top_tag_rule(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    title: &str,
    stat: &str,
) {
    paint_top_tag_rule_with_keepout(ctx, painter, rect, title, stat, None);
}

/// [`paint_top_tag_rule`] with a floating-chrome keep-out (QW8a-H1): the
/// rule's right edge clamps left of `keepout` via [`tag_rule_right_limit`],
/// so the stat never prints under a corner chip; `None` is the unchanged
/// shorthand.
#[allow(clippy::too_many_arguments)]
pub fn paint_top_tag_rule_with_keepout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    title: &str,
    stat: &str,
    keepout: Option<Rect>,
) {
    let x1 = tag_rule_right_limit(rect, keepout);
    paint_tag_rule_at(
        ctx,
        painter,
        rect.min.y.round() + 0.5,
        rect.min.x,
        x1,
        title,
        stat,
    );
}

#[cfg(test)]
#[path = "framing/tests.rs"]
mod tests;
