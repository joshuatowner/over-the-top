//! Center readout (SPEC §3.2 / §5.1 / v1 `CpuUsageOverall`): the integer
//! overall usage in 30px Exo Light (`.cpu-overall`) above the 12px Exo Bold
//! `CPU` title (`.cpu-title`), at v1's `(cx, cy-5)` / `(cx, cy+20)` viewBox
//! offsets scaled with the dial.

use eframe::egui::{self, accesskit, FontId, Painter, Pos2, Vec2};

use crate::theme;

use super::VIEWBOX_RADIUS;

/// v1 `.cpu-overall` number: 30px Exo Light (weight 300), centered at
/// `(cx, cy - 5)` in the 300-unit viewBox (`dominant-baseline: central`).
const READOUT_NUMBER_SIZE_VIEWBOX: f32 = 30.0;
const READOUT_NUMBER_Y_VIEWBOX: f32 = -5.0;
/// v1 `.cpu-title` label: 12px Exo Bold (weight 600), centered at
/// `(cx, cy + 20)` beneath the number.
const READOUT_LABEL_SIZE_VIEWBOX: f32 = 12.0;
const READOUT_LABEL_Y_VIEWBOX: f32 = 20.0;
/// The v1 `.cpu-title` text — the dial's only label run.
const READOUT_LABEL: &str = "CPU";

/// The center readout: integer overall usage + `CPU` title (SPEC §5.1).
#[derive(Debug, Clone)]
pub struct CenterReadout {
    /// Integer overall usage (`toFixed(0)` — no `%` glyph in v1).
    pub number: String,
    /// Number center offset from the dial center (scaled viewBox units,
    /// `Align2::CENTER_CENTER` places the text block on it).
    pub number_offset: Vec2,
    /// 30px Exo Light font for the number, scaled with the dial.
    pub number_font: FontId,
    /// The `CPU` title label.
    pub label: String,
    /// Label center offset from the dial center (scaled viewBox units).
    pub label_offset: Vec2,
    /// 12px Exo Bold font for the label, scaled with the dial.
    pub label_font: FontId,
}

