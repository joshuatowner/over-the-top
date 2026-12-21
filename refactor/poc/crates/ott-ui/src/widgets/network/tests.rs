use super::lanes::{lane_shapes, shuffled_lanes};
use super::*;

fn snap(up: f64, down: f64) -> NetworkSnapshot {
    NetworkSnapshot {
        interface: "eth0".to_string(),
        up_bytes_per_sec: up,
        down_bytes_per_sec: down,
    }
}

#[test]
fn normalize_power_matches_v1_bounds_and_scales() {
    // 125 B/s (1e3 bits) → 0, 125 MB/s (1e9 bits) → 1, clamped outside.
    assert_eq!(normalize_power(0.0), 0.0);
    assert_eq!(normalize_power(-5.0), 0.0);
    assert!(normalize_power(125.0).abs() < 1e-6);
    assert!((normalize_power(125e6) - 1.0).abs() < 1e-6);
    assert_eq!(normalize_power(1e12), 1.0);
    // Monotone cube-root scale in between (1 MiB/s → ≈0.19).
    let mid = normalize_power(1.0 * 1024.0 * 1024.0);
    assert!((0.18..=0.20).contains(&mid), "got {mid}");
    assert!(normalize_power(2e6) > mid);
    assert!(normalize_power(10e3) < mid);
}

#[test]
fn columns_dots_and_lane_geometry_follow_v1() {
    // floor(w/6) column capacity; round(v·15) dots per column.
    assert_eq!(max_columns(680.0), 113);
    assert_eq!(max_columns(17.0), 2);
    assert_eq!(max_columns(5.0), 0);
    assert_eq!(dot_count(0.0), 0);
    assert_eq!(dot_count(0.085), 1);
    assert_eq!(dot_count(0.94), 14);
    assert_eq!(dot_count(1.0), 15);

    // v1 laneHeight: 15 lanes ride h·(i+1)/16.
    assert!((lane_height(0, 15, 16.0) - 1.0).abs() < 1e-6);
    assert!((lane_height(14, 15, 16.0) - 15.0).abs() < 1e-6);
}

#[test]
fn lane_geometry_stacks_three_bands_across_the_content_span() {
    // v2 index.tsx: two `h/2 - 20` lanes around a 40px middle row.
    let content = Rect::from_min_size(Pos2::new(55.0, 387.0), Vec2::new(680.0, 276.0));
    let geo = lane_geometry(content);
    assert_eq!(geo.up.height(), 118.0);
    assert_eq!(geo.legend.height(), 40.0);
    assert_eq!(geo.legend.min.y, geo.up.max.y);
    assert_eq!(geo.down.max.y, content.max.y);
    // All three bands share the content x-span (a corner Pos2 as origin
    // would silently shift the lower bands outside the widget clip).
    assert_eq!(geo.legend.min.x, content.min.x);
    assert_eq!(geo.down.min.x, content.min.x);
    assert_eq!(geo.legend.max.x, content.max.x);
    assert_eq!(geo.down.max.x, content.max.x);
    // Too-short boxes degrade to a legend-only render.
    let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 40.0));
    assert_eq!(lane_geometry(tiny).up, Rect::ZERO);
}

#[test]
fn guides_and_legend_ticks_match_v1_counts_and_split() {
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    // 15 lane rows × 10 dashed segments, inset by w/80 per end.
    let segs = guide_segments(lane, false);
    assert_eq!(segs.len(), LANES * GUIDE_SEGMENTS);
    let (a, b) = segs[0];
    assert!((a.x - 680.0 / 80.0).abs() < 1e-3);
    assert!((b.x - (680.0 / 10.0 - 680.0 / 80.0)).abs() < 1e-3);

    // 39 ticks, every 4th primary; up-lane minors sit in the band's lower
    // half, reversed (down) lane in the upper half.
    let up = legend_ticks(lane, false);
    assert_eq!(up.len(), TICK_LINES - 1);
    assert_eq!(up.iter().filter(|t| t.primary).count(), 9);
    assert_eq!(up[0].y1, lane.min.y + 5.0);
    let down = legend_ticks(lane, true);
    assert_eq!(down[0].y1, lane.max.y - 10.0);
    assert_eq!(down[0].y2, lane.max.y - 5.0);
    assert!(down[3].primary); // i = 4 is the first primary
}

#[test]
fn columns_carry_lagged_values_and_shuffle_deterministically() {
    let mut state = NetworkState::new();
    state.push(&snap(125e6, 0.0), 0);
    state.push(&snap(125e6, 0.0), 1_000);
    // v1 LinearInterpolatedObservable lag: the second column carries the
    // first sample's value; the first column reads 0 (no old value).
    let up = state.lane_values(true);
    assert!((up[0] - 1.0).abs() < 1e-6);
    assert_eq!(up[1], 0.0);
    assert_eq!(state.lane_values(false)[0], 0.0);
    assert_eq!(state.interface(), "eth0");
    assert!((state.rates().0 - 125e6).abs() < 1.0);

    // Trim caps the ring at floor(w/6).
    for i in 0..200 {
        state.push(&snap(1e6, 2e6), i as u64 * 10);
    }
    state.trim_to(max_columns(680.0));
    assert_eq!(state.lane_values(true).len(), 113);
}

