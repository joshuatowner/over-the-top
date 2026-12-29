//! DD1 status-chip grammar — the [`SmartHealth`] treatment (label +
//! frame ink + LED dot) shared by the hero band, the ledger's `SMART
//! STATUS` row and the shell (line-budget sibling of [`super::hero`]).
//!
//! `GOOD` white filled, `CAUTION` `#9A9A9A` (a story exists, back up
//! now), `FAILING` [`theme::ERROR`] frame + LED with white ink (the only
//! red, E10 §2), `UNAVAILABLE` the dim hollow-LED chip (never an empty
//! hole, E10 §5 rule 1).

use eframe::egui::Color32;
use ott_core::SmartHealth;

use crate::theme;

/// The chip's visual treatment: frame + label ink, and the LED dot
/// color (`None` = the hollow LED the r2 reserves for
/// [`SmartHealth::Unavailable`] — no story, no filled indicator).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeroChipStyle {
    /// Chip frame stroke color.
    pub frame: Color32,
    /// Label ink color.
    pub ink: Color32,
    /// Filled LED color; `None` paints the hollow LED.
    pub led: Option<Color32>,
}

/// The status chip: label + P0.1-aligned treatment — `GOOD` white filled,
/// `CAUTION` `#9A9A9A` (a story exists, back up now), `FAILING`
/// [`theme::ERROR`] frame + LED with white ink (the only red), `UNAVAILABLE`
/// the dim hollow-LED chip (never an empty hole, E10 §5 rule 1).
pub fn hero_chip(status: &SmartHealth) -> (String, HeroChipStyle) {
    match status {
        SmartHealth::Good => (
            "GOOD".to_owned(),
            HeroChipStyle {
                frame: theme::PRIMARY,
                ink: theme::PRIMARY,
                led: Some(theme::PRIMARY),
            },
        ),
        SmartHealth::Caution => (
            "CAUTION".to_owned(),
            HeroChipStyle {
                frame: theme::INK_SUB,
                ink: theme::INK_SUB,
                led: Some(theme::INK_SUB),
            },
        ),
        SmartHealth::Failing => (
            "FAILING".to_owned(),
            HeroChipStyle {
                frame: theme::ERROR,
                ink: theme::PRIMARY,
                led: Some(theme::ERROR),
            },
        ),
        SmartHealth::Unavailable(_) => (
            "UNAVAILABLE".to_owned(),
            HeroChipStyle {
                frame: theme::INK_SUB,
                ink: theme::INK_SUB,
                led: None,
            },
        ),
    }
}
