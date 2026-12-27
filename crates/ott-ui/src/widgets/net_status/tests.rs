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
    // Pointy-top hexagons are √3·r wide across the flats.
    let min_x = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let max_x = points.iter().map(|p| p.x).fold(f32::MIN, f32::max);
    assert!((max_x - min_x - 50.0 * 3.0f32.sqrt()).abs() < 1e-2);
    // R1: the ring is a crisp 2.5px stroke (no solid fill / inner cutout).
    assert!((HEX_STROKE_WIDTH - 2.5).abs() < 1e-6);
}

#[test]
fn ping_and_web_display_mappings_match_v1() {
    assert_eq!(
        ping_display(&PingResult::Ok { latency_ms: 12.4 }),
        ("12".to_string(), BadgeOutcome::Ok)
    );
    assert_eq!(
        ping_display(&PingResult::Ok { latency_ms: -1.0 }),
        ("ERR".to_string(), BadgeOutcome::Err)
    );
    assert_eq!(
        ping_display(&PingResult::Err("down".into())),
        ("ERR".to_string(), BadgeOutcome::Err)
    );
    // UN1: the capability-unavailable state renders the dim `—`, never a
    // fabricated latency and never the measured-error flag.
    assert_eq!(
        ping_display(&PingResult::Unavailable {
            reason: "permission denied".into()
        }),
        ("—".to_string(), BadgeOutcome::Unavailable)
    );

    assert_eq!(
        web_display(&WebResult::Ok {
            latency_ms: 48.2,
            status: 200
        }),
        ("48".to_string(), BadgeOutcome::Ok)
    );
    assert_eq!(
        web_display(&WebResult::Ok {
            latency_ms: 30.0,
            status: 599
        }),
        ("599".to_string(), BadgeOutcome::Err)
    );
    assert_eq!(
        web_display(&WebResult::Err("dns".into())),
        ("ERR".to_string(), BadgeOutcome::Err)
    );
}

/// SA3: the badge carries the probe's own round-trip measurement — a
/// measured `Ok` latency rides through; a negative latency (displayed
/// `ERR`), a measured failure, and the capability-unavailable state all
/// clear it (UN1: never a fabricated number). The web badge carries its
/// 200-status measurement the same way.
#[test]
fn badge_carries_only_measured_latency() {
    let mut state = NetStatusState::new();
    assert_eq!(state.ping().latency_ms(), None, "unpushed badge");
    state.push_ping(&PingResult::Ok { latency_ms: 12.4 }, 0);
    assert_eq!(state.ping().latency_ms(), Some(12.4));
    state.push_ping(&PingResult::Ok { latency_ms: -1.0 }, 1);
    assert_eq!(
        state.ping().latency_ms(),
        None,
        "the ERR display carries no latency"
    );
    state.push_ping(&PingResult::Err("down".into()), 2);
    assert_eq!(state.ping().latency_ms(), None);
    state.push_ping(
        &PingResult::Unavailable {
            reason: "permission denied".into(),
        },
        3,
    );
    assert_eq!(state.ping().latency_ms(), None);
    state.push_web(
        &WebResult::Ok {
            latency_ms: 48.2,
            status: 200,
        },
        4,
    );
    assert_eq!(state.web().latency_ms(), Some(48.2));
    state.push_web(
        &WebResult::Ok {
            latency_ms: 30.0,
            status: 599,
        },
        5,
    );
    assert_eq!(state.web().latency_ms(), None);
}

/// UN1: an unavailable ping result lands in the badge state as the dim `—`
/// outcome — no measurement, no error flag, and the badge keeps ticking its
/// refresh clock like any other push.
#[test]
fn push_ping_unavailable_records_dim_dash_outcome() {
    let mut state = NetStatusState::new();
    state.push_ping(
        &PingResult::Unavailable {
            reason: "permission denied".into(),
        },
        0,
    );
    assert_eq!(state.ping().value(), "—");
    assert_eq!(state.ping().outcome(), BadgeOutcome::Unavailable);
    // The refresh clock still advances (the probe re-fires every interval).
    assert_eq!(
        state.ping.ring_alpha(ott_core::DEFAULT_PING_INTERVAL_MS),
        0.0
    );
}

/// Assert the F5 fade shape for one badge at its own interval: bright at
/// `t=0`, `5/9` at `t=0.5·i`, `1/9` at `t=0.9·i`, exactly 0 at `t=1.0·i`
/// (the next refresh), held at 0, and reset bright by a new sample.
fn assert_interval_tied_fade(badge: &mut BadgeState, interval: u64) {
    // Unpushed: fully visible, no fade scheduled.
    assert_eq!(badge.ring_alpha(0), 1.0);

    badge.push("12".into(), BadgeOutcome::Ok, None, 1_000, interval);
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
    badge.push(
        "13".into(),
        BadgeOutcome::Ok,
        None,
        1_000 + interval,
        interval,
    );
    assert_eq!(
        badge.ring_alpha(1_000 + interval),
        1.0,
        "reset on new sample"
    );
    assert_eq!(badge.outcome(), BadgeOutcome::Ok);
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
