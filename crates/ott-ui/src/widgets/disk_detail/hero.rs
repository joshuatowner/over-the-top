//! DD1 top disk-level band — the 84 px KPI + compact-I/O strip that leads
//! the Disk Deep-Dive surface (`comp_a1_tab_merge.png` + row `S2` of
//! `opt_a1_smart_triggers.png`).
//!
//! One rectilinear band, ~55 % left / ~45 % right split by a `#4D4D4D`
//! rule: three health KPI cells (dim micro-cap label, bold value,
//! `#9A9A9A` sub-line) over `#333333` hairlines — `HEALTH` (the big
//! `GOOD`/`CAUTION`/`FAILING`/`N/A` verdict, `#c40606` ONLY on
//! [`SmartHealth::Failing`], sub-line `<errors> · ` + the clickable
//! underlined `SMART ↗` micro-link that opens the dedicated SMART
//! sub-view), `TEMPERATURE` (`COMPOSITE · LIMIT 70 °C`) and `LIFETIME
//! LEFT` (`<pct>% USED · <po_hours> H`) — with the compact 60 s dual-trace
//! `LIVE I/O` sparkline right ([`super::io_compact`]). Every missing field
//! degrades to a dim `—` per-field, never per-view (E10 §5 rule 1); the
//! identity words + chip grammar stay exported for the ledger/shell.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::{Bus, DiskClass, PhysicalDisk, SmartHealth, SmartSnapshot};

use crate::{format, theme, widgets::processes};

use super::{label_node, DiskDetailUiState, DiskDetailView, CRITICAL_USAGE_PCT};

/// KPI zone share of the band width (the A1 mock's ~55 % health / ~45 %
/// I/O split).
const KPI_FRAC: f32 = 0.55;
/// Gutter between the KPI zone and the I/O zone (the A1 mock's +24 px).
const ZONE_GAP: f32 = 24.0;
/// Divider inset from the zone edge (the A1 mock's `cx − 12` hairlines).
const RULE_INSET: f32 = 12.0;
/// Cell baselines on the 84 px band (label / value / sub-line).
const LABEL_CY: f32 = 13.0;
const VALUE_CY: f32 = 42.0;
const SUB_CY: f32 = 69.0;
/// Cell hairline divider span inside the band.
const DIVIDER_TOP: f32 = 6.0;
const DIVIDER_BOTTOM: f32 = 78.0;
/// KPI | I/O rule span (the A1 mock's `RULE` divider, inset a hair tighter).
const IO_DIVIDER_TOP: f32 = 4.0;
const IO_DIVIDER_BOTTOM: f32 = 80.0;
/// S2 micro-link grammar (A1 mock verbatim, `↗` unescaped).
const SMART_LINK: &str = "SMART ↗";
/// Sub-line separator after the errors phrase (single-space house grammar).
const SUB_SEP: &str = " · ";
/// Click-target padding around the link glyphs (px).
const LINK_PAD_X: f32 = 3.0;
const LINK_PAD_TOP: f32 = 8.0;
const LINK_PAD_BOTTOM: f32 = 9.0;
/// Underline drop below the sub-line baseline (the A1 mock's `by + 75`).
const UNDERLINE_DY: f32 = 7.0;

// The status-chip grammar lives in the [`super::hero_chip`] sibling
// (line-budget split); re-exported so `hero::hero_chip` stays the one
// path for the ledger/shell/tests.
pub use super::hero_chip::{hero_chip, HeroChipStyle};

/// `Bus` → the r2 subtitle word (`NVMe` / `SATA` / …).
pub fn bus_word(bus: Bus) -> &'static str {
    match bus {
        Bus::Nvme => "NVMe",
        Bus::Sata => "SATA",
        Bus::Mmc => "MMC",
        Bus::Virtio => "VIRTIO",
        Bus::Unknown => "UNKNOWN",
    }
}

/// `DiskClass` → the r2 subtitle word (`HDD (rotational)` verbatim for
/// spinning rust — the sysfs-proven class story).
pub fn class_word(class: DiskClass) -> &'static str {
    match class {
        DiskClass::NvmeSsd => "NVMe-SSD",
        DiskClass::Ssd => "SSD",
        DiskClass::Hdd => "HDD (rotational)",
        DiskClass::Unknown => "UNKNOWN",
    }
}

/// The identity subtitle: `MODEL · BUS · CLASS · SIZE (exact bytes)`,
/// joined over the sysfs parts that exist (a missing model drops out —
/// per-field degrade, E09 §5 rule 1; the derived words stay honest).
pub fn hero_subtitle(disk: &PhysicalDisk) -> String {
    let size = format!(
        "{} ({} B)",
        format::format_binary_bytes(disk.size_bytes),
        format::format_thousands(disk.size_bytes)
    );
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if let Some(model) = disk
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        parts.push(model.to_owned());
    }
    parts.push(bus_word(disk.bus).to_owned());
    parts.push(class_word(disk.disk_class).to_owned());
    parts.push(size);
    parts.join(" · ")
}

