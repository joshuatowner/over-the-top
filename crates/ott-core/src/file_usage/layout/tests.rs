//! FU3 treemap tests: the `treemap` 0.3.2 README cross-check vector
//! (FU1 §5.1 — areas {6,6,4,3,2,2,1} in a 6×4 rect), the FU3 invariant
//! pins (non-overlap, bounds containment, total-area conservation), the
//! R05 `2 px gaps` variant, and degenerate-input degradation.

use super::{nested_treemap, squarified_treemap, NestedGroup, NestedOpts, Rect, EPS};

/// The FU4 nested-layout knobs used by the tests (generous guard so the
/// guards themselves are what the tests probe, not the rect size).
fn opts() -> NestedOpts {
    NestedOpts {
        header: 16.0,
        min_w: 72.0,
        min_body_h: 34.0,
    }
}

/// One container group with `kids` sized children.
fn group(value: f64, kids: &[f64]) -> NestedGroup {
    NestedGroup {
        value,
        children: kids
            .iter()
            .map(|&v| NestedGroup {
                value: v,
                children: vec![],
            })
            .collect(),
    }
}

/// Pairwise-intersection area helper (overlap predicate for the pins).
fn overlap(a: Rect, b: Rect) -> f64 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w > 0.0 && h > 0.0 {
        w * h
    } else {
        0.0
    }
}

/// Deterministic pseudo-value stream (no rand dep): fixed LCG-ish mix.
fn stress_values(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 1.0 + ((i * 37 + 11) % 53) as f64 * 0.7)
        .collect()
}

/// Shared invariant sweep: index alignment, containment, non-overlap,
/// and (gap 0 only) per-rect area share + total-area conservation. The
/// gap variant only shrinks rects, so area pins are exact-tile-only.
fn assert_tiles(values: &[f64], rect: Rect, gap: f64) {
    let out = squarified_treemap(values, rect, gap);
    assert_eq!(out.len(), values.len(), "index-aligned output");
    let total: f64 = values.iter().copied().filter(|v| *v > 0.0).sum();
    let scale = rect.w * rect.h / total;
    for (i, r) in out.iter().enumerate() {
        assert!(
            rect.contains(*r),
            "rect {i} ({r:?}) escapes bounds {rect:?}"
        );
        if gap == 0.0 && values[i] > 0.0 {
            let expect = values[i] * scale;
            assert!(
                (r.area() - expect).abs() <= EPS * expect.max(1.0),
                "rect {i} area {} != value share {expect}",
                r.area()
            );
        }
    }
    if gap == 0.0 {
        let sum: f64 = out.iter().map(|r| r.area()).sum();
        assert!(
            (sum - rect.w * rect.h).abs() <= EPS * rect.w * rect.h,
            "total-area conservation: {sum} != {}",
            rect.w * rect.h
        );
    }
    for i in 0..out.len() {
        for j in (i + 1)..out.len() {
            let ov = overlap(out[i], out[j]);
            assert!(ov <= EPS, "rects {i}/{j} overlap by {ov}");
        }
    }
}

#[test]
fn readme_vector_tiles_the_rect_exactly() {
    // treemap 0.3.2 README: 6×4 rect, areas {6,6,4,3,2,2,1} (FU1 §5.1).
    let values = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 6.0,
        h: 4.0,
    };
    assert_tiles(&values, rect, 0.0);
    let out = squarified_treemap(&values, rect, 0.0);
    // Squarification quality: no slice-die thin slivers (naive slicing
    // would produce aspect 16/36).
    for (i, r) in out.iter().enumerate() {
        let long = r.w.max(r.h);
        let short = r.w.min(r.h);
        assert!(long / short <= 3.0, "rect {i} aspect {long}/{short}");
    }
}

