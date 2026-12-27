//! Ping & Web hexagon status badges — port of v1 `NetworkStatusWidget`
//! (`src/ts/ui/network/index.tsx`) + `common/hexagonStatus.tsx` +
//! `svg/hexagon.tsx`: two borderless columns split by a 1px `#4D4D4D` rule,
//! each with a 20px `INK_SUB` title, 15px `INK_SUB` target subtitle, and a
//! pointy-top hexagon whose fade is tied to the badge's **own** refresh
//! interval (v1 `hexagonStatus.tsx`: the fade starts `interval / 10` after
//! an update and runs to 0 exactly when the next refresh is due). R1 refresh:
//! the v1 solid-filled ring becomes a crisp 2.5px **stroked** hexagon
//! (`#c40606` on error, `#FFFFFF` otherwise — the dot lattice stays visible
//! through the badge), around a 20px centered `#FFFFFF` latency/status/`ERR`
//! label. UN1: the honest `Unavailable` state (the probe could not run at
//! all) paints a dim `—` (`#9A9A9A` ring + label) — never a fabricated
//! latency.

use eframe::egui::accesskit;
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::{PingResult, WebResult};

use crate::{anim::FadeOut, theme, widgets::network};

use crate::anim::FADE_REPAINT_MS;

/// v1's fixed badge subtitles — hardcoded display strings in
/// `network/index.tsx`'s JSX. The **probe targets** are config fields
/// (`ping_target` / `web_target`, O3); these stay the v1 display labels.
pub const PING_TARGET: &str = "8.8.8.8";
pub const WEB_TARGET: &str = "google.com";
/// v1 `hexagonStatus.tsx` starts the fade `interval / 10` after an update;
/// F5 runs the fade over the remaining `interval · 9/10` so the ring reaches
/// 0 exactly when the next refresh of **this** badge is expected.
const FADE_DELAY_DIV: u64 = 10;
/// v1's hexagon SVG box is 100×100, so the outer hexagon radius is 50.
pub const HEX_RADIUS: f32 = 50.0;
/// R1: the crisp stroked-hexagon ring width in px (replaces v1's solid fill).
pub const HEX_STROKE_WIDTH: f32 = 2.5;
/// v1 `.network-hex-title`: 20px bold title — Q3 scale hero step.
const TITLE_SIZE: f32 = theme::HERO_SIZE;
/// v1 `.network-hex-subtitle`: 15px regular target line — Q3 scale value step.
const SUBTITLE_SIZE: f32 = theme::VALUE_SIZE;
/// v1 `.network-hexagon-label`: 20px centered value label — Q3 scale hero step.
const LABEL_SIZE: f32 = theme::HERO_SIZE;
/// v1 `.network-ping > .widget-title { padding-top: 15px }`.
const TITLE_TOP_PAD: f32 = 15.0;
/// Breathing room between the title block and the hexagon area.
const HEX_GAP: f32 = 8.0;

/// The six vertices of a pointy-top hexagon (v1 `hexagon.tsx`: vertices at
/// `2π/6·i − π/2`, first point straight up).
pub fn hex_points(center: Pos2, radius: f32) -> [Pos2; 6] {
    let mut points = [Pos2::ZERO; 6];
    for (i, point) in points.iter_mut().enumerate() {
        let angle = std::f32::consts::TAU / 6.0 * i as f32 - std::f32::consts::FRAC_PI_2;
        *point = Pos2::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        );
    }
    points
}

/// The class of a badge's latest outcome (UN1 honesty grammar): a measured
/// reply, a measured failure, or the capability-**Unavailable** state —
/// the probe could not run at all (closed `ping_group_range`, no
/// CAP_NET_RAW), so **no measurement exists**. Unavailable paints a dim
/// `—`: never a fabricated latency, never the red measured-error ring, and
/// the Alerts bar reads it as dormant (never a false up/down).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeOutcome {
    /// No probe result recorded yet.
    #[default]
    Pending,
    /// A measured, healthy outcome (reply latency / HTTP 200).
    Ok,
    /// A measured failure (unreachable target, non-200, transport error).
    Err,
    /// The probe could not run — no measurement exists (UN1).
    Unavailable,
}

/// Ping outcome → (label, outcome class), v1 `ping/index.tsx`: integer ms
/// on a reply, `ERR` on a measured failure, and — UN1 — a dim `—` when the
/// probe could not run at all (never a fabricated latency).
pub fn ping_display(result: &PingResult) -> (String, BadgeOutcome) {
    match result {
        PingResult::Ok { latency_ms } if *latency_ms >= 0.0 => {
            (format!("{latency_ms:.0}"), BadgeOutcome::Ok)
        }
        PingResult::Ok { .. } | PingResult::Err(_) => ("ERR".to_string(), BadgeOutcome::Err),
        PingResult::Unavailable { .. } => ("—".to_string(), BadgeOutcome::Unavailable),
    }
}