#[test]
fn lane_shuffle_is_a_deterministic_per_column_permutation() {
    let a = shuffled_lanes(LANES, 7);
    assert_eq!(a, shuffled_lanes(LANES, 7), "same ordinal replays");
    let mut sorted = a.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..LANES).collect::<Vec<_>>());
    assert_ne!(a, shuffled_lanes(LANES, 8), "distinct ordinals scramble");
}

#[test]
fn consecutive_lane_orders_never_repeat_or_correlate() {
    // F4 doubling regression: the old xorshift seeding (`seed | 1`) collapsed
    // ordinals 2k/2k+1 onto one state and mixed weakly otherwise, so adjacent
    // columns repeated or stacked identical dot patterns (looked doubled).
    let perms: Vec<Vec<usize>> = (0..64).map(|o| shuffled_lanes(LANES, o)).collect();
    for pair in perms.windows(2) {
        assert_ne!(
            pair[0], pair[1],
            "adjacent columns must not share a lane order"
        );
    }
    let agree: f32 = perms
        .windows(2)
        .map(|w| w[0].iter().zip(&w[1]).filter(|(a, b)| a == b).count() as f32)
        .sum::<f32>()
        / 63.0;
    assert!(
        agree < 3.0,
        "lane orders too correlated: {agree} agreeing positions"
    );
}

#[test]
fn dot_shapes_precede_guardrail_shapes_in_paint_order() {
    // F4 z-order: every dot circle lands in the painter list before any guide
    // dash / legend tick / lane boundary line, so dots render behind them.
    let mut state = NetworkState::new();
    for i in 0..6 {
        state.push(&snap(40e6, 15e6), i as u64 * 2_000);
    }
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    let shapes = lane_shapes(lane, false, state.lane(true));
    let last_dot = shapes
        .iter()
        .rposition(|s| matches!(s, egui::epaint::Shape::Circle(_)))
        .expect("dotflow columns paint dots");
    let first_guard = shapes
        .iter()
        .position(|s| matches!(s, egui::epaint::Shape::LineSegment { .. }))
        .expect("lane paints guide lines");
    assert!(last_dot < first_guard, "dots must precede guardrail shapes");
}

#[test]
fn every_dot_edge_stays_strictly_inside_the_guardrails() {
    // F4 left/right clip: grid origin inset by GUARD_INSET + r + 0.5 and the
    // capacity trimmed to fit keep every dot edge inside the guardrail bounds.
    let content = Rect::from_min_size(Pos2::new(55.0, 387.0), Vec2::new(680.0, 276.0));
    let geo = lane_geometry(content);
    let guard_l = content.min.x + GUARD_INSET;
    let guard_r = content.max.x - GUARD_INSET;
    let cap = max_columns(content.width());
    assert_eq!(cap, 113);
    for i in 0..cap {
        let x = column_x(geo.up, i);
        assert!(
            x - DOT_RADIUS > guard_l,
            "col {i} escapes the left guardrail"
        );
        assert!(
            x + DOT_RADIUS < guard_r,
            "col {i} escapes the right guardrail"
        );
        assert_eq!(column_x(geo.down, i), x);
    }
    // Vertical: every dot row rides inside its lane band (the v1 mask span).
    for (lane, reverse) in [(geo.up, false), (geo.down, true)] {
        let origin = lane.min.y + if reverse { 0.0 } else { 10.0 };
        let h = lane.height() - 10.0;
        for k in 0..LANES {
            let y = origin + lane_height(k, LANES, h);
            assert!(y - DOT_RADIUS > lane.min.y, "dot escapes lane top");
            assert!(y + DOT_RADIUS < lane.max.y, "dot escapes lane bottom");
        }
    }
}

#[test]
fn columns_are_one_per_push_at_strictly_distinct_x() {
    // F4 doubling/tripling: exactly one column per sample push (no burst),
    // each at a strictly distinct, non-overlapping x (4px dots, 6px pitch).
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    let mut state = NetworkState::new();
    let mut prev_x = f32::NEG_INFINITY;
    for i in 0..20 {
        state.push(&snap(30e6 + 1e6 * i as f64, 10e6), i as u64 * 2_000);
        assert_eq!(state.lane_values(true).len(), i + 1, "duplicate-push burst");
        let x = column_x(lane, i);
        assert!(x - prev_x > 2.0 * DOT_RADIUS, "columns overlap at x={x}");
        prev_x = x;
    }
}
