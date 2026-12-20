//! GPU/VRAM widget (T34): v1 `src/ts/ui/gpu/**` — a `.memory-info`-style
//! header (bold `GPU` + binary `used / total`) over a strip of 2px vertical
//! VRAM bars on a 10px pitch. Each bar is filled through v1's
//! `GREY_WHITE_GRADIENT` (`rgb(50,50,50)` → `#FFFFFF`) by its own usage
//! fraction; bars fill left-to-right with a fractional edge bar (v1
//! `vrambars/index.tsx`). Ultra-wide row layout only (v1 `engine/row.tsx`).

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Pos2, Rect, Vec2};
use ott_core::GpuSnapshot;

use crate::{format, theme, widgets::memory};

/// Bar edge width in px (v1 `barSize = 2`).
pub const BAR_WIDTH: f32 = 2.0;
/// Distance between bar origins in px (v1 `barSpacing = 10`).
pub const BAR_SPACING: f32 = 10.0;
/// Header row height in px (shared with the memory widget's `.memory-info`).
const HEADER_HEIGHT: f32 = 20.0;
/// Side margins of the header row (v1 SCSS: 6px per side).
const HEADER_SIDE_MARGIN: f32 = 6.0;
/// v1 `.memory-info` base font size: 15px Exo (bold title, regular value).
const HEADER_FONT_SIZE: f32 = 15.0;
/// §4.2 content inset (v1 `Widget.getContentSize`): the widget draws inside
/// the pixel rect minus 20px width / 24px height.
const CONTENT_INSET: Vec2 = Vec2::new(20.0, 24.0);

/// v1 `GpuVRamBars` bar layout: `count = floor(width / barSpacing)` bars
/// evenly spread over `count + 1` divisions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarGeometry {
    /// Number of bars that fit.
    pub count: usize,
    /// Center-to-center spacing: `width / (count + 1)`.
    pub spacing: f32,
    /// Bar edge width (v1 `barSize`).
    pub width: f32,
}

/// Bar layout for a strip of `width` px (v1 `vrambars/index.tsx`).
pub fn bar_geometry(width: f32) -> BarGeometry {
    let count = (width / BAR_SPACING).floor().max(0.0) as usize;
    BarGeometry {
        count,
        spacing: width / (count as f32 + 1.0),
        width: BAR_WIDTH,
    }
}

/// Per-bar usage fractions — v1's sequential fill: `usage * count` units are
/// handed left-to-right, each bar taking up to 1.0, so the edge bar carries
/// the fractional remainder.
pub fn bar_usages(count: usize, usage: f32) -> Vec<f32> {
    let mut remaining = usage.clamp(0.0, 1.0) * count as f32;
    (0..count)
        .map(|_| {
            let value = remaining.clamp(0.0, 1.0);
            remaining -= value;
            value
        })
        .collect()
}