/// The worst joined partition at or above [`CRITICAL_USAGE_PCT`]
/// (name, pct); `None` when none crosses the threshold. Only rows the
/// disk's own geometry claims can fire — the host-global usage join must
/// never let another disk's partition tell this sheet's story.
pub fn worst_critical_usage<'a>(view: &DiskDetailView<'a>) -> Option<(&'a str, f32)> {
    view.usage
        .iter()
        .filter_map(|row| {
            let pct = row.usage_pct?;
            let joined = view
                .disk
                .partitions
                .iter()
                .any(|part| part.name == row.name);
            (joined && pct >= CRITICAL_USAGE_PCT).then_some((row.name.as_str(), pct))
        })
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

// ── DD1: the three health KPI cells (pure resolvers) ───────────────────────

/// One resolved health KPI cell (pure data — the painter stays dumb and
/// the contract stays unit-testable).
#[derive(Debug, Clone, PartialEq)]
pub struct HealthCell {
    /// Dim micro-cap cell label (`HEALTH`, `TEMPERATURE`, …).
    pub label: &'static str,
    /// Bold verdict/value readout (`GOOD`, `38 °C`, `97%`, `—`).
    pub value: String,
    /// Value ink — `#c40606` ONLY on [`SmartHealth::Failing`].
    pub value_ink: Color32,
    /// `#9A9A9A` sub-line (`0 ERRORS`, `COMPOSITE · LIMIT 70 °C`, …); the
    /// HEALTH cell's sub-line carries the S2 `SMART ↗` micro-link.
    pub sub: String,
    /// Sub-line ink (dim when the field degraded).
    pub sub_ink: Color32,
}

/// The big verdict word + ink (A1 mock grammar): `GOOD` white, `CAUTION`
/// `#9A9A9A`, `FAILING` [`theme::ERROR`] (the only red), `N/A` dim for a
/// drive with no SMART story (the sub-line then says `UNAVAILABLE`).
pub fn health_verdict(status: &SmartHealth) -> (&'static str, Color32) {
    match status {
        SmartHealth::Good => ("GOOD", theme::PRIMARY),
        SmartHealth::Caution => ("CAUTION", theme::INK_SUB),
        SmartHealth::Failing => ("FAILING", theme::ERROR),
        SmartHealth::Unavailable(_) => ("N/A", theme::INK_DIM),
    }
}

/// `n` + its singular/plural noun, thousands-separated (the honest
/// count grammar: `0 ERRORS`, `1 BAD SECTOR`, `1,234 BAD SECTORS`).
fn count_word(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        format::format_thousands(n),
        if n == 1 { one } else { many }
    )
}

/// The HEALTH sub-line's honest errors phrase: NVMe reports the media /
/// data-integrity error count, ATA the pending + reallocated sector sum
/// (the house `BAD SECTORS` label — never mislabeled as errors), and a
/// story-less snapshot says `UNAVAILABLE` so the `SMART ↗` link can still
/// show the reason. Per-field degrade to `—` (E10 §5 rule 1).
pub fn health_errors(smart: &SmartSnapshot, disk: &PhysicalDisk) -> String {
    if matches!(smart.status, SmartHealth::Unavailable(_)) {
        return "UNAVAILABLE".to_owned();
    }
    if disk.bus == Bus::Nvme {
        return match smart.media_errors {
            Some(n) => count_word(n, "ERROR", "ERRORS"),
            None => format::em_dashes(),
        };
    }
    match (smart.reallocated_sectors, smart.pending_sectors) {
        (Some(r), Some(p)) => count_word(r.saturating_add(p), "BAD SECTOR", "BAD SECTORS"),
        _ => format::em_dashes(),
    }
}

/// Cell 2 — composite temperature: `<N> °C` over `COMPOSITE · LIMIT 70 °C`
/// (A1 mock verbatim); a dim `—` over the honest gap phrase when missing.
pub fn temp_cell(smart: &SmartSnapshot) -> HealthCell {
    match smart.temp_c {
        Some(t) => HealthCell {
            label: "TEMPERATURE",
            value: format!("{t} °C"),
            value_ink: theme::PRIMARY,
            sub: "COMPOSITE · LIMIT 70 °C".to_owned(),
            sub_ink: theme::INK_SUB,
        },
        None => HealthCell {
            label: "TEMPERATURE",
            value: format::em_dashes(),
            value_ink: theme::INK_DIM,
            sub: super::stats::gap_phrase(smart).to_owned(),
            sub_ink: theme::INK_DIM,
        },
    }
}

