//! F2 (round-3) + M4 legend-row tests, split out of [`super::tests`] to keep
//! both files under the 500-line gate: the single-line centering, the uniform
//! font-size / ink-tier grammar, the `#4D4D4D` divider count, the left-anchored
//! (never centered) `eth0 │ LINK │ SESSION │ PEAK` metadata flow with the
//! chevron-bearing `SESSION ∧ tx · ∨ rx` run, the spacing hierarchy, and the
//! visual-flow collapse (LINK → SESSION → PEAK).

use std::time::Duration;

use super::legend::{legend_fit, LegendFit, CAP_GAP, DIVIDER_INSET, DOT_GAP, GROUP_GAP};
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

/// Headless paint of `row` with `state`, returning the tessellated shapes.
fn paint_row(row: Rect, state: &NetworkState) -> Vec<egui::epaint::ClippedShape> {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1400.0, 200.0));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(row);
            super::legend::paint(ui.ctx(), &painter, row, state);
        },
    );
    output.textures_delta.clear();
    output.shapes
}

/// Count of `#4D4D4D` vertical divider strokes (the group separators).
fn divider_count(shapes: &[egui::epaint::ClippedShape]) -> usize {
    shapes
        .iter()
        .filter(|c| {
            matches!(
                &c.shape,
                egui::epaint::Shape::LineSegment { stroke, .. } if stroke.color == theme::GUIDE_PRIMARY
            )
        })
        .count()
}

/// F2: the bar collapses to a single line — every run's galley is vertically
/// centered on the row's center line (no two-line rhythm).
#[test]
fn legend_paint_collapses_to_one_center_line() {
    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(680.0, super::LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let shapes = paint_row(row, &state);
    let cy = row.center().y;
    let mut n = 0usize;
    for clipped in &shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            n += 1;
            let center = t.pos.y + t.galley.size().y / 2.0;
            assert!(
                (center - cy).abs() < 0.75,
                "run off the single center line: {center} vs {cy}"
            );
        }
    }
    assert!(n >= 5, "expected the iface + metadata + live runs, got {n}");
}

/// F2 (round-3): one uniform [`theme::LABEL_SIZE`] size for every label and
/// value (weight + ink do the hierarchy), the expected `#4D4D4D` divider count
/// (3 metadata separators + the UP │ DN separator), and the v1 anchors (iface
/// hugs the left margin, the DN run ends on the right margin).
#[test]
fn legend_uniform_font_size_and_ink_tiers() {
    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let shapes = paint_row(row, &state);
    let mut ink_primary = 0usize;
    let mut ink_sub = 0usize;
    let mut ink_dim = 0usize;
    let mut left = f32::MAX;
    let mut right = f32::MIN;
    for clipped in &shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            for section in &t.galley.job.sections {
                assert!(
                    (section.format.font_id.size - theme::LABEL_SIZE).abs() < 1e-6,
                    "mixed font sizes in the bar: {}",
                    section.format.font_id.size
                );
            }
            left = left.min(t.pos.x);
            right = right.max(t.pos.x + t.galley.size().x);
            if t.fallback_color == theme::INK_PRIMARY {
                ink_primary += 1;
            } else if t.fallback_color == theme::INK_SUB {
                ink_sub += 1;
            } else if t.fallback_color == theme::INK_DIM {
                ink_dim += 1;
            } else {
                panic!("unexpected ink tier in the bar");
            }
        }
    }
    // eth0 + the two live values ride the white bold tier.
    assert_eq!(ink_primary, 3, "white tier = iface + live pair");
    // SESSION/LINK/PEAK/UP/DN captions + the quiet metadata values ride sub.
    assert_eq!(ink_sub, 11, "sub tier = 5 captions + 6 metadata values");
    // only the three `·` separators stay on the dim chrome ink.
    assert_eq!(ink_dim, 3, "only the · separators may stay INK_DIM");
    // v1 anchors: iface hugs the left margin, the DN run ends on the right.
    assert!(
        (left - (row.min.x + 8.0)).abs() < 0.5,
        "iface not left-anchored: {left}"
    );
    assert!(
        (right - (row.max.x - 8.0)).abs() < 2.0,
        "DN run not right-anchored: {right}"
    );
    // 3 metadata separators + the UP │ DN separator = 4 crisp dividers.
    assert_eq!(divider_count(&shapes), 4, "expected 4 group dividers");
}