/// Paint the GPU/VRAM widget into `rect`. `None` renders v1's pre-first-update
/// state: the full gray bar strip with no header (v1 `label.tsx` hides the
/// header until both VRAM values arrive).
pub fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    snapshot: Option<&GpuSnapshot>,
) {
    let content = Rect::from_min_size(
        rect.min + CONTENT_INSET * 0.5,
        (rect.size() - CONTENT_INSET).max(Vec2::ZERO),
    );
    let usage = snapshot
        .map(|gpu| {
            (gpu.vram_used_bytes as f32 / gpu.vram_total_bytes.max(1) as f32).clamp(0.0, 1.0)
        })
        .unwrap_or(0.0);

    // Header row (v1 `GpuGraphLabel`): bold `GPU` left, binary `used / total`
    // right — hidden until the first sample arrives. Both registered as
    // accessibility label nodes (painter text never reaches the tree alone).
    if let Some(gpu) = snapshot {
        let title = "GPU".to_string();
        let values = format::format_binary_bytes(gpu.vram_used_bytes)
            + " / "
            + &format::format_binary_bytes(gpu.vram_total_bytes);
        ctx.accesskit_node_builder(egui::Id::unique(("gpu_title", &title)), |node| {
            node.set_role(accesskit::Role::Label);
            node.set_label(&title);
        });
        ctx.accesskit_node_builder(egui::Id::unique(("gpu_values", &values)), |node| {
            node.set_role(accesskit::Role::Label);
            node.set_label(&values);
        });
        let header_cy = content.min.y + HEADER_HEIGHT * 0.5;
        painter.text(
            Pos2::new(content.min.x + HEADER_SIDE_MARGIN, header_cy),
            Align2::LEFT_CENTER,
            &title,
            theme::exo_bold(HEADER_FONT_SIZE),
            theme::PRIMARY,
        );
        painter.text(
            Pos2::new(content.max.x - HEADER_SIDE_MARGIN, header_cy),
            Align2::RIGHT_CENTER,
            &values,
            theme::exo(HEADER_FONT_SIZE),
            theme::PRIMARY,
        );
    }

    // Bar strip below the header; v1 reserves 10px of vertical margin around
    // the bars inside its svg, v2 fills the body so the 2-cell strip stays
    // visibly dense.
    let body_top = if snapshot.is_some() {
        content.min.y + HEADER_HEIGHT
    } else {
        content.min.y
    };
    let body = Rect::from_min_max(Pos2::new(content.min.x, body_top), content.max);
    let geo = bar_geometry(body.width());
    for (i, value) in bar_usages(geo.count, usage).iter().enumerate() {
        // v1: each bar is centered on `spacing * (i + 1)` with `barSize` width.
        let center_x = body.min.x + geo.spacing * (i as f32 + 1.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(center_x - geo.width * 0.5, body.min.y),
                Vec2::new(geo.width, body.height()),
            ),
            0.0,
            memory::cell_gradient_color(*value),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1 `GpuVRamBars`: `count = floor(w/10)`, `spacing = w/(count+1)`,
    /// 2px bars centered on `spacing * (i + 1)`.
    #[test]
    fn bar_geometry_matches_v1_formulas() {
        let geo = bar_geometry(830.0);
        assert_eq!(geo.count, 83);
        assert!((geo.spacing - 830.0 / 84.0).abs() < 1e-6);
        assert_eq!(geo.width, 2.0);
        // Degenerate widths fit nothing.
        assert_eq!(bar_geometry(9.9).count, 0);
        assert_eq!(bar_geometry(0.0).count, 0);
        // Exactly one pitch fits a single bar, centered.
        let geo = bar_geometry(10.0);
        assert_eq!(geo.count, 1);
        assert!((geo.spacing - 5.0).abs() < 1e-6);
    }

    /// v1's sequential fill: `usage * count` units handed left-to-right, each
    /// bar taking up to 1.0 (the edge bar carries the remainder).
    #[test]
    fn bar_usages_fill_sequentially_with_a_fractional_edge() {
        assert_eq!(bar_usages(4, 0.5), vec![1.0, 1.0, 0.0, 0.0]);
        assert_eq!(bar_usages(3, 0.5), vec![1.0, 0.5, 0.0]);
        assert_eq!(bar_usages(4, 1.0), vec![1.0; 4]);
        assert_eq!(bar_usages(4, 0.0), vec![0.0; 4]);
        // Out-of-range usage clamps (v1 clamps each bar to 0..=1).
        assert_eq!(bar_usages(2, 2.0), vec![1.0, 1.0]);
        assert_eq!(bar_usages(2, -1.0), vec![0.0, 0.0]);
        assert!(bar_usages(0, 0.5).is_empty());
    }

    /// Bars ride v1's grey-white gradient (shared with the memory grid):
    /// monochrome `rgb(50,50,50)` → `#FFFFFF`, zero pastel tones.
    #[test]
    fn bar_gradient_is_monochrome_grey_to_white() {
        use eframe::egui::Color32;
        assert_eq!(
            memory::cell_gradient_color(0.0),
            Color32::from_rgb(50, 50, 50)
        );
        assert_eq!(
            memory::cell_gradient_color(1.0),
            Color32::from_rgb(255, 255, 255)
        );
        let mid = memory::cell_gradient_color(0.5);
        assert!((140..=165).contains(&mid.r()), "mid lerp got {mid:?}");
    }
}
