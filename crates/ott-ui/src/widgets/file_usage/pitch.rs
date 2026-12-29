//! QW8b/N7 line-budget split: the ledger's even-pitch row grammar (FUP3:
//! the compact 30px rhythm stretched at most to 34px to fill short panes —
//! the old 46..62px band read as loose empty bands beside the dense viz).
//! Moved out of [`super::ledger`], re-exported there.

/// The natural row pitch (px): the compact single-line ledger rhythm.
pub const ROW_PITCH_MIN: f32 = 30.0;
/// The stretched cap (px): a short list fills the pane up to here and no
/// further — past it the rows would blur into empty bands.
pub const ROW_PITCH_MAX: f32 = 34.0;

/// The even row pitch for `rows` rows in `visible` px: the fixed
/// [`ROW_PITCH_MIN`], stretched (capped at [`ROW_PITCH_MAX`]) while the
/// viewport carries slack so a short list fills the pane without a dead
/// band; an overflowing list keeps the floor and reaches its tail rows by
/// scrolling (the FU5 scroll list — never a truncation note).
pub fn ledger_pitch(visible: f32, rows: usize) -> f32 {
    if rows == 0 || visible <= 0.0 {
        return ROW_PITCH_MIN;
    }
    (visible / rows as f32).clamp(ROW_PITCH_MIN, ROW_PITCH_MAX)
}