/// F2 (round-3): PEAK stays part of the LEFT-anchored metadata flow (never
/// centered): its caption sits in the left half of the row while the live pair
/// holds the right margin.
#[test]
fn peak_is_left_anchored_not_centered() {
    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let shapes = paint_row(row, &state);
    let mut peak_x = f32::MAX;
    let mut up_x = f32::MAX;
    for clipped in &shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            let text = t.galley.job.text.as_str();
            if text == "PEAK" {
                peak_x = t.pos.x;
            }
            if text == "UP" {
                up_x = t.pos.x;
            }
        }
    }
    assert!(peak_x < f32::MAX, "PEAK run missing");
    assert!(
        peak_x < row.center().x,
        "PEAK must stay left-anchored: {peak_x}"
    );
    assert!(
        peak_x < up_x,
        "PEAK must sit left of the live pair: {peak_x} vs {up_x}"
    );
}

/// F2: the divider count tracks the shown groups — a wide row shows the full
/// flow (4 dividers), a narrow row collapses to iface + live (1 divider).
#[test]
fn divider_count_tracks_the_shown_groups() {
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, LEGEND_HEIGHT));
    assert_eq!(divider_count(&paint_row(wide, &state)), 4);
    let narrow = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, LEGEND_HEIGHT));
    assert_eq!(divider_count(&paint_row(narrow, &state)), 1);
}

/// F2 + M4: the pure fit test collapses in visual-flow order — `LINK` drops
/// first, then `SESSION`, then `PEAK` — while `eth0` + the live pair are the
/// floor. `meta` carries the `[LINK, SESSION, PEAK]` widths in display order.
#[test]
fn legend_fit_collapses_in_priority_order() {
    // iface=30 link=100 session=100 peak=150 live(up+dn)=140.
    let iface = 30.0;
    let meta = [100.0, 100.0, 150.0];
    let live = 140.0;
    // Roomy: everything fits (434 + MIN_SEP 18 + live block 158 = 610).
    assert_eq!(
        legend_fit(620.0, iface, meta, live),
        LegendFit {
            show_session: true,
            show_link: true,
            show_peak: true
        }
    );
    // Drop LINK first (leftmost in the flow): 316 + 176 = 492.
    assert_eq!(
        legend_fit(500.0, iface, meta, live),
        LegendFit {
            show_session: true,
            show_link: false,
            show_peak: true
        }
    );
    // Then SESSION too: 198 + 176 = 374.
    assert_eq!(
        legend_fit(380.0, iface, meta, live),
        LegendFit {
            show_session: false,
            show_link: false,
            show_peak: true
        }
    );
    // Ultra-narrow: PEAK drops, iface + live remain the floor.
    assert_eq!(
        legend_fit(200.0, iface, meta, live),
        LegendFit {
            show_session: false,
            show_link: false,
            show_peak: false
        }
    );
}

/// M4: the metadata flow reads `eth0 │ LINK │ SESSION ∧ tx · ∨ rx │ PEAK`
/// left to right — the paint order is strictly left-anchored (galley x
/// increasing with the draw order) and `SESSION` carries the same drawn
/// chevron grammar as `PEAK`/live: up chevron on TX before the value, down
/// chevron on RX after the `·`.
#[test]
fn legend_flows_link_session_peak_with_chevroned_session() {
    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, super::LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    // Distinct session totals so the drawn TX-before-RX order is observable.
    let mut snap = snap(125e6, 15e6);
    snap.session_tx_bytes = 7_000_000;
    snap.session_rx_bytes = 3_000_000;
    state.push(&snap, 0);
    let shapes = paint_row(row, &state);
    let cy = row.center().y;

    let mut texts: Vec<(f32, String)> = Vec::new();
    let mut chevrons: Vec<&[egui::epaint::Pos2]> = Vec::new();
    for clipped in &shapes {
        match &clipped.shape {
            egui::epaint::Shape::Text(t) => {
                texts.push((t.pos.x, t.galley.job.text.as_str().to_owned()));
            }
            // Drawn chevrons are 3-point `Shape::line` polylines; nothing else
            // in the bar paints a path.
            egui::epaint::Shape::Path(p) if (p.stroke.width - 1.5).abs() < 1e-6 => {
                chevrons.push(&p.points);
            }
            _ => {}
        }
    }

    // The whole bar paints in one left-to-right pass.
    let expected = [
        "eth0", "LINK", "1 Gb/s", "·", "UP", "SESSION", "7 MB", "·", "3 MB", "PEAK", "125 MB/s",
        "·", "15 MB/s", "UP", "125 MB/s", "DN", "15 MB/s",
    ];
    let got: Vec<&str> = texts.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(got, expected, "metadata flow order drift");
    for w in texts.windows(2) {
        assert!(
            w[0].0 < w[1].0,
            "flow not left-anchored: {} at {} then {} at {}",
            w[0].1,
            w[0].0,
            w[1].1,
            w[1].0
        );
    }

    // Six drawn chevrons (SESSION, PEAK, live pair), each symmetric about the
    // single center line, directions alternating up/down within every group.
    assert_eq!(chevrons.len(), 6, "SESSION + PEAK + live pair chevrons");
    let dirs: Vec<bool> = chevrons
        .iter()
        .map(|p| {
            assert_eq!(p.len(), 3, "chevron is a 3-point polyline");
            assert!(
                (p[0].y - p[2].y).abs() < 1e-3
                    && ((p[0].y - cy).abs() - 3.0).abs() < 1e-3
                    && ((p[1].y - cy).abs() - 3.0).abs() < 1e-3,
                "chevron not symmetric about cy: {p:?}"
            );
            p[1].y < cy // up chevron: apex above the center line
        })
        .collect();
    assert_eq!(
        dirs,
        [true, false, true, false, true, false],
        "SESSION ∧/∨, PEAK ∧/∨, live ∧/∨ directions"
    );

    // SESSION group: up chevron left of TX, down chevron right of the `·`,
    // RX after it — the `∧ <tx> · ∨ <rx>` grammar pinned by position.
    let tx_x = texts.iter().find(|(_, t)| t == "7 MB").unwrap().0;
    let rx_x = texts.iter().find(|(_, t)| t == "3 MB").unwrap().0;
    let (session_up, session_down) = (chevrons[0], chevrons[1]);
    assert!(
        session_up[0].x < tx_x && tx_x < session_down[0].x,
        "TX must ride between the SESSION chevrons"
    );
    assert!(rx_x > session_down[2].x, "RX must follow the down chevron");
}

