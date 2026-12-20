//! Ping & Web hexagon status badges — port of v1 `NetworkStatusWidget`
//! (`src/ts/ui/network/index.tsx`) + `common/hexagonStatus.tsx` +
//! `svg/hexagon.tsx`: two borderless columns split by a 1px `#4D4D4D` rule,
//! each with a bold 20px title, 15px target subtitle, and a pointy-top
//! hexagon ring (outer 100px, white or `#c40606` on error, fading out 5s
//! after each update via T20 `FadeOut`), a 0.7× background-filled inner
//! hexagon, and a 20px centered latency/status/`ERR` label.

use eframe::egui::accesskit;
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use ott_core::{PingResult, WebResult};

use crate::{anim::FadeOut, theme, widgets::network};

/// v1's fixed probe targets (the `network/index.tsx` widget subtitles).
pub const PING_TARGET: &str = "8.8.8.8";
pub const WEB_TARGET: &str = "google.com";
/// v1 `config/default.ts` network timing: ping every 2.5s, web every 10s.
pub const PING_INTERVAL_MS: u64 = 2_500;
pub const WEB_INTERVAL_MS: u64 = 10_000;
/// v1 `hexagonStatus.tsx` starts the fade `interval / 10` after an update.
pub const FADE_DELAY_MS: u64 = PING_INTERVAL_MS / 10;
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
/// fade outer-ring clock (T20 `FadeOut`: reset on update, the 5s fade starts
/// [`FADE_DELAY_MS`] later).
#[derive(Debug, Clone, Default)]
pub struct BadgeState {
    value: String,
    error: bool,
    fade: FadeOut,
    /// Scheduled fade start (v1 delays it); `None` once started or unscheduled.
    fade_due_ms: Option<u64>,
}

impl BadgeState {
    /// Record one probe outcome (v1 `updateUsage`: value + error swap in,
    /// the fade class clears, a delayed fade is scheduled).
    pub fn push(&mut self, value: String, error: bool, now_ms: u64) {
        self.value = value;
        self.error = error;
        self.fade.reset();
        self.fade_due_ms = Some(now_ms + FADE_DELAY_MS);
    }

    /// Outer-ring opacity at `now_ms`, arming the delayed fade start when
    /// due (fully visible through the delay, then a 5s fade to 0).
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

/// Both badges' state, advanced by the app as probe results arrive.
#[derive(Debug, Clone, Default)]
pub struct NetStatusState {
    ping: BadgeState,
    web: BadgeState,
}

impl NetStatusState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one ping outcome at `now_ms`.
    pub fn push_ping(&mut self, result: &PingResult, now_ms: u64) {
        let (value, error) = ping_display(result);
        self.ping.push(value, error, now_ms);
    }

    /// Record one web outcome at `now_ms`.
    pub fn push_web(&mut self, result: &WebResult, now_ms: u64) {
        let (value, error) = web_display(result);
        self.web.push(value, error, now_ms);
    }

    /// Ping badge state (test seam).
    pub fn ping(&self) -> &BadgeState {
        &self.ping
    }

    /// Web badge state (test seam).
    pub fn web(&self) -> &BadgeState {
        &self.web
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

    #[test]
    fn ring_fades_five_seconds_after_the_delay_and_resets_on_push() {
        let mut badge = BadgeState::default();
        // Unpushed: fully visible, no fade scheduled.
        assert_eq!(badge.ring_alpha(0), 1.0);

        badge.push("12".into(), false, 1_000);
        // Holds 1.0 through the v1 delay window (250ms)…
        assert_eq!(badge.ring_alpha(1_000), 1.0);
        assert_eq!(badge.ring_alpha(1_000 + FADE_DELAY_MS - 1), 1.0);
        // …then fades linearly to exactly 0 over the 5s T20 window.
        let start = 1_000 + FADE_DELAY_MS;
        assert!((badge.ring_alpha(start + 2_500) - 0.5).abs() < 1e-3);
        assert_eq!(badge.ring_alpha(start + 5_000), 0.0);
        // A new outcome resets to fully visible (v1 clears `fading`).
        badge.push("13".into(), false, 7_000);
        assert_eq!(badge.ring_alpha(7_000), 1.0);
        assert!(!badge.error());
    }
}