/// Web outcome → (label, outcome class), v1 `request/index.tsx`: the latency
/// only counts when the status is 200; otherwise show the status code (or
/// `ERR`), flagged as a measured failure.
pub fn web_display(result: &WebResult) -> (String, BadgeOutcome) {
    match result {
        WebResult::Ok { latency_ms, status } if *status == 200 && *latency_ms >= 0.0 => {
            (format!("{latency_ms:.0}"), BadgeOutcome::Ok)
        }
        WebResult::Ok { status, .. } => (status.to_string(), BadgeOutcome::Err),
        WebResult::Err(_) => ("ERR".to_string(), BadgeOutcome::Err),
    }
}

/// One badge's state: latest label + outcome class, plus the v1
/// update-then-fade outer-ring clock — reset on update, the fade starts
/// `interval / 10` later (v1 `hexagonStatus.tsx` `setTimeout`) and runs for
/// the remaining `9·interval/10`, hitting 0 exactly when the next refresh
/// is due.
#[derive(Debug, Clone, Default)]
pub struct BadgeState {
    value: String,
    outcome: BadgeOutcome,
    /// SA3: the probe's own round-trip measurement (ms) the latest push
    /// carries — only a measured `Ok` outcome has one; the alerts latency
    /// metric reads this, never the display string.
    latency_ms: Option<f64>,
    fade: FadeOut,
    /// Scheduled fade start (v1 delays it); `None` once started or unscheduled.
    fade_due_ms: Option<u64>,
}

impl BadgeState {
    /// Record one probe outcome at `now_ms` (v1 `updateUsage`: value +
    /// outcome swap in, the fade class clears, a delayed fade is scheduled).
    /// The fade window is tied to this badge's own `interval_ms` (F5).
    /// `latency_ms` is the measurement the push carries (`None` for every
    /// outcome without one — SA3).
    // Five data parameters (value/outcome/measurement + the fade clock) —
    // one logical push, bundled the honest way (workspace arg lint).
    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        value: String,
        outcome: BadgeOutcome,
        latency_ms: Option<f64>,
        now_ms: u64,
        interval_ms: u64,
    ) {
        self.value = value;
        self.outcome = outcome;
        self.latency_ms = latency_ms;
        let delay_ms = interval_ms / FADE_DELAY_DIV;
        self.fade = FadeOut::with_duration(interval_ms.saturating_sub(delay_ms));
        self.fade_due_ms = Some(now_ms.saturating_add(delay_ms));
    }

    /// Outer-ring opacity at `now_ms`, arming the delayed fade start when
    /// due (fully visible through the delay, then a linear fade to 0 exactly
    /// one interval after the push).
    pub fn ring_alpha(&mut self, now_ms: u64) -> f32 {
        if self.fade_due_ms.is_some_and(|due| now_ms >= due) {
            let due = self.fade_due_ms.take().unwrap_or(now_ms);
            self.fade.start(due);
        }
        self.fade.alpha_at(now_ms)
    }

    /// Current label (empty until the first probe result arrives).
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The class of the latest outcome (UN1: [`BadgeOutcome::Unavailable`]
    /// means no measurement exists — the badge paints dim `—`, never a fake
    /// number or a red measured-error ring).
    pub fn outcome(&self) -> BadgeOutcome {
        self.outcome
    }

    /// The probe's own round-trip measurement (ms) carried by the latest
    /// push (SA3: the alerts latency metric reads this, never the display
    /// string) — `None` for every outcome without a measured latency.
    pub fn latency_ms(&self) -> Option<f64> {
        self.latency_ms
    }
}

/// Both badges' state, advanced by the app as probe results arrive. Each
/// badge's fade is tied to its own configured probe interval (O3:
/// `ping_interval_ms` / `web_interval_ms`), so the ring reaches 0 exactly
/// when the next refresh of **this** badge is expected.
#[derive(Debug, Clone)]
pub struct NetStatusState {
    ping: BadgeState,
    web: BadgeState,
    /// Ping badge fade window in ms (config `ping_interval_ms`).
    ping_interval_ms: u64,
    /// Web badge fade window in ms (config `web_interval_ms`).
    web_interval_ms: u64,
}

impl Default for NetStatusState {
    fn default() -> Self {
        Self::new()
    }
}