/// M4: the spacing hierarchy (inner `·` gap < caption gap < divider channel,
/// with the divider's breathing room strictly wider than the caption gap),
/// every divider riding its channel midpoint and the symmetric vertical inset
/// on the 40px row.
#[test]
fn spacing_hierarchy_and_divider_channels() {
    const {
        assert!(
            DOT_GAP < CAP_GAP,
            "inner gap must stay under the caption gap"
        )
    };
    const {
        assert!(
            CAP_GAP < GROUP_GAP,
            "caption gap must stay under the channel"
        )
    };
    const {
        assert!(
            GROUP_GAP / 2.0 > CAP_GAP,
            "divider breathing room must beat the caption gap"
        )
    };

    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, super::LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let shapes = paint_row(row, &state);

    // Walk the paint order: every #4D4D4D divider vline must sit exactly
    // GROUP_GAP/2 past the right edge of the run that precedes it (the channel
    // midpoint) and span the symmetric vertical inset of the row.
    let mut last_right = f32::NEG_INFINITY;
    let mut dividers = 0usize;
    for clipped in &shapes {
        match &clipped.shape {
            egui::epaint::Shape::Text(t) => {
                last_right = t.pos.x + t.galley.size().x;
            }
            egui::epaint::Shape::LineSegment { points, stroke }
                if (stroke.width - 1.0).abs() < 1e-6 && stroke.color == theme::GUIDE_PRIMARY =>
            {
                dividers += 1;
                assert!(
                    (points[0].x - points[1].x).abs() < 1e-3,
                    "divider must be a vline"
                );
                assert!(
                    (points[0].x - last_right - GROUP_GAP / 2.0).abs() < 0.5,
                    "divider off its channel midpoint: {} vs {}",
                    points[0].x,
                    last_right + GROUP_GAP / 2.0
                );
                assert!(
                    (points[0].y - (row.min.y + DIVIDER_INSET)).abs() < 1e-3
                        && (points[1].y - (row.max.y - DIVIDER_INSET)).abs() < 1e-3,
                    "divider inset off the row balance"
                );
            }
            _ => {}
        }
    }
    assert_eq!(dividers, 4, "3 metadata channels + the UP │ DN channel");
}

/// F2: a cramped row paints iface + the live pair only — the SESSION / LINK /
/// PEAK captions and every `·` separator drop cleanly.
#[test]
fn legend_fit_drops_metadata_when_cramped() {
    let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(260.0, LEGEND_HEIGHT));
    let mut state = NetworkState::new(Duration::from_millis(2_000));
    state.push(&snap(125e6, 15e6), 0);
    let shapes = paint_row(row, &state);
    let mut texts: Vec<String> = Vec::new();
    for clipped in &shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            texts.push(t.galley.job.text.clone());
        }
    }
    assert!(
        texts.iter().any(|t| t == "eth0"),
        "iface dropped: {texts:?}"
    );
    assert!(texts.iter().any(|t| t == "UP"), "UP run dropped");
    assert!(texts.iter().any(|t| t == "DN"), "DN run dropped");
    for gone in ["SESSION", "LINK", "PEAK", "·"] {
        assert!(
            !texts.iter().any(|t| t == gone),
            "{gone} must drop on narrow rows: {texts:?}"
        );
    }
}
