//! Over-the-Top monochrome HUD theme (SPEC §3.1–§3.2): the exact v1 palette,
//! bundled Exo typography, and matching borderless `egui::Visuals`.
//! White-on-charcoal only — no color accents.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals,
};

/// Window/body/annulus-separator background `#242424` (v1 `$background`).
pub const BG: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
/// Primary foreground `#FFFFFF` (v1 `$primary`): strokes, bars, labels.
pub const PRIMARY: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Divider/hairline `#444444` (v1 `$secondary`); also the dot-lattice tone.
pub const SECONDARY: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);
/// Reserved feature background `#333333` (v1 config `featureBackground`).
pub const FEATURE_BG: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Raised card fill `#2C2C2C` (v0134 Badge 5): the sysinfo hero card's
/// slightly-lighter monochrome surface over the `#242424` canvas — the fill
/// replaces a harsh outline (the C2 corner brackets pin the card instead).
pub const CARD_RAISED: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2C);
/// Selected-surface card fill `#282828` (A1 mock): the selected space-map
/// tile and the Selected Partition Inspector share this fill over the
/// `#242424` canvas — the tab-merge reads as one continuous surface.
pub const CARD_SELECTED: Color32 = Color32::from_rgb(0x28, 0x28, 0x28);
/// CPU divider `#808080` (v1 `.cpu-divider` / history inner background).
pub const CPU_DIVIDER: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
/// Primary guide `#4D4D4D`: inactive speed bar, outer compass guides.
pub const GUIDE_PRIMARY: Color32 = Color32::from_rgb(0x4D, 0x4D, 0x4D);
/// Secondary guide `#333333`: compass minor ticks, history guide circles.
pub const GUIDE_SECONDARY: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Tertiary guide `#2B2B2B` (v1 `.guide-tertiary`).
pub const GUIDE_TERTIARY: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
/// Tier-separator hairline `#333333` (R3/C3: the swap tier's crisp 1px
/// separator inside the Memory widget — quieter than the `#4D4D4D` tag rules).
pub const HAIRLINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Memory grid free-cell fill `rgb(50,50,50)` (grey-white gradient stop 0).
pub const FREE_CELL: Color32 = Color32::from_rgb(50, 50, 50);
/// Memory grid fully-used cell fill — the `PRIMARY` white tier.
pub const USED_CELL: Color32 = PRIMARY;
/// Hot-temperature dot at ≥100°C `#FF0000` (white→red lerp over 80–100°C).
pub const TEMP_HOT: Color32 = Color32::from_rgb(0xFF, 0x00, 0x00);
/// Error fill `#c40606` (v1 `$error`, `.network-hexagon-error` status badges).
pub const ERROR: Color32 = Color32::from_rgb(0xC4, 0x06, 0x06);

// ── Ink luminance hierarchy (R1) ─────────────────────────────────────────
// Live data stays `INK_PRIMARY`; section/column headers and unit labels step
// down to `INK_SUB`; `INK_DIM` is reserved for the faintest secondary chrome.
/// Primary ink `#FFFFFF`: live data values (the `PRIMARY` tier).
pub const INK_PRIMARY: Color32 = PRIMARY;
/// Secondary ink `#9A9A9A`: section headers, column headers, unit labels.
pub const INK_SUB: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
/// Dimmest ink `#5C5C5C`: quiet secondary chrome.
pub const INK_DIM: Color32 = Color32::from_rgb(0x5C, 0x5C, 0x5C);
/// Drafting-bracket chrome `#B5B5B5` (C2 framing study grammar 01): one step
/// above the ink ramp so the corner brackets read as section framing, never
/// as data or headers.
pub const BRACKET: Color32 = Color32::from_rgb(0xB5, 0xB5, 0xB5);

// ── Corner discipline (P0.1 sharp HUD grammar) ────────────────────────────
// The v3 HUD is rectilinear drafting-table chrome: panels, bars, toggles
// and chips stay dead sharp, and nothing anywhere may exceed the 2px soft
// cap. The rounded pill/card grammar from early v3 explorations (rx 3–13)
// is retired — `widgets::detail_shell`'s segmented toggle replaces it for
// mode switching.
/// Default corner radius for all HUD chrome: dead sharp (0px). Panels,
/// bars, segmented toggles and frames all paint with this.
pub const RADIUS_SHARP: f32 = 0.0;
/// Hard upper bound for any corner radius in the HUD (2px). Annunciator
/// chips may soften up to here; nothing may exceed it.
pub const RADIUS_MAX: f32 = 2.0;

/// Bundled last-resort fallbacks for the named Exo families (egui defaults):
/// the Exo subset lacks arrows (`↗`), Ubuntu-Light lacks them too — Hack
/// closes the chain instead of tofu.
const EXO_FALLBACKS: [&str; 2] = ["Ubuntu-Light", "Hack"];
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

