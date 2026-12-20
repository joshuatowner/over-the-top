//! Disk partition list widget — v1 `disk/list/**` (`index.tsx` + `entry.tsx`,
//! styles in `scss/disk.scss`): bold `DISK / USAGE / CAPACITY / TYPE` legend
//! over a scrollable row list with `#444444` separators and `#AAA` rule.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::PartitionInfo;

use crate::{format, theme};

/// v1 body font size (`scss/disk.scss .disk-entry`: 15px).
const FONT_SIZE: f32 = 15.0;
/// 15px Exo text line box (rows wrap it in 8px padding + 1px rule).
const TEXT_HEIGHT: f32 = 18.0;
/// `.disk-entry` / `.disk-legend`: 8+8 padding + text + 1px border.
pub const ROW_HEIGHT: f32 = TEXT_HEIGHT + 16.0 + 1.0;
pub const LEGEND_HEIGHT: f32 = ROW_HEIGHT;
/// v1 grid `1fr 120px 100px 80px` (USAGE / CAPACITY / TYPE columns).
const USAGE_COL: f32 = 120.0;
const CAPACITY_COL: f32 = 100.0;
const TYPE_COL: f32 = 80.0;
/// `.disk-value { padding: 0 10px }`, `.disk-name { padding-left: 4px }`.
const VALUE_PAD_X: f32 = 10.0;
const NAME_PAD_X: f32 = 4.0;
/// Row separator `#444444` (v1 `.disk-entry` border-bottom).
const SEPARATOR: Color32 = theme::SECONDARY;
/// Legend underline `#AAA` (v1 `.disk-legend` border-bottom).
const LEGEND_RULE: Color32 = Color32::from_gray(170);
/// v1 `.disk-entry-hovered { background-color: rgba(255,255,255,0.1) }`.
const HOVER_ALPHA: f32 = 0.1;
/// Live-mode refresh cadence: v1 loads partitions once on mount; a calm 5s
/// gate keeps live dashboards fresh without churning statvfs every frame.
pub const POLL_INTERVAL_MS: u64 = 5_000;

/// Pure list geometry (v1 SCSS columns/paddings), shared by the painter, the
/// unit tests and the snapshot pixel probes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiskGeometry {
    /// Widget rect this geometry was derived from.
    pub rect: Rect,
    /// Row body rect below the legend rule (widget space).
    pub list: Rect,
    /// Absolute x of the disk-name text (`.disk-name` 4px left padding).
    pub name_x: f32,
    /// Right text edges of the USAGE / CAPACITY / TYPE columns.
    pub value_right: [f32; 3],
}

/// Derive [`DiskGeometry`] from a widget rect (v1 `.disk-entry` grid).
pub fn geometry(rect: Rect) -> DiskGeometry {
    let type_right = rect.max.x - VALUE_PAD_X;
    let capacity_right = type_right - TYPE_COL - VALUE_PAD_X;
    let usage_right = capacity_right - CAPACITY_COL - VALUE_PAD_X;
    DiskGeometry {
        rect,
        list: Rect::from_min_max(Pos2::new(rect.min.x, rect.min.y + LEGEND_HEIGHT), rect.max),
        name_x: rect.min.x + NAME_PAD_X,
        value_right: [usage_right, capacity_right, type_right],
    }
}

/// Register a painter-only string as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (egui painter text never does on its own).
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("disk_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Measure `text` in `font` (galley width in points).
fn measure(ctx: &egui::Context, font: FontId, text: &str) -> f32 {
    ctx.fonts_mut(|f| {
        let galley = f.layout_job(egui::text::LayoutJob::simple(
            text.to_owned(),
            font,
            theme::PRIMARY,
            f32::INFINITY,
        ));
        galley.rect.width()
    })
}

/// Ellipsize `text` to fit `max_w` (v1 `.disk-name` text-overflow).
fn truncate(ctx: &egui::Context, font: &FontId, text: &str, max_w: f32) -> String {
    if measure(ctx, font.clone(), text) <= max_w {
        return text.to_owned();
    }
    let mut kept = String::new();
    for ch in text.chars() {
        let next = format!("{kept}{ch}");
        if measure(ctx, font.clone(), &format!("{next}…")) > max_w {
            break;
        }
        kept = next;
    }
    format!("{kept}…")
}

/// Composite `white_alpha` over `base` (v1 rgba layering).
fn over(base: Color32, white_alpha: f32) -> Color32 {
    let f = |c: u8| (f32::from(c) * (1.0 - white_alpha) + 255.0 * white_alpha).round() as u8;
    Color32::from_rgb(f(base.r()), f(base.g()), f(base.b()))
}

/// Paint the whole disk list widget into the allocated child ui. `hovered`
/// is the T33 shared hover state: set on row hover, read for the blob-sync
/// tint.
pub fn paint(ui: &mut egui::Ui, partitions: &[PartitionInfo], hovered: &mut Option<String>) {
    // `max_rect` (not `min_rect`) is the allocated widget rect on a fresh
    // top-level `Ui::new` (T25 API note).
    let rect = ui.max_rect();
    let geo = geometry(rect);

    // Zero the layout spacing so the scroll viewport starts exactly at the
    // allocated edges (v1 has no inter-item gap), then restore.
    let prev_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    paint_legend(ui, &geo);
    // Reserve the legend band: painter-only text never advances the cursor,
    // so without this the scroll viewport (and row 0) would start at the
    // rect top and overpaint the legend.
    ui.allocate_rect(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), LEGEND_HEIGHT)),
        Sense::hover(),
    );
    egui::ScrollArea::vertical()
        .id_salt("disk_list")
        .content_margin(Margin::ZERO)
        .show(ui, |ui| paint_rows(ui, &geo, partitions, hovered));
    ui.spacing_mut().item_spacing = prev_spacing;
}

