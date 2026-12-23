//! Shared test helpers for the CPU dial modules (split out of `mod.rs` to
//! keep it under the T24 500-line file-size gate).

use crate::anim::{FadeOut, HEADLESS_TICK_MS};

use super::CpuAnims;

/// Fade-clock array with nothing flagged (every slot fully visible).
pub(super) fn no_fades(n: usize) -> Vec<FadeOut> {
    vec![FadeOut::new(); n]
}

/// Drive `anims` with `pushes` synthetic samples on the deterministic
/// headless tick (ms per push), returning the clock value after the run.
pub(super) fn push_preseeded(anims: &mut CpuAnims, pushes: usize) -> u64 {
    let zeroed = ott_core::SystemSnapshot::zeroed().cpu;
    for p in 0..pushes {
        anims.on_push(p, &zeroed, p as u64 * HEADLESS_TICK_MS);
    }
    pushes as u64 * HEADLESS_TICK_MS
}