// ── Shared type scale (Q3) ────────────────────────────────────────────────
// One rolled scale for the whole HUD so every widget reads as a single
// instrument: each step owns exactly one role, and widget files reference
// these constants instead of carrying private per-widget sizes. The CPU
// dial's readout number (30) and label/speed captions (12) live in the
// dial's viewBox and scale with the live radius — they track the instrument,
// not the screen scale, and stay outside this ramp.
/// Micro-caps `8px`: network legend captions and hint chips.
pub const CAP_SIZE: f32 = 8.0;
/// Dense micro value line `10px`: legend rate values and the `ESC` hint.
pub const MICRO_SIZE: f32 = 10.0;
/// Framing section tag + live stat `11px` (C2 grammar 02).
pub const TAG_SIZE: f32 = 11.0;
/// Secondary label / body `12px`: settings & sysinfo text, meta lines,
/// interface names.
pub const LABEL_SIZE: f32 = 12.0;
/// Panel & shell titles `14px` (bold): detail shells, settings sections,
/// the blob hover label.
pub const TITLE_SIZE: f32 = 14.0;
/// Primary data `15px`: list rows, column headers, the GPU header values.
pub const VALUE_SIZE: f32 = 15.0;
/// Hero `20px`: PING/WEB badge titles and hex value labels.
pub const HERO_SIZE: f32 = 20.0;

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
        // `FontFamily::Name(..)` resolves through the families map. The
        // Exo subset lacks arrows (`↗` U+2197 in the S2 `SMART ↗`
        // micro-link) and Ubuntu-Light lacks them too, so Hack closes the
        // chain (tofu/panic otherwise under egui_kittest).
        let mut chain = vec![name.to_owned()];
        chain.extend(EXO_FALLBACKS.iter().map(|f| (*f).to_owned()));
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }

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
///
/// SH5: also records the live render-target color format for the
/// off-by-default `gpu-shaders` SDF pipeline (the live swapchain is often
/// `Bgra8Unorm`, the offscreen parity harness `Rgba8Unorm` — see
/// `widgets/gpu_shaders/pipeline.rs`). This is the one per-construction
/// context seam shared by every `OverTheTopApp` constructor; `app/mod.rs`
/// sits at the 500-line file-length gate, so the call lives here.
pub fn install(cc: &eframe::CreationContext<'_>) {
    cc.egui_ctx.set_fonts(font_definitions());
    cc.egui_ctx.set_visuals(visuals());
    #[cfg(feature = "gpu-shaders")]
    crate::widgets::gpu_shaders::pipeline::record_target_format(cc);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Q3: the shared type scale is strictly monotonic and pinned — every
    /// widget font references these steps, so any per-widget drift fails
    /// here first.
    #[test]
    fn type_scale_is_monotonic_and_pinned() {
        let scale = [
            CAP_SIZE, MICRO_SIZE, TAG_SIZE, LABEL_SIZE, TITLE_SIZE, VALUE_SIZE, HERO_SIZE,
        ];
        for pair in scale.windows(2) {
            assert!(pair[0] < pair[1], "type scale not monotonic: {scale:?}");
        }
        assert_eq!(scale, [8.0, 10.0, 11.0, 12.0, 14.0, 15.0, 20.0]);
    }

    /// P0.1: the sharp HUD corner discipline is pinned — the default is
    /// dead sharp and no chrome may round past the 2px cap.
    #[test]
    fn corner_discipline_is_pinned() {
        // Pinned values imply the discipline: sharp default (0px) ≤ cap (2px).
        assert_eq!(RADIUS_SHARP, 0.0);
        assert_eq!(RADIUS_MAX, 2.0);
    }

    /// Q7: the approximate-numeric prefix `∼` (U+223C, the vertically
    /// centered math tilde) must resolve through every named Exo family's
    /// fallback chain — Exo's ASCII `~` rides raised near cap height, so
    /// the scan/volume readouts (`∼64%`, `∼185.2 GB`) paint `∼` instead,
    /// and Hack closes the chain (Exo and Ubuntu-Light lack the glyph).
    /// Every such readout paints with a named Exo family, never the
    /// proportional one. A font swap that drops it would silently tofu the
    /// readouts, so its presence is pinned here — and Exo ALONE must not
    /// carry it, proving the fallback chain is load-bearing.
    #[test]
    fn approximation_tilde_resolves_through_the_exo_chains() {
        let ctx = eframe::egui::Context::default();
        ctx.set_fonts(font_definitions());
        for (name, _) in EXO_WEIGHTS {
            let font_id = FontId::new(LABEL_SIZE, FontFamily::Name((*name).into()));
            assert!(
                ctx.fonts_mut(|fonts| fonts.has_glyph(&font_id, '∼')),
                "U+223C must resolve through the {name} chain"
            );
        }
        // Exo alone lacks U+223C — the Hack fallback is what resolves it.
        let mut solo = FontDefinitions::default();
        solo.font_data.insert(
            "SoloExo".to_owned(),
            Arc::new(FontData::from_static(EXO_REGULAR)),
        );
        solo.families.insert(
            FontFamily::Name("SoloExo".into()),
            vec!["SoloExo".to_owned()],
        );
        let solo_ctx = eframe::egui::Context::default();
        solo_ctx.set_fonts(solo);
        let solo_font = FontId::new(LABEL_SIZE, FontFamily::Name("SoloExo".into()));
        assert!(
            !solo_ctx.fonts_mut(|fonts| fonts.has_glyph(&solo_font, '∼')),
            "Exo alone must not carry U+223C — the fallback chain does the work"
        );
    }
}