impl NetStatusState {
    /// Empty state at v1's default probe cadences (ping 2.5s / web 10s).
    pub fn new() -> Self {
        Self::with_intervals(
            ott_core::DEFAULT_PING_INTERVAL_MS,
            ott_core::DEFAULT_WEB_INTERVAL_MS,
        )
    }

    /// O3: state tied to the configured probe intervals — the app builds it
    /// from the loaded config so badge fades follow user-tuned cadences.
    pub fn with_intervals(ping_interval_ms: u64, web_interval_ms: u64) -> Self {
        Self {
            ping: BadgeState::default(),
            web: BadgeState::default(),
            ping_interval_ms,
            web_interval_ms,
        }
    }

    /// Record one ping outcome at `now_ms` (fade tied to the configured ping
    /// interval). SA3: the probe's own RTT rides through to the badge state
    /// — only a measured `Ok` (the same non-negative-latency honesty gate
    /// as the display) carries one.
    pub fn push_ping(&mut self, result: &PingResult, now_ms: u64) {
        let (value, outcome) = ping_display(result);
        let latency_ms = match result {
            PingResult::Ok { latency_ms } if *latency_ms >= 0.0 => Some(*latency_ms),
            _ => None,
        };
        self.ping
            .push(value, outcome, latency_ms, now_ms, self.ping_interval_ms);
    }

    /// Record one web outcome at `now_ms` (fade tied to the configured web
    /// interval). SA3: the 200-status round-trip measurement rides through
    /// the same way (any other outcome carries no latency).
    pub fn push_web(&mut self, result: &WebResult, now_ms: u64) {
        let (value, outcome) = web_display(result);
        let latency_ms = match result {
            WebResult::Ok { latency_ms, status } if *status == 200 && *latency_ms >= 0.0 => {
                Some(*latency_ms)
            }
            _ => None,
        };
        self.web
            .push(value, outcome, latency_ms, now_ms, self.web_interval_ms);
    }

    /// Ping badge state (test seam).
    pub fn ping(&self) -> &BadgeState {
        &self.ping
    }

    /// Web badge state (test seam).
    pub fn web(&self) -> &BadgeState {
        &self.web
    }

    /// F7 test seam: advance the badges' delayed-fade clocks to `now_ms` the
    /// way painting does (arming a due fade start), so repaint scheduling
    /// can be verified without a full paint pass.
    pub fn tick_fades_for_test(&mut self, now_ms: u64) {
        self.ping.ring_alpha(now_ms);
        self.web.ring_alpha(now_ms);
    }

    /// F7: the repaint delay from the badges' own fade clocks — the earliest
    /// of a scheduled fade start or an active fade end, capped at the coarse
    /// fade tier. `None` while both rings are static (no probe landed yet, or
    /// both fades finished), so the badges never burn frames on their own.
    pub fn repaint_step_ms(&self, now_ms: u64) -> Option<u64> {
        let mut next: Option<u64> = None;
        for badge in [&self.ping, &self.web] {
            if let Some(due) = badge.fade_due_ms {
                if due > now_ms {
                    next = Some(next.map_or(due, |n| n.min(due)));
                }
            }
            if badge.fade.is_active(now_ms) {
                if let Some(end) = badge.fade.ends_at_ms() {
                    next = Some(next.map_or(end, |n| n.min(end)));
                }
            }
        }
        let next = next?;
        Some(next.saturating_sub(now_ms).clamp(1, FADE_REPAINT_MS))
    }
}

/// Paint the two-badge status widget into `rect` (borderless floater, §3.3):
/// the divider rule, then each column's title block + hexagon badge.
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    state: &mut NetStatusState,
    now_ms: u64,
) {
    let content = network::content_rect(rect);
    let half = content.width() / 2.0;
    // v1 `.network-ping { border-right: 1px solid #4D4D4D }`.
    painter.vline(
        content.min.x + half,
        content.min.y..=content.max.y,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );

    let ping_col = Rect::from_min_size(content.min, Vec2::new(half, content.height()));
    let web_col = Rect::from_min_size(
        Pos2::new(content.min.x + half, content.min.y),
        Vec2::new(half, content.height()),
    );
    for (title, target) in [("PING", PING_TARGET), ("WEB", WEB_TARGET)] {
        label_node(ctx, title);
        label_node(ctx, target);
    }
    paint_column(Column {
        ctx,
        painter,
        col: ping_col,
        title: "PING",
        subtitle: PING_TARGET,
        badge: &mut state.ping,
        now_ms,
    });
    paint_column(Column {
        ctx,
        painter,
        col: web_col,
        title: "WEB",
        subtitle: WEB_TARGET,
        badge: &mut state.web,
        now_ms,
    });
}

