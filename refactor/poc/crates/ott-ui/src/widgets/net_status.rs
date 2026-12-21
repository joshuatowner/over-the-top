//! Ping & Web hexagon status badges — port of v1 `NetworkStatusWidget`
//! (`src/ts/ui/network/index.tsx`) + `common/hexagonStatus.tsx` +
//! `svg/hexagon.tsx`: two borderless columns split by a 1px `#4D4D4D` rule,
//! each with a bold 20px title, 15px target subtitle, and a pointy-top
//! hexagon ring (outer 100px, white or `#c40606` on error) whose fade is
//! tied to the badge's **own** refresh interval (v1 `hexagonStatus.tsx`:
//! the fade starts `interval / 10` after an update and runs to 0 exactly
//! when the next refresh is due), a 0.7× background-filled inner hexagon,
//! and a 20px centered latency/status/`ERR` label.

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
/// v1's inner hexagon is `height * .7` of the outer one.
pub const INNER_FRACTION: f32 = 0.7;
/// v1 `.network-hex-title`: 20px bold title.
const TITLE_SIZE: f32 = 20.0;
/// v1 `.network-hex-subtitle`: 15px regular target line.
const SUBTITLE_SIZE: f32 = 15.0;
/// v1 `.network-hexagon-label`: 20px centered value label.
const LABEL_SIZE: f32 = 20.0;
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

/// Ping outcome → (label, error), v1 `ping/index.tsx`: integer ms on a
/// reply, `ERR` (flagged) otherwise.
pub fn ping_display(result: &PingResult) -> (String, bool) {
    match result {
        PingResult::Ok { latency_ms } if *latency_ms >= 0.0 => (format!("{latency_ms:.0}"), false),
        _ => ("ERR".to_string(), true),
    }
}

/// Web outcome → (label, error), v1 `request/index.tsx`: the latency only
/// counts when the status is 200; otherwise show the status code (or `ERR`),
/// flagged as an error.
pub fn web_display(result: &WebResult) -> (String, bool) {
    match result {
        WebResult::Ok { latency_ms, status } if *status == 200 && *latency_ms >= 0.0 => {
            (format!("{latency_ms:.0}"), false)
        }
        WebResult::Ok { status, .. } => (status.to_string(), true),
        WebResult::Err(_) => ("ERR".to_string(), true),
    }
}

/// One badge's state: latest label + error flag, plus the v1 update-then-
/// fade outer-ring clock — reset on update, the fade starts `interval / 10`
/// later (v1 `hexagonStatus.tsx` `setTimeout`) and runs for the remaining
/// `9·interval/10`, hitting 0 exactly when the next refresh is due.
#[derive(Debug, Clone, Default)]
pub struct BadgeState {
    value: String,
    error: bool,
    fade: FadeOut,
    /// Scheduled fade start (v1 delays it); `None` once started or unscheduled.
    fade_due_ms: Option<u64>,
}

