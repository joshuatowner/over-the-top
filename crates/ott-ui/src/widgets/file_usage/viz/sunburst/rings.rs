//! FI3b line-budget split: the sunburst's ring-allocation machinery —
//! [`allocate`]'s recursive [`walk`] over the arena tree. Every ring
//! tiles its parent's WHOLE `size_bytes`: sized kid dirs + the bounded
//! loose-file ledger + the `<N> other files` tail, merged size-descending
//! under ONE comparator ([`super::files::ring_entries`]) — while [`Paint`],
//! the polar [`Geom`] frame, the Q8 gates and the painter grammar stay put
//! in [`super`] (the `ledger/rows` split's precedent).

use std::f64::consts::TAU;

use ott_core::sunburst_spans;

use crate::widgets::file_usage::FileUsageState;

use super::super::palette;
use super::{files, Aggregate, Geom, Paint, MIN_ARC, OTHER_IDX, OTHER_MIN_PX, OTHER_MIN_RAD};

/// Ring allocation over the arena tree: ring 0 = the current node's
/// sized kids + loose-file ledger + tail (FI3b) in one full turn; every
/// deeper ring subdivides its parent's arc by the θ ∝ v telescope, so a
/// childless node (or one at the depth limit) caps its span. Q8: thin
/// siblings collapse into ONE `"OTHER"` wedge — never unrolled.
pub fn allocate(state: &FileUsageState, g: &Geom, depth: usize) -> Vec<Paint> {
    let mut out = Vec::new();
    let root = Job {
        idx: state.current(),
        start: 0.0,
        span: TAU,
        ring: 0,
        branch: 0,
    };
    walk(state, g, depth, &root, &mut out);
    out
}

/// One node's allocation job: the wedge `[start, start + span)` its
/// entries land in at `ring`. `branch` is the ring-0 rank whose hue family
/// the subtree rides (ring 0's kids seed it with their own rank).
struct Job {
    idx: u32,
    start: f64,
    span: f64,
    ring: usize,
    branch: usize,
}

/// Q8: whether one sibling slice is too thin to draw on its own — its
/// outer-edge arc length falls below [`OTHER_MIN_PX`] at its own ring's
/// outer radius, or its angular span falls below [`OTHER_MIN_RAD`]. Such
/// siblings collapse into the ring's `"OTHER"` aggregate wedge instead.
fn is_tiny(start: f64, end: f64, own_outer: f64) -> bool {
    let span = end - start;
    span * own_outer < OTHER_MIN_PX || span < OTHER_MIN_RAD
}

/// The Q8 rollup's exact summed payload: the grouped siblings' member
/// count + bytes, the summed tiny angle, and the ring's whole sized
/// coverage (the tooltip's angle-faithful denominator).
#[derive(Default)]
struct Rollup {
    members: u32,
    bytes: u64,
    span: f64,
    total: u64,
}

/// One recursive ring pass: [`ring_wedges`] partitions + emits the ring's
/// kept wedges, then the rollup closes the parent's span with the EXACT
/// summed angle of the grouped siblings at the tail of what stayed,
/// area-honest in bytes too, with no sub-rings (Q8).
fn walk(state: &FileUsageState, g: &Geom, depth: usize, job: &Job, out: &mut Vec<Paint>) {
    if job.ring >= depth {
        return;
    }
    let (roll, start) = ring_wedges(state, g, depth, job, out);
    if roll.members > 0 {
        out.push(Paint {
            idx: OTHER_IDX,
            fill: palette::OTHER_FILL,
            ring: job.ring,
            inner: g.radii[job.ring] as f64,
            outer: g.radii[job.ring + 1] as f64,
            start,
            end: start + roll.span,
            aggregate: Some(Aggregate {
                members: roll.members,
                bytes: roll.bytes,
                total: roll.total,
            }),
            loose: None,
        });
    }
}

/// The ring's wedge pass (FI3b): partition the parent's scaled spans into
/// the kept wedges and the ONE rollup's exact stats ([`is_tiny`]; the tail
/// rolls in with its whole honest file count), emit each kept wedge, and
/// recurse into the kept kid dirs — file/tail wedges are non-drillable
/// leaves that never unroll. Returns the rollup payload + the angle its
/// wedge must close at (the kept tail, or the parent's own start).
fn ring_wedges(
    state: &FileUsageState,
    g: &Geom,
    depth: usize,
    job: &Job,
    out: &mut Vec<Paint>,
) -> (Rollup, f64) {
    let entries = files::ring_entries(state, job.idx);
    let bytes: Vec<u64> = entries.iter().map(|&(_, b)| b).collect();
    let vals: Vec<f64> = bytes.iter().map(|&v| v as f64).collect();
    let spans = sunburst_spans(&vals, MIN_ARC);
    let own_outer = g.radii[job.ring + 1] as f64;
    let mut kept: Vec<(usize, files::Entry, f64, f64)> = Vec::new();
    let mut roll = Rollup::default();
    let tail_count = state
        .node(job.idx)
        .map(|n| n.other_files_count)
        .unwrap_or(0);
    for (rank, (&(e, _), a)) in entries.iter().zip(&spans).enumerate() {
        let s = job.start + a.start / TAU * job.span;
        let t = job.start + a.end / TAU * job.span;
        if is_tiny(s, t, own_outer) {
            // The tail rolls in with its whole honest file count.
            roll.members += if e == files::Entry::Tail {
                tail_count as u32
            } else {
                1
            };
            roll.bytes += bytes[rank];
            roll.span += t - s;
        } else {
            kept.push((rank, e, s, t));
        }
    }
    roll.total = bytes.iter().sum();
    for &(rank, e, s, t) in &kept {
        let b = if job.ring == 0 { rank } else { job.branch };
        let hue = palette::ring_fill(b, job.ring);
        let (idx, fill, loose) = match e {
            files::Entry::Kid(k) => (k, hue, None),
            files::Entry::File(slot) => (job.idx, hue, Some(slot)),
            files::Entry::Tail => (job.idx, palette::OTHER_FILL, Some(files::TAIL_SLOT)),
        };
        out.push(Paint {
            idx,
            fill,
            ring: job.ring,
            inner: g.radii[job.ring] as f64,
            outer: g.radii[job.ring + 1] as f64,
            start: s,
            end: t,
            aggregate: None,
            loose,
        });
        if let files::Entry::Kid(k) = e {
            let kid = Job {
                idx: k,
                start: s,
                span: t - s,
                ring: job.ring + 1,
                branch: b,
            };
            walk(state, g, depth, &kid, out);
        }
    }
    let start = kept.last().map_or(job.start, |&(_, _, _, e)| e);
    (roll, start)
}
