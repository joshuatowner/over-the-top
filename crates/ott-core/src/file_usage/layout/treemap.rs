//! FU3 squarified treemap solver — Bruls, Huizing & van Wijk, VIS 2000
//! (<https://www.win.tue.nl/~vanwijk/stm.pdf>), clean-room from the
//! published algorithm (FU1 audit §5.1: the published algorithm is not
//! encumbered; no code vendored, no crate added).
//!
//! Rows are laid along the **shorter** side of the remaining rect (a
//! vertical left strip while the remainder is landscape, a horizontal
//! top strip once it turns portrait), filled from the origin edge; a row
//! grows greedily while the paper's worst-aspect ratio
//! `max(side²·a_max/s², s²/(side²·a_min))` strictly improves. Input is
//! sorted value-descending (ties by input index) for the row heuristic;
//! outputs stay index-aligned with the input slice.

use super::Rect;

/// Worst aspect ratio of a row of areas `sum` (min `amin`, max `amax`)
/// laid along `side` — paper §3, eq. (1).
fn worst(sum: f64, amin: f64, amax: f64, side: f64) -> f64 {
    let s2 = side * side;
    let ss = sum * sum;
    (s2 * amax / ss).max(ss / (s2 * amin))
}

/// Greedy row from `pos`: extend while the paper's worst-aspect ratio
/// strictly improves (paper §4). Returns `(row_end, row_sum)`.
fn greedy_row(areas: &[f64], pos: usize, side: f64) -> (usize, f64) {
    let mut row_end = pos + 1;
    let mut sum = areas[pos];
    let mut amin = areas[pos];
    let mut amax = areas[pos];
    let mut cur = worst(sum, amin, amax, side);
    while row_end < areas.len() {
        let a = areas[row_end];
        let (nsum, nmin, nmax) = (sum + a, amin.min(a), amax.max(a));
        let cand = worst(nsum, nmin, nmax, side);
        if cand >= cur {
            break;
        }
        row_end += 1;
        sum = nsum;
        amin = nmin;
        amax = nmax;
        cur = cand;
    }
    (row_end, sum)
}

/// Squarified treemap of `values` (areas or anything proportional) into
/// `rect`; output `i` corresponds to input `i`.
///
/// - `gap >= 0`: total visual gap between neighbouring cells; each laid
///   rect is inset `gap / 2` per side (R05's `2 PX GAPS` variant). `0`
///   tiles the rect exactly.
/// - Non-positive / non-finite values and degenerate rects yield
///   zero-area rects at the rect origin (honest `—`, never fake area).
/// - Conservation: at `gap == 0`, `Σ out[i].area == rect.w·rect.h`
///   (within float dust; the final row's last extent snaps to close it).
pub fn squarified_treemap(values: &[f64], rect: Rect, gap: f64) -> Vec<Rect> {
    let n = values.len();
    let mut out = vec![
        Rect {
            x: rect.x,
            y: rect.y,
            w: 0.0,
            h: 0.0,
        };
        n
    ];
    let usable = |v: f64| v.is_finite() && v > 0.0;
    let total: f64 = values.iter().copied().filter(|v| usable(*v)).sum();
    if total <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return out;
    }
    let scale = rect.w * rect.h / total;
    let mut order: Vec<usize> = (0..n).filter(|&i| usable(values[i])).collect();
    order.sort_by(|&a, &b| values[b].total_cmp(&values[a]).then(a.cmp(&b)));
    let areas: Vec<f64> = order.iter().map(|&i| values[i] * scale).collect();

    let mut rem = rect;
    let mut pos = 0usize;
    while pos < areas.len() {
        let side = rem.w.min(rem.h);
        if side <= 0.0 {
            break;
        }
        // Greedy row: extend while the worst aspect ratio improves.
        let (row_end, sum) = greedy_row(&areas, pos, side);
        let last = row_end == areas.len();
        let thick = sum / side;
        if rem.w <= rem.h {
            // Horizontal strip across the top; items side by side.
            let mut x = rem.x;
            for (q, &a) in areas[pos..row_end].iter().enumerate() {
                let p = pos + q;
                let w = if last {
                    (rem.x + rem.w - x).max(0.0)
                } else {
                    a / thick
                };
                out[order[p]] = Rect {
                    x,
                    y: rem.y,
                    w,
                    h: thick,
                };
                x += w;
            }
            rem.y += thick;
            rem.h -= thick;
        } else {
            // Vertical strip on the left; items stacked downward.
            let mut y = rem.y;
            for (q, &a) in areas[pos..row_end].iter().enumerate() {
                let p = pos + q;
                let h = if last {
                    (rem.y + rem.h - y).max(0.0)
                } else {
                    a / thick
                };
                out[order[p]] = Rect {
                    x: rem.x,
                    y,
                    w: thick,
                    h,
                };
                y += h;
            }
            rem.x += thick;
            rem.w -= thick;
        }
        pos = row_end;
    }
    if gap > 0.0 {
        for r in out.iter_mut() {
            *r = r.inset(gap / 2.0);
        }
    }
    out
}