/// Build the center readout for an overall usage fraction (0.0..=1.0) at
/// dial radius `r` (SPEC §5.1 / v1 `CpuUsageOverall`): the integer usage in
/// 30px Exo Light at `(cx, cy - 5)` and the `CPU` title in 12px Exo Bold at
/// `(cx, cy + 20)`, both centered. Offsets and font sizes scale with the
/// dial (`r / 145`, the v1 viewBox ratio) so proportions hold at any widget
/// size; out-of-range and non-finite samples clamp/degrade to `0`/`100`.
pub fn center_readout(r: f32, overall: f32) -> CenterReadout {
    let scale = r / VIEWBOX_RADIUS;
    let pct = if overall.is_finite() {
        (overall * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    CenterReadout {
        number: format!("{pct:.0}"),
        number_offset: Vec2::new(0.0, READOUT_NUMBER_Y_VIEWBOX * scale),
        number_font: theme::exo_light(READOUT_NUMBER_SIZE_VIEWBOX * scale),
        label: READOUT_LABEL.to_owned(),
        label_offset: Vec2::new(0.0, READOUT_LABEL_Y_VIEWBOX * scale),
        label_font: theme::exo_bold(READOUT_LABEL_SIZE_VIEWBOX * scale),
    }
}

/// Center readout (SPEC §5.1 / v1 `CpuUsageOverall`): the integer overall
/// usage in 30px Exo Light at `(cx, cy - 5)` and the `CPU` title in 12px Exo
/// Bold at `(cx, cy + 20)` — both centered, both `PRIMARY` white, breathing
/// inside the `0.3r` temp orbit. Each run is registered as an
/// `accesskit::Role::Label` node (egui painter text never reaches the widget
/// tree on its own — T4 API note).
pub(super) fn paint_readout(
    ctx: &egui::Context,
    painter: &Painter,
    center: Pos2,
    radius: f32,
    snapshot: &ott_core::CpuSnapshot,
) {
    let readout = center_readout(radius, snapshot.overall);

    readout_text_run(
        ctx,
        painter,
        center + readout.number_offset,
        &readout.number,
        readout.number_font,
    );
    readout_text_run(
        ctx,
        painter,
        center + readout.label_offset,
        &readout.label,
        readout.label_font,
    );
}

/// Paint one centered readout text run and register it as an accessibility
/// label node.
fn readout_text_run(ctx: &egui::Context, painter: &Painter, pos: Pos2, text: &str, font: FontId) {
    ctx.accesskit_node_builder(egui::Id::unique(("cpu_center_readout", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
    painter.text(pos, egui::Align2::CENTER_CENTER, text, font, theme::PRIMARY);
}

#[cfg(test)]
mod tests {
    use crate::widgets::cpu::temp::TEMP_ORBIT_FRACTION;

    use super::*;

    #[test]
    fn center_readout_matches_v1_typography_and_offsets() {
        // At the v1 viewBox scale (r = 145): 30px Exo Light integer at
        // (cx, cy - 5), 12px Exo Bold `CPU` at (cx, cy + 20), both centered.
        let readout = center_readout(VIEWBOX_RADIUS, 0.66);
        assert_eq!(readout.number, "66");
        assert_eq!(readout.label, "CPU");
        assert!(!readout.number.contains('%'), "v1 has no % glyph");
        assert!((readout.number_offset - Vec2::new(0.0, -5.0)).length() < 1e-4);
        assert!((readout.label_offset - Vec2::new(0.0, 20.0)).length() < 1e-4);
        assert!((readout.number_font.size - 30.0).abs() < 1e-4);
        assert!((readout.label_font.size - 12.0).abs() < 1e-4);
        assert_eq!(
            readout.number_font.family,
            egui::FontFamily::Name("Exo-Light".into())
        );
        assert_eq!(
            readout.label_font.family,
            egui::FontFamily::Name("Exo-Bold".into())
        );
    }

    #[test]
    fn center_readout_scales_with_the_dial_and_clamps() {
        // Offsets and font sizes scale with r/145 so proportions hold at any
        // widget size (standard dial r ≈ 133.4, ultrawide r ≈ 254).
        for r in [133.4f32, 254.0] {
            let scale = r / VIEWBOX_RADIUS;
            let readout = center_readout(r, 0.42);
            assert!((readout.number_offset.y - -5.0 * scale).abs() < 1e-4);
            assert!((readout.label_offset.y - 20.0 * scale).abs() < 1e-4);
            assert!((readout.number_font.size - 30.0 * scale).abs() < 1e-3);
            assert!((readout.label_font.size - 12.0 * scale).abs() < 1e-3);
            assert_eq!(readout.number, "42");
        }

        // Integer only (`toFixed(0)`); out-of-range and non-finite samples
        // clamp/degrade instead of panicking.
        assert_eq!(center_readout(133.4, 0.0).number, "0");
        assert_eq!(center_readout(133.4, 1.0).number, "100");
        assert_eq!(center_readout(133.4, 1.5).number, "100");
        assert_eq!(center_readout(133.4, -0.2).number, "0");
        assert_eq!(center_readout(133.4, f32::NAN).number, "0");
        assert_eq!(center_readout(133.4, f32::INFINITY).number, "0");
    }

    #[test]
    fn center_readout_stays_inside_the_temp_orbit() {
        // The readout must breathe inside the 0.3r temp orbit: the
        // number and label ink extents (≈ half the font size, a conservative
        // cap-height estimate) never cross the dot ring, and the two runs do
        // not overlap each other.
        let r = 133.4;
        let readout = center_readout(r, 0.66);
        let number_half = readout.number_font.size * 0.5;
        let label_half = readout.label_font.size * 0.5;
        let number_top = readout.number_offset.y - number_half;
        let number_bottom = readout.number_offset.y + number_half;
        let label_top = readout.label_offset.y - label_half;
        let label_bottom = readout.label_offset.y + label_half;

        assert!(number_top.abs() < TEMP_ORBIT_FRACTION * r);
        assert!(label_bottom < TEMP_ORBIT_FRACTION * r);
        assert!(number_bottom < label_top, "runs must not overlap");
    }
}
