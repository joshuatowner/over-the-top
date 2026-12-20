//! Over-the-Top monochrome HUD theme: the exact v1 palette (`SPEC.md` §3.1),
//! bundled Exo typography (§3.2), and matching borderless `egui::Visuals`.
//!
//! The v1 modern theme is white-on-charcoal: `#242424` background, pure
//! `#FFFFFF` foreground, and gray guide tones only. There are **no** color
//! accents — the pastel hues from earlier drafts are forbidden.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals,
};

// ---------------------------------------------------------------------------
// Palette (SPEC §3.1, derived from v1 `scss/theme/modern/main.scss`)
// ---------------------------------------------------------------------------

/// Window/body/annulus-separator background `#242424` (v1 `$background`).
pub const BG: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
/// Primary foreground `#FFFFFF` (v1 `$primary`): strokes, bars, labels.
pub const PRIMARY: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Divider/hairline `#444444` (v1 `$secondary`); also the dot-lattice tone.
pub const SECONDARY: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);
/// Reserved feature background `#333333` (v1 config `featureBackground`).
pub const FEATURE_BG: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// CPU divider `#808080` (v1 `.cpu-divider` / history inner background).
pub const CPU_DIVIDER: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
/// Primary guide `#4D4D4D`: inactive speed bar, outer compass guides.
pub const GUIDE_PRIMARY: Color32 = Color32::from_rgb(0x4D, 0x4D, 0x4D);
/// Secondary guide `#333333`: compass minor ticks, history guide circles.
pub const GUIDE_SECONDARY: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Tertiary guide `#2B2B2B` (v1 `.guide-tertiary`).
pub const GUIDE_TERTIARY: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
/// Memory grid free-cell fill `rgb(50,50,50)` (grey-white gradient stop 0).
pub const FREE_CELL: Color32 = Color32::from_rgb(50, 50, 50);
/// Memory grid fully-used cell fill — the `PRIMARY` white tier.
pub const USED_CELL: Color32 = PRIMARY;
/// Memory grid buff/cache cell fill `rgb(150,150,150)` (SPEC §5.2: the
/// mid-gray tier, distinctly dimmer than the active white tier).
pub const BUFF_CACHE: Color32 = Color32::from_rgb(150, 150, 150);
/// Hot-temperature dot at ≥100°C `#FF0000` (white→red lerp over 80–100°C).
pub const TEMP_HOT: Color32 = Color32::from_rgb(0xFF, 0x00, 0x00);

// ---------------------------------------------------------------------------
// Exo typography (SPEC §3.2) — bundled from v1 `resources/fonts/exo/static/`
// ---------------------------------------------------------------------------

/// Exo Regular (weight 400) — the default proportional face.
const EXO_REGULAR: &[u8] = include_bytes!("../fonts/Exo-Regular.ttf");
/// Exo Light (weight 300) — center CPU number (`.cpu-overall`).
const EXO_LIGHT: &[u8] = include_bytes!("../fonts/Exo-Light.ttf");
/// Exo Medium (weight 500).
const EXO_MEDIUM: &[u8] = include_bytes!("../fonts/Exo-Medium.ttf");
/// Exo Bold (weight 600) — `CPU` / `MEMORY` titles.
const EXO_BOLD: &[u8] = include_bytes!("../fonts/Exo-Bold.ttf");

/// Each bundled Exo weight as a (named family, font bytes) pair.
const EXO_WEIGHTS: [(&str, &[u8]); 4] = [
    ("Exo", EXO_REGULAR),
    ("Exo-Light", EXO_LIGHT),
    ("Exo-Medium", EXO_MEDIUM),
    ("Exo-Bold", EXO_BOLD),
];

/// Exo Regular (400) at `size` — the default proportional weight.
pub fn exo(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Exo".into()))
}

/// Exo Light (300) at `size` — center CPU number (SPEC §3.2).
pub fn exo_light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Exo-Light".into()))
}

/// Exo Medium (500) at `size`.
pub fn exo_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Exo-Medium".into()))
}

/// Exo Bold (600) at `size` — widget titles (`CPU`, `MEMORY`).
pub fn exo_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Exo-Bold".into()))
}

/// Build the Over-the-Top [`FontDefinitions`]: the four Exo weights as named
/// families, with Exo Regular first in the proportional fallback chain
/// (Ubuntu-Light and the egui icon font remain as glyph fallbacks).
pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    for (name, bytes) in EXO_WEIGHTS {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        // `FontFamily::Name(..)` resolves through the families map.
        fonts
            .families
            .insert(FontFamily::Name(name.into()), vec![name.to_owned()]);
    }

    // Exo Regular becomes the default proportional face; the other weights
    // follow as fallbacks so proportional text always renders in Exo.
    let proportional = fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("default fonts provide a proportional family");
    proportional.insert(0, "Exo".to_owned());
    for name in ["Exo-Light", "Exo-Medium", "Exo-Bold"] {
        proportional.push(name.to_owned());
    }

    fonts
}

/// Build the Over-the-Top monochrome [`Visuals`]: charcoal surfaces, white
/// foreground, no borders or rounded corners (borderless v1 HUD, §3.3).
pub fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.faint_bg_color = BG;
    visuals.extreme_bg_color = BG;
    visuals.selection.bg_fill = PRIMARY;
    visuals.hyperlink_color = PRIMARY;
    visuals.widgets.noninteractive.bg_fill = BG;
    visuals.widgets.noninteractive.weak_bg_fill = BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.bg_fill = BG;
    visuals.widgets.inactive.weak_bg_fill = BG;
    visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;
    visuals.widgets.hovered.bg_fill = BG;
    visuals.widgets.active.bg_fill = BG;
    visuals.widgets.open.bg_fill = BG;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, PRIMARY);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, PRIMARY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, PRIMARY);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, PRIMARY);
    visuals.override_text_color = Some(PRIMARY);
    visuals
}

/// Install the Over-the-Top theme (Exo fonts + monochrome visuals) into an
/// egui context.
pub fn install(cc: &eframe::CreationContext<'_>) {
    cc.egui_ctx.set_fonts(font_definitions());
    cc.egui_ctx.set_visuals(visuals());
}
