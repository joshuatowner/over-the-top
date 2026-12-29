//! U3 Option A (v0133 W4) ink-grammar pins: the quiet land ink, the
//! preserved 2° mask + full dot size, and the 2-tier arc contrast — the
//! exact values the readability/contrast pass shipped (the study's opt_a
//! row, verbatim), so a later tweak can't silently drift the grammar.

use eframe::egui::Color32;

use crate::theme;

use super::{arc_style, mask, DOT_R, LAND_INK};

/// The land ink steps down to the study's quiet `#454545` tier (a step below
/// `INK_DIM`) while the dot radius and the 2° mask stay verbatim — the
/// embedded widget's crispness rides the full-size dots.
#[test]
fn land_ink_steps_down_but_the_mask_and_dots_stay_verbatim() {
    assert_eq!(LAND_INK, Color32::from_rgb(0x45, 0x45, 0x45));
    // Both inks are pure grays, so the red channel is the luminance.
    assert!(
        LAND_INK.r() < theme::INK_DIM.r(),
        "the land ink must be quieter than INK_DIM"
    );
    assert_eq!(DOT_R, 1.2, "the dot radius stays at the full size");
    assert_eq!(mask::STEP, 2.0, "the 2° land mask stays verbatim");
}

/// The 2-tier arc contrast: hovered/selected pure white at 2.4pt, unselected
/// active arcs soft white `#B8B8B8` at 1.6pt, filtered-out dim arcs the
/// quiet `#5C5C5C` at 1.0pt (dim-not-hide).
#[test]
fn arc_style_pins_the_two_tier_contrast() {
    assert_eq!(arc_style(true, true), (theme::PRIMARY, 2.4));
    assert_eq!(
        arc_style(true, false),
        (Color32::from_rgb(0xB8, 0xB8, 0xB8), 1.6)
    );
    assert_eq!(arc_style(false, false), (theme::INK_DIM, 1.0));
}