impl BadgeState {
    /// Record one probe outcome at `now_ms` (v1 `updateUsage`: value + error
    /// swap in, the fade class clears, a delayed fade is scheduled). The fade
    /// window is tied to this badge's own `interval_ms` (F5).
    pub fn push(&mut self, value: String, error: bool, now_ms: u64, interval_ms: u64) {
        self.value = value;
        self.error = error;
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

    /// Whether the latest outcome is an error state.
    pub fn error(&self) -> bool {
        self.error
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
    /// interval).
    pub fn push_ping(&mut self, result: &PingResult, now_ms: u64) {
        let (value, error) = ping_display(result);
        self.ping.push(value, error, now_ms, self.ping_interval_ms);
    }

    /// Record one web outcome at `now_ms` (fade tied to the configured web
    /// interval).
    pub fn push_web(&mut self, result: &WebResult, now_ms: u64) {
        let (value, error) = web_display(result);
        self.web.push(value, error, now_ms, self.web_interval_ms);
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
        theme::PRIMARY,
    );
    let subtitle_y = title_y + TITLE_SIZE + 2.0;
    p.painter.text(
        Pos2::new(cx, subtitle_y),
        Align2::CENTER_TOP,
        p.subtitle,
        theme::exo(SUBTITLE_SIZE),
        theme::PRIMARY,
    );

    let hex_top = subtitle_y + SUBTITLE_SIZE + HEX_GAP;
    let radius = (p.col.width() / 2.0 - 2.0)
        .min((p.col.max.y - hex_top) / 2.0 - 2.0)
        .min(HEX_RADIUS);
    if radius < 4.0 {
        return; // Panel too small for a legible badge: title block only.
    }
    let center = Pos2::new(cx, hex_top + (p.col.max.y - hex_top) / 2.0);
    paint_hexagon(p.painter, center, radius, p.badge, p.now_ms);

    if !p.badge.value().is_empty() {
        label_node(p.ctx, p.badge.value());
        p.painter.text(
            center,
            Align2::CENTER_CENTER,
            p.badge.value(),
            theme::exo(LABEL_SIZE),
            theme::PRIMARY,
        );
    }
}

/// The badge itself (v1 `hexagonStatus.tsx` draw order): outer ring (fading
/// white/error hexagon), then the 0.7× background-filled inner hexagon.
fn paint_hexagon(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    badge: &mut BadgeState,
    now_ms: u64,
) {
    let alpha = badge.ring_alpha(now_ms).clamp(0.0, 1.0);
    let ring = if badge.error() {
        theme::ERROR
    } else {
        theme::PRIMARY
    };
    painter.add(PathShape::convex_polygon(
        hex_points(center, radius).to_vec(),
        ring.gamma_multiply(alpha),
        PathStroke::NONE,
    ));
    painter.add(PathShape::convex_polygon(
        hex_points(center, radius * INNER_FRACTION).to_vec(),
        theme::BG,
        PathStroke::NONE,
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
mod tests {
    use super::*;

    #[test]
    fn hexagon_is_pointy_top_with_vertices_on_the_radius() {
        let center = Pos2::new(100.0, 100.0);
        let points = hex_points(center, 50.0);
        // First vertex straight up (v1 angle `−π/2`).
        assert!((points[0].x - center.x).abs() < 1e-3);
        assert!((points[0].y - (center.y - 50.0)).abs() < 1e-3);
        for p in &points {
            let dx = p.x - center.x;
            let dy = p.y - center.y;
            assert!(((dx * dx + dy * dy).sqrt() - 50.0).abs() < 1e-3);
        }
        // Pointy-top hexagons are √3·r wide across the flats; the inner
        // ring is 0.7× the outer radius (v1 `height * .7`).
        let min_x = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let max_x = points.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!((max_x - min_x - 50.0 * 3.0f32.sqrt()).abs() < 1e-2);
        assert!((50.0 * INNER_FRACTION - 35.0).abs() < 1e-6);
    }

    #[test]
    fn ping_and_web_display_mappings_match_v1() {
        assert_eq!(
            ping_display(&PingResult::Ok { latency_ms: 12.4 }),
            ("12".to_string(), false)
        );
        assert_eq!(
            ping_display(&PingResult::Ok { latency_ms: -1.0 }),
            ("ERR".to_string(), true)
        );
        assert_eq!(
            ping_display(&PingResult::Err("down".into())),
            ("ERR".to_string(), true)
        );

        assert_eq!(
            web_display(&WebResult::Ok {
                latency_ms: 48.2,
                status: 200
            }),
            ("48".to_string(), false)
        );
        assert_eq!(
            web_display(&WebResult::Ok {
                latency_ms: 30.0,
                status: 599
            }),
            ("599".to_string(), true)
        );
        assert_eq!(
            web_display(&WebResult::Err("dns".into())),
            ("ERR".to_string(), true)
        );
    }

    /// Assert the F5 fade shape for one badge at its own interval: bright at
    /// `t=0`, `5/9` at `t=0.5·i`, `1/9` at `t=0.9·i`, exactly 0 at `t=1.0·i`
    /// (the next refresh), held at 0, and reset bright by a new sample.
    fn assert_interval_tied_fade(badge: &mut BadgeState, interval: u64) {
        // Unpushed: fully visible, no fade scheduled.
        assert_eq!(badge.ring_alpha(0), 1.0);

        badge.push("12".into(), false, 1_000, interval);
        // t=0: bright on arrival; holds 1.0 through the v1 delay (i/10).
        assert_eq!(badge.ring_alpha(1_000), 1.0);
        assert_eq!(badge.ring_alpha(1_000 + interval / FADE_DELAY_DIV - 1), 1.0);
        // t=0.5·i: 4/9 through the 0.9·i fade window → alpha 5/9, legible.
        assert!((badge.ring_alpha(1_000 + interval / 2) - 5.0 / 9.0).abs() < 1e-3);
        // t=0.9·i: nearly transparent.
        assert!((badge.ring_alpha(1_000 + interval * 9 / 10) - 1.0 / 9.0).abs() < 1e-3);
        // t=1.0·i: exactly 0 — the next refresh of this badge is expected.
        assert_eq!(badge.ring_alpha(1_000 + interval), 0.0);
        // Held at 0 until a new outcome resets it (v1 clears `fading`).
        assert_eq!(badge.ring_alpha(1_000 + 2 * interval), 0.0);
        badge.push("13".into(), false, 1_000 + interval, interval);
        assert_eq!(
            badge.ring_alpha(1_000 + interval),
            1.0,
            "reset on new sample"
        );
        assert!(!badge.error());
    }

    #[test]
    fn ping_badge_fade_is_tied_to_its_own_refresh_interval() {
        assert_interval_tied_fade(
            &mut BadgeState::default(),
            ott_core::DEFAULT_PING_INTERVAL_MS,
        );
    }

    #[test]
    fn web_badge_fade_is_tied_to_its_own_refresh_interval() {
        assert_interval_tied_fade(
            &mut BadgeState::default(),
            ott_core::DEFAULT_WEB_INTERVAL_MS,
        );
    }

    /// F5 wiring: `push_ping`/`push_web` tie each badge to ITS OWN interval —
    /// one ping interval in, the ping ring is already 0 while the 10s web
    /// ring is still bright (the old fixed-5s fade darkened both alike).
    /// O3: the intervals come from the config (defaults here: 2.5s / 10s).
    #[test]
    fn state_ties_each_badge_to_its_own_interval() {
        let ping_interval = ott_core::DEFAULT_PING_INTERVAL_MS;
        let web_interval = ott_core::DEFAULT_WEB_INTERVAL_MS;
        let mut state = NetStatusState::new();
        state.push_ping(&PingResult::Ok { latency_ms: 12.0 }, 0);
        state.push_web(
            &WebResult::Ok {
                latency_ms: 48.0,
                status: 200,
            },
            0,
        );
        // One ping interval in: ping ring exactly 0, web ring still legible.
        assert_eq!(state.ping.ring_alpha(ping_interval), 0.0);
        assert!(state.web.ring_alpha(ping_interval) > 0.5);
        // One web interval in: both exactly 0.
        assert_eq!(state.web.ring_alpha(web_interval), 0.0);
    }

    /// O3: `with_intervals` wires user-tuned cadences — a 5s ping interval
    /// fades the ping ring over 5s while the web ring keeps the default.
    #[test]
    fn with_intervals_follows_configured_cadences() {
        let mut state = NetStatusState::with_intervals(5_000, ott_core::DEFAULT_WEB_INTERVAL_MS);
        state.push_ping(&PingResult::Ok { latency_ms: 12.0 }, 0);
        assert_eq!(state.ping.ring_alpha(5_000), 0.0);
        // The default-constructed state keeps v1's 2.5s ping cadence.
        let mut fresh = NetStatusState::new();
        fresh.push_ping(&PingResult::Ok { latency_ms: 12.0 }, 0);
        assert_eq!(
            fresh.ping.ring_alpha(ott_core::DEFAULT_PING_INTERVAL_MS),
            0.0
        );
    }
}