/// Cell 3 — lifetime left: `<100 − %used>%` (the NVMe log's `Percentage
/// Used`; `—` when none) over the per-field `<pct>% USED · <po_hours> H`.
pub fn lifetime_cell(smart: &SmartSnapshot) -> HealthCell {
    let value = match smart.percentage_used {
        Some(p) => format!("{}%", 100u8.saturating_sub(p)),
        None => format::em_dashes(),
    };
    let mut parts: Vec<String> = Vec::with_capacity(2);
    if let Some(p) = smart.percentage_used {
        parts.push(format!("{p}% USED"));
    }
    if let Some(h) = smart.power_on_hours {
        parts.push(format!("{} H", format::format_thousands(u64::from(h))));
    }
    let degraded = parts.is_empty();
    HealthCell {
        label: "LIFETIME LEFT",
        value,
        value_ink: if smart.percentage_used.is_some() {
            theme::PRIMARY
        } else {
            theme::INK_DIM
        },
        sub: if degraded {
            format::em_dashes()
        } else {
            parts.join(SUB_SEP)
        },
        sub_ink: if degraded {
            theme::INK_DIM
        } else {
            theme::INK_SUB
        },
    }
}

/// The three KPI cells for one disk + SMART snapshot (left → right).
pub fn health_cells(view: &DiskDetailView<'_>) -> [HealthCell; 3] {
    let (verdict, ink) = health_verdict(&view.smart.status);
    [
        HealthCell {
            label: "HEALTH",
            value: verdict.to_owned(),
            value_ink: ink,
            sub: health_errors(view.smart, view.disk),
            sub_ink: if view.smart.status.is_available() {
                theme::INK_SUB
            } else {
                theme::INK_DIM
            },
        },
        temp_cell(view.smart),
        lifetime_cell(view.smart),
    ]
}

// ── DD1: the S2 `SMART ↗` micro-link ───────────────────────────────────────

/// Resolved S2 sub-line geometry (measure-then-paint; shared by painter
/// and tests): prefix width, link width, click-target rect.
#[derive(Debug, Clone, PartialEq)]
pub struct SmartLinkLayout {
    /// Measured width of the `<errors> · ` prefix.
    pub prefix_w: f32,
    /// Measured width of the `SMART ↗` glyphs.
    pub link_w: f32,
    /// The click-target rect (glyphs + underline + pad).
    pub rect: Rect,
}

/// The HEALTH cell's S2 `SMART ↗` layout (pure geometry — the band
/// painter and the DD5 interaction pin share this one math so the click
/// target can never drift from the painted glyphs): the first KPI cell
/// sits at the band's left edge on the `SUB_CY` sub-line.
pub fn health_link_layout(ctx: &egui::Context, band: Rect, sub: &str) -> SmartLinkLayout {
    let prefix = format!("{sub}{SUB_SEP}");
    smart_link_layout(ctx, &prefix, band.min.x, band.min.y + SUB_CY)
}

/// The S2 micro-link layout: the link sits right after the `<errors> · `
/// prefix on the HEALTH sub-line (A1 mock row S2 grammar).
pub fn smart_link_layout(ctx: &egui::Context, prefix: &str, x: f32, cy: f32) -> SmartLinkLayout {
    let prefix_w = processes::measure(ctx, theme::exo(theme::MICRO_SIZE), prefix);
    let link_w = processes::measure(ctx, theme::exo_medium(theme::MICRO_SIZE), SMART_LINK);
    SmartLinkLayout {
        prefix_w,
        link_w,
        rect: Rect::from_min_max(
            Pos2::new(x + prefix_w - LINK_PAD_X, cy - LINK_PAD_TOP),
            Pos2::new(x + prefix_w + link_w + LINK_PAD_X, cy + LINK_PAD_BOTTOM),
        ),
    }
}

// ── DD1: the band painter ───────────────────────────────────────────────────

