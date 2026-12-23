use std::time::Duration;

use super::lanes::{lane_shapes, shuffled_lanes};
use super::*;

fn snap(up: f64, down: f64) -> NetworkSnapshot {
    NetworkSnapshot {
        interface: "eth0".to_string(),
        up_bytes_per_sec: up,
        down_bytes_per_sec: down,
        link_speed_mbps: Some(1_000),
        oper_state: Some("UP".to_string()),
        session_rx_bytes: 0,
        session_tx_bytes: 0,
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
    // Two half-height lanes around the 40px crisp middle row: 118px bands at
    // the 1440×900 6c/300px content span (crisp ~7.4px lane pitch).
    let content = Rect::from_min_size(Pos2::new(55.0, 387.0), Vec2::new(680.0, 276.0));
    let geo = lane_geometry(content);
    assert_eq!(geo.up.height(), 118.0);
    assert_eq!(geo.legend.height(), super::LEGEND_HEIGHT);
    assert_eq!(super::LEGEND_HEIGHT, 40.0);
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
    let mut state = NetworkState::new(Duration::from_millis(2_000));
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

/// Paint-order indices of every shape matching `pred` (ascending).
fn shape_indices(
    shapes: &[egui::epaint::Shape],
    pred: impl Fn(&egui::epaint::Shape) -> bool,
) -> Vec<usize> {
    shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| pred(s))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn z_order_is_inner_guides_then_dots_then_edge_guardrails() {
    // V1 3-layer stack: the inner #2B2B2B guide dashes + minor #333333 legend
    // ticks paint first, the white dot circles in the middle, and the primary
    // #4D4D4D legend ticks + lane boundary last. The widget's full-height
    // edge guardrails (#4D4D4D) paint after this list in `paint`, so the
    // dots stay crisp between the two guide tiers.
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    for i in 0..6 {
        state.push(&snap(40e6, 15e6), i as u64 * 2_000);
    }
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    let shapes = lane_shapes(lane, false, state.lane(true), true);

    let inner = shape_indices(&shapes, |s| {
        matches!(
            s,
            egui::epaint::Shape::LineSegment { stroke, .. }
                if stroke.color == theme::GUIDE_TERTIARY
                    || stroke.color == theme::GUIDE_SECONDARY
        )
    });
    let dots = shape_indices(&shapes, |s| matches!(s, egui::epaint::Shape::Circle(_)));
    let front = shape_indices(&shapes, |s| {
        matches!(
            s,
            egui::epaint::Shape::LineSegment { stroke, .. } if stroke.color == theme::GUIDE_PRIMARY
        )
    });

    assert!(!inner.is_empty(), "lane paints inner guide lines");
    assert!(!dots.is_empty(), "dotflow columns paint dots");
    assert!(!front.is_empty(), "lane paints primary boundary lines");
    assert!(
        inner.last().unwrap() < dots.first().unwrap(),
        "inner guides must paint behind the dots"
    );
    assert!(
        dots.last().unwrap() < front.first().unwrap(),
        "dots must paint behind the edge guardrail lines"
    );
}

/// SH3: the GPU dot instances are the CPU circle tier's exact centers — the
/// shared `lane_dot_centers` solver feeds both layers (zero layout drift),
/// packed as `SHAPE_DOT` instances at `DOT_RADIUS` in premultiplied-gamma
/// `theme::PRIMARY` (the SH2 parity contract).
#[cfg(feature = "gpu-shaders")]
#[test]
fn gpu_dot_instances_match_the_cpu_circle_tier() {
    use crate::widgets::gpu_shaders::{premultiplied_gamma, SHAPE_DOT};

    let mut state = NetworkState::new(Duration::from_millis(2_000));
    for i in 0..6 {
        state.push(&snap(40e6, 15e6), i as u64 * 2_000);
    }
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    let circles: Vec<Pos2> = lane_shapes(lane, false, state.lane(true), true)
        .iter()
        .filter_map(|s| match s {
            egui::epaint::Shape::Circle(c) => Some(c.center),
            _ => None,
        })
        .collect();
    let instances = super::lanes::lane_dot_instances(lane, false, state.lane(true));
    assert!(!circles.is_empty(), "fixture paints dots");
    assert_eq!(
        circles.len(),
        instances.len(),
        "instance count must match the circle tier"
    );
    for (center, inst) in circles.iter().zip(&instances) {
        assert_eq!([center.x, center.y], inst.pos, "instance position drift");
        assert_eq!(inst.size, [DOT_RADIUS, DOT_RADIUS]);
        assert_eq!(inst.shape, SHAPE_DOT);
        assert_eq!(inst.color, premultiplied_gamma(theme::PRIMARY));
    }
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
fn lane_boundary_lines_terminate_at_the_guardrails() {
    // PA11: the horizontal middle guard lines (the lane boundaries flanking
    // the legend row) terminate AT the edge-guardrail x-coordinates — the
    // hline used to span the raw content edges and poked a pixel past each
    // rail at the corners. Both lanes pin the same rail-bound span.
    let content = Rect::from_min_size(Pos2::new(55.0, 387.0), Vec2::new(680.0, 276.0));
    let geo = lane_geometry(content);
    let guard_l = content.min.x + GUARD_INSET;
    let guard_r = content.max.x - GUARD_INSET;
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(40e6, 15e6), 0);
    for (lane, reverse) in [(geo.up, false), (geo.down, true)] {
        let shapes = lane_shapes(lane, reverse, state.lane(true), true);
        let boundaries: Vec<[egui::Pos2; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::epaint::Shape::LineSegment { points, stroke }
                    if stroke.color == theme::GUIDE_PRIMARY && points[0].y == points[1].y =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            boundaries.len(),
            1,
            "exactly one middle guard line per lane"
        );
        let pts = boundaries[0];
        assert!(
            (pts[0].x - guard_l).abs() < 1e-4,
            "guard line starts at {x} not the left rail {guard_l}",
            x = pts[0].x,
        );
        assert!(
            (pts[1].x - guard_r).abs() < 1e-4,
            "guard line ends at {x} not the right rail {guard_r}",
            x = pts[1].x,
        );
        assert!(pts[0].x >= guard_l && pts[1].x <= guard_r);
    }
}

#[test]
fn columns_are_one_per_push_at_strictly_distinct_x() {
    // F4 doubling/tripling: exactly one column per sample push (no burst),
    // each at a strictly distinct, non-overlapping x (4px dots, 6px pitch).
    let lane = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, 118.0));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    let mut prev_x = f32::NEG_INFINITY;
    for i in 0..20 {
        state.push(&snap(30e6 + 1e6 * i as f64, 10e6), i as u64 * 2_000);
        assert_eq!(state.lane_values(true).len(), i + 1, "duplicate-push burst");
        let x = column_x(lane, i);
        assert!(x - prev_x > 2.0 * DOT_RADIUS, "columns overlap at x={x}");
        prev_x = x;
    }
}

