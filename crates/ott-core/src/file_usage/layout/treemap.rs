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

/// FU4 nested treemap input node: a container value plus its own sized
/// children, recursively (the UI projects its arena tree onto this; the
/// solver never sees names, indices or pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct NestedGroup {
    /// Container value (area ∝ this within its parent band).
    pub value: f64,
    /// The container's sized children, size-descending (empty = leaf).
    pub children: Vec<NestedGroup>,
}

/// One laid tile mirroring a [`NestedGroup`]: the container rect plus the
/// children's tiles (index-aligned with the group's children; an empty
/// `kids` means the container stays flat).
#[derive(Debug, Clone, PartialEq)]
pub struct NestedTile {
    /// The container rect.
    pub rect: Rect,
    /// The children's tiles, index-aligned with the group's children.
    pub kids: Vec<NestedTile>,
}

/// FU4 nested-layout knobs — the pixel decisions the UI owns, so the
/// solver stays pure geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NestedOpts {
    /// Height of the container title strip reserved above its children.
    pub header: f64,
    /// Minimum container width to nest at all (narrower stays flat).
    pub min_w: f64,
    /// Minimum body height below the header strip to nest (shorter stays
    /// flat). Together the two guards **are** the micro-sliver defence: a
    /// container too small to host readable children never subdivides into
    /// slivers — it simply stays a flat cell.
    pub min_body_h: f64,
}

/// FU4 nested treemap: [`squarified_treemap`] over the group values, then
/// every group that can host readable children reserves an `opts.header`
/// strip and squarifies its children into the body below, recursively to
/// `depth` levels (level 1 = the roots; `depth == 1` tiles flat). Containers
/// that fail the [`NestedOpts`] guard — or sit at the depth limit — stay
/// flat (`kids` empty), so degenerate micro-slivers are refused at every
/// level; non-positive child values still degrade to zero-area rects via
/// the base solver.
pub fn nested_treemap(
    groups: &[NestedGroup],
    rect: Rect,
    opts: NestedOpts,
    gap: f64,
    depth: usize,
) -> Vec<NestedTile> {
    let values: Vec<f64> = groups.iter().map(|g| g.value).collect();
    let roots = squarified_treemap(&values, rect, gap);
    groups
        .iter()
        .zip(roots)
        .map(|(g, r)| NestedTile {
            rect: r,
            kids: nest_children(g, r, opts, gap, depth.saturating_sub(1)),
        })
        .collect()
}

/// One container's children pass: flat unless children exist, depth
/// remains, and the rect clears the [`NestedOpts`] guard.
fn nest_children(
    g: &NestedGroup,
    r: Rect,
    opts: NestedOpts,
    gap: f64,
    depth: usize,
) -> Vec<NestedTile> {
    let flat = depth == 0
        || g.children.is_empty()
        || r.w < opts.min_w
        || r.h - opts.header < opts.min_body_h;
    if flat {
        return Vec::new();
    }
    let body = Rect {
        x: r.x,
        y: r.y + opts.header,
        w: r.w,
        h: r.h - opts.header,
    };
    nested_treemap(&g.children, body, opts, gap, depth)
}