/// Paints the 84 px top band into the top [`super::HERO_BAND_H`] of `rect`:
/// three health KPI cells (HEALTH carrying the interactive S2 `SMART ↗`
/// micro-link, whose click sets [`DiskDetailUiState::smart_subview`] for
/// DD4's sub-view) + the compact 60 s `LIVE I/O` sparkline.
pub fn paint_hero(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &DiskDetailView<'_>,
    state: &mut DiskDetailUiState,
) {
    let band = Rect::from_min_size(rect.min, Vec2::new(rect.width(), super::HERO_BAND_H));
    let cells = health_cells(view);
    let kpi_w = band.width() * KPI_FRAC;
    let cell_w = kpi_w / 3.0;
    for (i, cell) in cells.iter().enumerate() {
        let x = band.min.x + i as f32 * cell_w;
        if i > 0 {
            ui.painter().vline(
                x - RULE_INSET,
                (band.min.y + DIVIDER_TOP)..=(band.min.y + DIVIDER_BOTTOM),
                Stroke::new(1.0, theme::HAIRLINE),
            );
        }
        paint_cell(ui, band, cell, x, cell_w, i == 0, state);
    }
    // KPI | I/O zone rule + the compact sparkline (right ~45 %).
    let io_x = band.min.x + kpi_w + ZONE_GAP;
    ui.painter().vline(
        io_x - RULE_INSET,
        (band.min.y + IO_DIVIDER_TOP)..=(band.min.y + IO_DIVIDER_BOTTOM),
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    let io_rect = Rect::from_min_size(
        Pos2::new(io_x, band.min.y + 2.0),
        Vec2::new((band.max.x - io_x).max(0.0), super::HERO_BAND_H - 4.0),
    );
    super::io_compact::paint_io_compact(ui, io_rect, view.io);
}

/// One KPI cell: dim micro-cap label, bold value, sub-line (the HEALTH
/// cell's sub-line carries the S2 `SMART ↗` micro-link).
#[allow(clippy::too_many_arguments)] // the `world::place_cc_label` precedent
fn paint_cell(
    ui: &mut egui::Ui,
    band: Rect,
    cell: &HealthCell,
    x: f32,
    cell_w: f32,
    is_health: bool,
    state: &mut DiskDetailUiState,
) {
    let ctx = ui.ctx();
    label_node(ctx, cell.label);
    ui.painter().text(
        Pos2::new(x, band.min.y + LABEL_CY),
        Align2::LEFT_CENTER,
        cell.label,
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    label_node(ctx, &cell.value);
    ui.painter().text(
        Pos2::new(x, band.min.y + VALUE_CY),
        Align2::LEFT_CENTER,
        &cell.value,
        theme::exo_bold(theme::HERO_SIZE),
        cell.value_ink,
    );
    let sub_y = band.min.y + SUB_CY;
    if is_health {
        paint_health_sub(ui, band, cell, cell_w, state);
    } else {
        // Fit guard: a sub-line that does not clear the cell degrades away
        // rather than clipping into the divider (narrow viewports).
        let ctx = ui.ctx();
        let sub_font = theme::exo(theme::MICRO_SIZE);
        if processes::measure(ctx, sub_font.clone(), &cell.sub) <= cell_w - 2.0 * RULE_INSET {
            let painter = ui.painter();
            label_node(ctx, &cell.sub);
            painter.text(
                Pos2::new(x, sub_y),
                Align2::LEFT_CENTER,
                &cell.sub,
                sub_font,
                cell.sub_ink,
            );
        }
    }
}

/// The HEALTH sub-line (S2): `<errors> · ` prefix + the underlined
/// `SMART ↗` micro-link (white ink, underline brightens on hover); the
/// click opens the SMART sub-view. A too-narrow cell degrades to the
/// plain sub-line (never clips into the divider).
fn paint_health_sub(
    ui: &mut egui::Ui,
    band: Rect,
    cell: &HealthCell,
    cell_w: f32,
    state: &mut DiskDetailUiState,
) {
    let x = band.min.x;
    let sub_y = band.min.y + SUB_CY;
    let ctx = ui.ctx();
    let link = health_link_layout(ctx, band, &cell.sub);
    if link.rect.max.x > x + cell_w - RULE_INSET {
        let sub_font = theme::exo(theme::MICRO_SIZE);
        let painter = ui.painter();
        label_node(ctx, &cell.sub);
        painter.text(
            Pos2::new(x, sub_y),
            Align2::LEFT_CENTER,
            &cell.sub,
            sub_font,
            cell.sub_ink,
        );
        return;
    }
    // Click sense first (house borrow-clean idiom: allocate, then paint).
    let resp = ui
        .allocate_rect(link.rect, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let clicked = resp.clicked();
    let ctx = ui.ctx();
    let painter = ui.painter();
    label_node(ctx, &cell.sub);
    painter.text(
        Pos2::new(x, sub_y),
        Align2::LEFT_CENTER,
        &cell.sub,
        theme::exo(theme::MICRO_SIZE),
        cell.sub_ink,
    );
    let lx = x + link.prefix_w;
    label_node(ctx, SMART_LINK);
    painter.text(
        Pos2::new(lx, sub_y),
        Align2::LEFT_CENTER,
        SMART_LINK,
        theme::exo_medium(theme::MICRO_SIZE),
        theme::PRIMARY,
    );
    let underline = if hovered {
        theme::PRIMARY
    } else {
        theme::GUIDE_PRIMARY
    };
    painter.hline(
        lx..=(lx + link.link_w),
        sub_y + UNDERLINE_DY,
        Stroke::new(1.0, underline),
    );
    if clicked {
        state.smart_subview = true;
    }
}
