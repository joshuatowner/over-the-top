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