#[test]
fn readme_vector_first_row_is_a_left_strip() {
    // Paper rule: rows lay along the shorter side; 6×4 is landscape so
    // the first row ([6,6], worst aspect 1.5 beats 2.67 solo) is a
    // vertical left strip of width 12/4 = 3, two 3×2 cells.
    let values = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 6.0,
        h: 4.0,
    };
    let out = squarified_treemap(&values, rect, 0.0);
    for (i, expect_y) in [(0usize, 0.0f64), (1, 2.0)] {
        let r = out[i];
        assert!(
            (r.x - 0.0).abs() <= EPS && (r.w - 3.0).abs() <= EPS,
            "strip cell {i}: {r:?}"
        );
        assert!(
            (r.y - expect_y).abs() <= EPS && (r.h - 2.0).abs() <= EPS,
            "strip cell {i} stacked: {r:?}"
        );
    }
}

#[test]
fn gap_variant_separates_neighbours_by_exactly_the_gap() {
    // R05 `2 PX GAPS`: two equal cells in a 100×100 rect, gap 2 → each
    // inset 1/side: 98×48 cells with exactly 2px between and 1px margin.
    let out = squarified_treemap(
        &[1.0, 1.0],
        Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        2.0,
    );
    let (c0, c1) = (out[0], out[1]);
    assert!(
        (c0.w - 98.0).abs() <= EPS && (c0.h - 48.0).abs() <= EPS,
        "cell0 {c0:?}"
    );
    assert!(
        (c1.w - 98.0).abs() <= EPS && (c1.h - 48.0).abs() <= EPS,
        "cell1 {c1:?}"
    );
    let between = out[1].y - (out[0].y + out[0].h);
    assert!((between - 2.0).abs() <= EPS, "neighbour gap {between}");
    assert!((out[0].x - 1.0).abs() <= EPS, "outer margin gap/2");
    for r in &out {
        assert!(Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }
        .contains(*r));
    }
}

#[test]
fn non_positive_values_degrade_to_zero_area_rects() {
    let rect = Rect {
        x: 4.0,
        y: 2.0,
        w: 8.0,
        h: 6.0,
    };
    let out = squarified_treemap(&[4.0, -1.0, 0.0, 4.0], rect, 0.0);
    assert_eq!(out.len(), 4);
    for i in [1usize, 2] {
        assert_eq!(out[i].w, 0.0, "non-positive {i} stays degenerate");
        assert_eq!(out[i].h, 0.0);
        assert!((out[i].x - rect.x).abs() <= EPS && (out[i].y - rect.y).abs() <= EPS);
    }
    let sum: f64 = out.iter().map(|r| r.area()).sum();
    assert!((sum - 48.0).abs() <= EPS, "positives still conserve: {sum}");
}

#[test]
fn empty_and_all_zero_inputs_degenerate_cleanly() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 10.0,
        h: 5.0,
    };
    assert!(squarified_treemap(&[], rect, 0.0).is_empty());
    let out = squarified_treemap(&[0.0, 0.0, 0.0], rect, 2.0);
    assert_eq!(out.len(), 3);
    assert!(out.iter().all(|r| r.area() == 0.0), "no fake area");
    // Degenerate rect: nothing is laid out at all.
    let out = squarified_treemap(
        &[1.0],
        Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 4.0,
        },
        0.0,
    );
    assert_eq!(out[0].area(), 0.0);
}

/// FU4: depth 1 tiles flat — every container stays a leaf rect even when
/// its group carries children (the nesting level simply does not exist).
#[test]
fn nested_depth_one_never_nests() {
    let groups = [group(6.0, &[4.0, 2.0]), group(4.0, &[])];
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 80.0,
    };
    let tiles = nested_treemap(&groups, rect, opts(), 0.0, 1);
    assert_eq!(tiles.len(), 2);
    assert!(
        tiles.iter().all(|t| t.kids.is_empty()),
        "depth 1 stays flat"
    );
}

