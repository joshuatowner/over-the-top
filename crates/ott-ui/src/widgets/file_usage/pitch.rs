//! QW8b/N7 line-budget split: the ledger's slack-absorbing row-pitch seam
//! (the M4 ladder / sysinfo inventory stretch grammar applied to the FU
//! ledger column). Moved out of [`super::ledger`], re-exported there.

use super::ledger::ROW_PITCH;

/// QW8b/N7: extra pitch the ledger may stretch to absorb column slack — a
/// short child list no longer leaves a ~90px dead band between the SUM
/// footnote and the pinned footer.
pub const ROW_PITCH_SLACK: f32 = 12.0;

/// QW8b/N7: the row pitch for `rows` rows in `top..floor` — the natural
/// [`ROW_PITCH`], stretched (capped at [`ROW_PITCH_SLACK`]) when the column
/// carries slack so the ledger fills down to its footnotes; an overflowing
/// list keeps the natural pitch and clips at the floor as before.
pub fn row_pitch(top: f32, floor: f32, rows: usize) -> f32 {
    let avail = floor - top;
    if rows == 0 || avail <= rows as f32 * ROW_PITCH {
        return ROW_PITCH;
    }
    ROW_PITCH + ((avail / rows as f32) - ROW_PITCH).min(ROW_PITCH_SLACK)
}