/// The `DISK / USAGE / CAPACITY / TYPE` legend: bold title left, bold
/// right-aligned column headers, `#AAA` underline.
fn paint_legend(ui: &mut egui::Ui, geo: &DiskGeometry) {
    let rect = geo.rect;
    let font = theme::exo_bold(FONT_SIZE);
    let text_cy = rect.min.y + TEXT_HEIGHT / 2.0 + 8.0;
    let painter = ui.painter();

    label_node(ui.ctx(), "DISK");
    painter.text(
        Pos2::new(geo.name_x, text_cy),
        Align2::LEFT_CENTER,
        "DISK",
        font.clone(),
        theme::PRIMARY,
    );
    for (i, title) in ["USAGE", "CAPACITY", "TYPE"].iter().enumerate() {
        label_node(ui.ctx(), title);
        painter.text(
            Pos2::new(geo.value_right[i], text_cy),
            Align2::RIGHT_CENTER,
            *title,
            font.clone(),
            theme::PRIMARY,
        );
    }

    painter.hline(
        rect.min.x..=rect.max.x,
        rect.min.y + LEGEND_HEIGHT - 0.5,
        Stroke::new(1.0, LEGEND_RULE),
    );
}

/// Row list inside the scroll area: hover highlight, separators, ellipsized
/// name, right-aligned usage / capacity / type. Rects are absolute screen
/// coordinates anchored at the scroll content origin (T25 note).
fn paint_rows(
    ui: &mut egui::Ui,
    geo: &DiskGeometry,
    partitions: &[PartitionInfo],
    hovered: &mut Option<String>,
) {
    let origin = ui.max_rect().min;
    let dx = origin.x - geo.list.min.x;
    let font = theme::exo(FONT_SIZE);

    for (i, part) in partitions.iter().enumerate() {
        let row = Rect::from_min_size(
            origin + Vec2::new(0.0, i as f32 * ROW_HEIGHT),
            Vec2::new(geo.list.width(), ROW_HEIGHT),
        );
        let local_hover = ui.allocate_rect(row, Sense::hover()).hovered();
        if local_hover {
            *hovered = Some(part.label.clone());
        }
        let hovered = local_hover || hovered.as_deref() == Some(part.label.as_str());
        {
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(row, 0.0, over(theme::BG, HOVER_ALPHA));
            }
            painter.hline(
                row.min.x..=row.max.x,
                row.max.y - 0.5,
                Stroke::new(1.0, SEPARATOR),
            );
        }

        let cy = row.min.y + ROW_HEIGHT / 2.0;
        let name_x = geo.name_x + dx;
        let usage_x = geo.value_right[0] + dx;
        let capacity_x = geo.value_right[1] + dx;
        let type_x = geo.value_right[2] + dx;

        // v1 `1fr` name column ends where the USAGE column begins.
        let name = truncate(ui.ctx(), &font, &part.label, usage_x - USAGE_COL - name_x);
        label_node(ui.ctx(), &part.label);
        ui.painter().text(
            Pos2::new(name_x, cy),
            Align2::LEFT_CENTER,
            &name,
            font.clone(),
            theme::PRIMARY,
        );

        for (x, text) in [
            (usage_x, format::format_disk_percent(part.usage_percent)),
            (capacity_x, format::format_disk_bytes(part.capacity)),
            (type_x, part.fs_type.clone()),
        ] {
            label_node(ui.ctx(), &text);
            ui.painter().text(
                Pos2::new(x, cy),
                Align2::RIGHT_CENTER,
                &text,
                font.clone(),
                theme::PRIMARY,
            );
        }
    }

    // Reserve the full content height so the scroll range covers every row.
    if !partitions.is_empty() {
        let content_h = partitions.len() as f32 * ROW_HEIGHT;
        ui.allocate_rect(
            Rect::from_min_size(origin, Vec2::new(geo.list.width(), content_h)),
            Sense::hover(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1 grid: 120/100/80px right-aligned columns with 10px value padding,
    /// name 4px left, rows 35px below the legend rule.
    #[test]
    fn geometry_columns_match_v1_grid() {
        let rect = Rect::from_min_size(Pos2::new(45.0, 725.0), Vec2::new(1050.0, 150.0));
        let geo = geometry(rect);
        assert_eq!(geo.list.min.y, rect.min.y + LEGEND_HEIGHT);
        assert_eq!(geo.name_x, rect.min.x + NAME_PAD_X);
        assert_eq!(geo.value_right[2], rect.max.x - VALUE_PAD_X);
        assert_eq!(
            geo.value_right[1],
            geo.value_right[2] - TYPE_COL - VALUE_PAD_X
        );
        assert_eq!(
            geo.value_right[0],
            geo.value_right[1] - CAPACITY_COL - VALUE_PAD_X
        );
        assert_eq!(ROW_HEIGHT, 35.0);
    }

    /// v1 hover layering: white 0.1 over the `#242424` background.
    #[test]
    fn hover_tint_is_white_over_bg() {
        let tint = over(theme::BG, HOVER_ALPHA);
        // 0x24·0.9 + 255·0.1 = 58 → a few grey steps above the background.
        assert!((55..=60).contains(&tint.r()), "hover tint got {tint:?}");
        assert!(tint.r() < SEPARATOR.r());
    }
}