/// FU4: depth 2 reserves the header strip and squarifies the children into
/// the body below — index-aligned, contained, non-overlapping and (gap 0)
/// area-conserving against the body rect.
#[test]
fn nested_depth_two_reserves_header_and_aligns_kids() {
    let groups = [group(6.0, &[4.0, 2.0]), group(3.0, &[2.0, 1.0])];
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 300.0,
        h: 200.0,
    };
    let tiles = nested_treemap(&groups, rect, opts(), 0.0, 2);
    for (t, g) in tiles.iter().zip(&groups) {
        assert_eq!(t.kids.len(), g.children.len(), "index-aligned kids");
        let body = Rect {
            x: t.rect.x,
            y: t.rect.y + opts().header,
            w: t.rect.w,
            h: t.rect.h - opts().header,
        };
        let sum: f64 = t.kids.iter().map(|k| k.rect.area()).sum();
        assert!(
            (sum - body.area()).abs() <= EPS * body.area().max(1.0),
            "kids conserve the body area: {sum} != {}",
            body.area()
        );
        for i in 0..t.kids.len() {
            for j in (i + 1)..t.kids.len() {
                assert!(overlap(t.kids[i].rect, t.kids[j].rect) <= EPS);
            }
            assert!(body.contains(t.kids[i].rect), "kid escapes its body");
            assert!(
                t.kids[i].rect.y >= t.rect.y + opts().header - EPS,
                "kid sits above the header strip"
            );
        }
    }
}

/// FU4: the micro-sliver guard — a container narrower than `min_w` or with
/// less body than `min_body_h` below the header stays flat instead of
/// subdividing into slivers.
#[test]
fn nested_guard_flattens_micro_slivers() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 40.0,
    };
    // A wide-but-short band: 40 leaves only 24 below the 16px header, so
    // neither strip can host a readable body.
    let groups = [group(10.0, &[6.0, 4.0]), group(6.0, &[3.0, 3.0])];
    let tiles = nested_treemap(&groups, rect, opts(), 0.0, 2);
    assert!(
        tiles.iter().all(|t| t.kids.is_empty()),
        "short containers stay flat"
    );
    // A narrow column: too thin for readable children.
    let tall = Rect {
        x: 0.0,
        y: 0.0,
        w: 40.0,
        h: 400.0,
    };
    let tiles = nested_treemap(&groups, tall, opts(), 0.0, 2);
    assert!(
        tiles.iter().all(|t| t.kids.is_empty()),
        "narrow containers stay flat"
    );
}

/// FU4: recursion caps at the configured depth — a three-level tree shows
/// grandchildren only at depth 3, never at depth 2.
#[test]
fn nested_recursion_caps_at_depth() {
    let inner = NestedGroup {
        value: 3.0,
        children: vec![NestedGroup {
            value: 2.0,
            children: vec![],
        }],
    };
    let groups = [NestedGroup {
        value: 8.0,
        children: vec![inner],
    }];
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 200.0,
        h: 200.0,
    };
    let d2 = nested_treemap(&groups, rect, opts(), 0.0, 2);
    assert_eq!(d2[0].kids.len(), 1, "depth 2 shows the children");
    assert!(d2[0].kids[0].kids.is_empty(), "no grandchildren at depth 2");
    let d3 = nested_treemap(&groups, rect, opts(), 0.0, 3);
    assert_eq!(d3[0].kids.len(), 1);
    assert_eq!(d3[0].kids[0].kids.len(), 1, "depth 3 shows grandchildren");
}

#[test]
fn stress_values_conserve_contain_and_never_overlap() {
    for (n, rect) in [
        (
            1usize,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 640.0,
                h: 540.0,
            },
        ),
        (
            7,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 645.0,
                h: 545.0,
            },
        ),
        (
            32,
            Rect {
                x: -20.0,
                y: 8.0,
                w: 400.0,
                h: 900.0,
            },
        ),
        (
            64,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1120.0,
                h: 720.0,
            },
        ),
    ] {
        let values = stress_values(n);
        assert_tiles(&values, rect, 0.0);
        assert_tiles(&values, rect, 2.0);
    }
}