/// Bundled inputs for painting one badge column (argument-count lint).
struct Column<'a> {
    ctx: &'a egui::Context,
    painter: &'a egui::Painter,
    col: Rect,
    title: &'a str,
    subtitle: &'a str,
    badge: &'a mut BadgeState,
    now_ms: u64,
}

/// One column: centered title + subtitle block, then the hexagon badge
/// centered in the space below (v1 `NetworkStatusWidget` flex-col layout).
fn paint_column(p: Column<'_>) {
    let cx = p.col.center().x;
    let title_y = p.col.min.y + TITLE_TOP_PAD;
    p.painter.text(
        Pos2::new(cx, title_y),
        Align2::CENTER_TOP,
        p.title,
        theme::exo_bold(TITLE_SIZE),
        theme::INK_SUB,
    );
    let subtitle_y = title_y + TITLE_SIZE + 2.0;
    p.painter.text(
        Pos2::new(cx, subtitle_y),
        Align2::CENTER_TOP,
        p.subtitle,
        theme::exo(SUBTITLE_SIZE),
        theme::INK_SUB,
    );

    let hex_top = subtitle_y + SUBTITLE_SIZE + HEX_GAP;
    let (center, radius) = badge_placement_at(p.col, hex_top);
    if radius < 4.0 {
        return; // Panel too small for a legible badge: title block only.
    }
    paint_hexagon(p.painter, center, radius, p.badge, p.now_ms);

    if !p.badge.value().is_empty() {
        label_node(p.ctx, p.badge.value());
        // UN1: the unavailable state carries no measurement — it paints
        // dim (`INK_SUB`), never the measured `PRIMARY` ink.
        let ink = if p.badge.outcome() == BadgeOutcome::Unavailable {
            theme::INK_SUB
        } else {
            theme::PRIMARY
        };
        p.painter.text(
            center,
            Align2::CENTER_CENTER,
            p.badge.value(),
            theme::exo(LABEL_SIZE),
            ink,
        );
    }
}

/// One column's hexagon badge placement: the circle centered below the title
/// block, sized to the remaining column space and capped at [`HEX_RADIUS`].
fn badge_placement_at(col: Rect, hex_top: f32) -> (Pos2, f32) {
    let radius = (col.width() / 2.0 - 2.0)
        .min((col.max.y - hex_top) / 2.0 - 2.0)
        .min(HEX_RADIUS);
    let center = Pos2::new(col.center().x, hex_top + (col.max.y - hex_top) / 2.0);
    (center, radius)
}

/// Test seam (W3 snapshot suite): the ping/web hexagon badge circles for
/// `rect` — `(center, radius)` per column, exactly the circles the painter
/// strokes (R1), so pixel probes never duplicate the private column layout.
pub fn badge_geometry(rect: Rect) -> [(Pos2, f32); 2] {
    let content = network::content_rect(rect);
    let half = content.width() / 2.0;
    let hex_top = content.min.y + TITLE_TOP_PAD + TITLE_SIZE + 2.0 + SUBTITLE_SIZE + HEX_GAP;
    let ping_col = Rect::from_min_size(content.min, Vec2::new(half, content.height()));
    let web_col = Rect::from_min_size(
        Pos2::new(content.min.x + half, content.min.y),
        Vec2::new(half, content.height()),
    );
    [
        badge_placement_at(ping_col, hex_top),
        badge_placement_at(web_col, hex_top),
    ]
}

/// The badge itself: a crisp 2.5px **stroked** pointy-top hexagon (R1 — the
/// v1 solid-filled outer ring + 0.7× background-filled inner hexagon collapse
/// into one outline; the dot lattice stays visible through the badge),
/// `#c40606` on error / `#FFFFFF` otherwise, fading with the badge's own
/// refresh-tied clock.
fn paint_hexagon(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    badge: &mut BadgeState,
    now_ms: u64,
) {
    let alpha = badge.ring_alpha(now_ms).clamp(0.0, 1.0);
    let ring = match badge.outcome() {
        BadgeOutcome::Err => theme::ERROR,
        // UN1: capability unavailable is neither a measured failure (red)
        // nor a measured reply (white) — a dim ring.
        BadgeOutcome::Unavailable => theme::INK_SUB,
        BadgeOutcome::Ok | BadgeOutcome::Pending => theme::PRIMARY,
    };
    painter.add(PathShape::closed_line(
        hex_points(center, radius).to_vec(),
        PathStroke::new(HEX_STROKE_WIDTH, ring.gamma_multiply(alpha)),
    ));
}

/// Register a painter-only string as an `accesskit::Role::Label` node.
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("net_status_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

#[cfg(test)]
mod tests;
