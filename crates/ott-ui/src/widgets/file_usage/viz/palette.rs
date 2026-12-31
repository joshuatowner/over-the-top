//! FU3 Option A palette — the muted dark-HUD branch hues of the
//! `sunburst_a.png` redesign mock (`file_usage_redesign_mocks`): twelve
//! refined branch hues (S ≈ 30–38 %, never neon) cycled in ring-0
//! size-descending order, faded gently outward by ring depth, plus the
//! contrast-safe ink rule for the in-arc labels. This is the surface's
//! single approved colour exception to the monochrome HUD discipline —
//! the File Usage chrome, the ledger bars and every other view stay
//! strictly monochrome (and `#c40606` never fires here either).

use eframe::egui::Color32;

use crate::theme;

/// Option A branch hues in ring-0 (size-descending) order — the mock's
/// `BRANCH_HUES` table (projects … tmp), refined for the dark HUD.
pub const BRANCH_HUES: [Color32; 12] = [
    Color32::from_rgb(0x5E, 0x8F, 0x8B), // dusty teal
    Color32::from_rgb(0x6C, 0x87, 0xAE), // slate blue
    Color32::from_rgb(0xA9, 0x8F, 0x5F), // ochre
    Color32::from_rgb(0x7E, 0x9A, 0x72), // sage
    Color32::from_rgb(0xA8, 0x7F, 0x8C), // dusty rose
    Color32::from_rgb(0x7C, 0x88, 0x94), // steel
    Color32::from_rgb(0x8B, 0x7F, 0xA8), // muted violet
    Color32::from_rgb(0x6F, 0xA0, 0xA8), // muted cyan
    Color32::from_rgb(0xA8, 0x83, 0x6B), // clay
    Color32::from_rgb(0x94, 0x8E, 0x85), // warm grey
    Color32::from_rgb(0x8A, 0x94, 0x70), // moss
    Color32::from_rgb(0x7D, 0x82, 0x88), // ash
];

/// Per-ring luminance decay — ring 0 rides the full branch hue and each
/// outer ring fades (the mock's `RING_DECAY`; rings past the table hold
/// the deepest step).
pub const RING_DECAY: [f32; 5] = [1.00, 0.80, 0.64, 0.50, 0.38];

/// Q8 `"OTHER"` aggregate fill: the muted neutral gray of the wedge that
/// rolls up every thin sibling of one parent ring — hue-less by design (it
/// is a rollup, not a branch) and still inside the monochrome HUD family.
pub const OTHER_FILL: Color32 = Color32::from_rgb(0x45, 0x45, 0x45);

/// Relative-luminance floor above which the in-arc ink inverts to dark.
pub const INK_LUM_FLOOR: f32 = 0.42;

/// The branch hue for a ring-0 rank (cycling the table).
pub fn branch_hue(rank: usize) -> Color32 {
    BRANCH_HUES[rank % BRANCH_HUES.len()]
}

/// The fill of one arc: its branch hue faded by the ring's decay step.
pub fn ring_fill(branch: usize, ring: usize) -> Color32 {
    scale(
        branch_hue(branch),
        RING_DECAY[ring.min(RING_DECAY.len() - 1)],
    )
}

/// Multiply a colour's channels by `factor` (the mock's `scale`).
pub fn scale(c: Color32, factor: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * factor) as u8,
        (c.g() as f32 * factor) as u8,
        (c.b() as f32 * factor) as u8,
    )
}

/// Relative luminance (0..1) — the mock's `rel_lum`.
pub fn rel_lum(c: Color32) -> f32 {
    0.2126 * c.r() as f32 / 255.0 + 0.7152 * c.g() as f32 / 255.0 + 0.0722 * c.b() as f32 / 255.0
}

/// Contrast-safe ink for a fill: the dark chrome ink on light-ish fills,
/// white on the faded outer rings (the mock's `ink_on`).
pub fn ink_on(fill: Color32) -> Color32 {
    if rel_lum(fill) > INK_LUM_FLOOR {
        theme::BG
    } else {
        theme::PRIMARY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_hue_cycles_the_table() {
        assert_eq!(branch_hue(0), BRANCH_HUES[0]);
        assert_eq!(branch_hue(12), branch_hue(0));
        assert_eq!(branch_hue(13), branch_hue(1));
    }

    #[test]
    fn ring_fill_fades_monotonically_outward() {
        for branch in 0..14 {
            let mut prev = u32::MAX;
            for ring in 0..8 {
                let f = ring_fill(branch, ring);
                let sum = f.r() as u32 + f.g() as u32 + f.b() as u32;
                assert!(sum <= prev, "ring {ring} of branch {branch} brightened");
                prev = sum;
            }
        }
    }

    #[test]
    fn rings_past_the_decay_table_hold_the_deepest_step() {
        assert_eq!(ring_fill(0, 4), ring_fill(0, 99));
    }

    #[test]
    fn ink_on_inverts_above_the_luminance_floor() {
        // The ring-0 ochre rides light-ish ink; the deepest fade goes white.
        assert_eq!(ink_on(ring_fill(2, 0)), theme::BG);
        assert_eq!(ink_on(ring_fill(0, 4)), theme::PRIMARY);
    }
}