/// T2: peaks track the max of the rate stream; session totals and link
/// facts ride the snapshot; an interface change restarts the peaks.
#[test]
fn peaks_and_session_totals_track_the_snapshot_stream() {
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(10e6, 5e6), 0);
    let burst = NetworkSnapshot {
        up_bytes_per_sec: 4e6,
        down_bytes_per_sec: 9e6,
        session_rx_bytes: 700,
        session_tx_bytes: 300,
        ..snap(4e6, 9e6)
    };
    state.push(&burst, 2_000);
    assert_eq!(state.peaks(), (10e6, 9e6));
    assert_eq!(state.session_totals(), (700, 300));
    assert_eq!(state.link_info(), (Some(1_000), Some("UP")));

    // New interface: peaks restart on the fresh stream, totals ride along.
    let switched = NetworkSnapshot {
        interface: "wlan0".to_string(),
        up_bytes_per_sec: 1e6,
        down_bytes_per_sec: 2e6,
        session_rx_bytes: 50,
        session_tx_bytes: 25,
        ..snap(1e6, 2e6)
    };
    state.push(&switched, 4_000);
    assert_eq!(state.peaks(), (1e6, 2e6));
    assert_eq!(state.session_totals(), (50, 25));
}

/// N2 (v1 `interval/3` emission): between raw samples the gate walks the
/// dotflow — a column lands per net/3 (666ms at the 2s default) carrying the
/// lagged interpolated value, with zero extra raw sampling.
#[test]
fn emission_gate_walks_columns_at_one_third_of_the_raw_interval() {
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(0.0, 0.0), 0);
    // Second raw sample at 2000: the walk now spans [0, 2000], 0 → 1.
    state.push(&snap(125e6, 0.0), 2_000);
    assert_eq!(
        state.lane_values(true).len(),
        2,
        "raw arrival pushes a column"
    );

    // Inside net/3 of the raw stamp (2000): no emission.
    state.tick(2_500);
    assert_eq!(
        state.lane_values(true).len(),
        2,
        "inside net/3: no emission"
    );

    // Due at 2666: a walked column lands at the lagged value (t = 666 of the
    // 2000ms walk → ≈0.333), and the gate re-stamps.
    state.tick(2_666);
    let up = state.lane_values(true);
    assert_eq!(up.len(), 3);
    assert!((up[0] - 666.0 / 2000.0).abs() < 1e-3, "got {}", up[0]);
    state.tick(3_000);
    assert_eq!(
        state.lane_values(true).len(),
        3,
        "re-stamped gate waits net/3"
    );

    // Next due (3332): the column walks further toward the newest sample.
    state.tick(3_332);
    let up = state.lane_values(true);
    assert_eq!(up.len(), 4);
    assert!(up[0] > up[1], "columns walk toward the newest raw value");
}

/// N2: a raw arrival **is** an emission — it restamps the gate, so the
/// same-frame tick never doubles the column.
#[test]
fn raw_arrival_and_due_emission_never_double_a_column() {
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(0.0, 0.0), 0);
    state.tick(666); // between raw samples: one walked column
    assert_eq!(state.lane_values(true).len(), 2);
    state.push(&snap(50e6, 0.0), 1_332);
    assert_eq!(state.lane_values(true).len(), 3);
    // Same frame: the raw arrival already emitted — the tick stays silent.
    state.tick(1_332);
    assert_eq!(state.lane_values(true).len(), 3, "doubled column");
    // A full net/3 later the gate fires again.
    state.tick(1_998);
    assert_eq!(state.lane_values(true).len(), 4);
}

/// N2/F7: the dotflow repaint step arms at net/3 while a lane walk is still
/// catching up, and goes quiet once both walks settle (the poller's wake
/// carries the frames otherwise).
#[test]
fn emission_repaint_step_only_while_a_walk_catches_up() {
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    assert_eq!(
        state.emission_step_ms(0),
        None,
        "fresh state: nothing moves"
    );
    state.push(&snap(0.0, 0.0), 0);
    state.push(&snap(125e6, 0.0), 2_000);
    // Walk spans [0, 2000], unsettled until 4000: re-arm at 2000/3 = 666ms.
    assert_eq!(state.emission_step_ms(2_500), Some(666));
    assert_eq!(state.emission_step_ms(3_999), Some(666));
    // Settled exactly when the walk catches up (the next raw arrival): quiet.
    assert_eq!(state.emission_step_ms(4_000), None);
}
