//! S3/SI2: pure System Info ledger view — the Alt 3 compact spec sheet
//! (`sysinfo_alt3_compact_640x580.png`).
//!
//! A painter-only surface rendered inside the shared
//! [`crate::widgets::detail_shell`] content rect: an Alt 3 split-header
//! identity strip ([`identity`]) over a crisp 4-section, two-column ledger
//! (SYSTEM + MEMORY & SWAP left, CPU + STORAGE & GPU right — the balanced
//! SI-2 column pairing) with right-aligned values, white section titles
//! over a `#4D4D4D` rule, `#9A9A9A` keys / `#FFFFFF` values and `#333`
//! hairlines *between* rows only. The ledger carries the SI1 Tier B
//! identity rows (DESKTOP / BOOT MODE / BOARD / BIOS / GPU DRIVER /
//! DISPLAY / LOCAL IP); every value degrades to `Unavailable` so an empty
//! snapshot renders a calm ledger instead of blanks. A dim Tier C note keeps
//! the omitted optional rows honest, and the centered footer key hint pins
//! the bottom.
//!
//! The ladder adapts to the surface it is handed: the compact modal rhythm
//! (26px pitch — the Alt 3 reference's row density, which keeps the whole
//! spec sheet inside its 640×580 canvas) on small content rects and the
//! roomy full-viewport rhythm (44px pitch) on tall ones. The modal is content-fitted
//! ([`needed_panel_height`]); a starved rect scrolls the ledger body
//! ([`ledger`]) beneath the pinned footer instead of clipping it.

use eframe::egui::accesskit;
use eframe::egui::{self, Align2, Color32, Pos2, Rect};
use ott_core::SystemInfoSnapshot;

use crate::{format, theme};

// SI2: the Alt 3 identity strip and the ledger body painters live in
// focused sibling modules (line-budget discipline); this file keeps the
// data model, the height math and the render orchestration.
mod identity;
mod ledger;
mod os_icons;
pub use identity::{
    identity_meta, identity_subtitle, identity_title, paint_identity, IDENTITY_BAND,
};

/// Section rule under section titles `#4D4D4D` (Alt 3 spec-sheet grammar).
pub(super) const SECTION_RULE: Color32 = theme::GUIDE_PRIMARY;
/// Footer key-hint ink `#4D4D4D` (D2 README: dim footer, no actions).
const FOOTER_INK: Color32 = theme::GUIDE_PRIMARY;
/// Footer hint on the compact (modal) surface.
const FOOTER_COMPACT: &str = "ESC · CLOSE";
/// Footer hint on the roomy (full-viewport) surface.
const FOOTER_ROOMY: &str = "ESC · RETURN TO DASHBOARD";
/// Content-rect height at or above which the roomy rhythm wins.
const ROOMY_MIN_HEIGHT: f32 = 700.0;
/// Footer baseline offset above the content-rect bottom edge.
const FOOTER_PAD: f32 = 4.0;
/// 12px Exo line box (the footer hint).
const FOOTER_TEXT_H: f32 = 16.0;
/// Breathing gap between the last ledger row and the footer hint.
const FOOTER_GAP: f32 = 16.0;
/// Vertical band reserved for the footer hint (gap + line box + baseline
/// pad). The detail shell fits the modal to `columns_height + FOOTER_BAND`;
/// a starved rect scrolls the ledger body beneath this pinned footer.
const FOOTER_BAND: f32 = FOOTER_GAP + FOOTER_TEXT_H + FOOTER_PAD;
/// Gap between the identity-strip rule and the first section title.
const SECTION_LEAD: f32 = 12.0;
/// 8px cap line box (the Tier C omission note).
const NOTE_SIZE: f32 = theme::CAP_SIZE;
const NOTE_LINE_H: f32 = 12.0;
/// Gap between the Tier C note and the footer hint band.
const NOTE_GAP: f32 = 10.0;
/// Vertical band the note adds on top of [`FOOTER_BAND`] (line box + gap):
/// the ledger body stops above it, and the content fit accounts for it.
const NOTE_BAND: f32 = NOTE_LINE_H + NOTE_GAP;
/// SI2 Alt 3: the Tier C rows this ledger deliberately never renders
/// (content spec §2/§3 — battery/base-clock/DIMM), kept honest by the dim
/// note line above the footer hint.
const TIER_C_NOTE: &str = "DESKTOP VARIANT — BATTERY / BASE CLOCK / DIMM ROWS OMITTED (TIER C)";

/// The two ledger ladders (D2 README: shared ledger language at two
/// surfaces), picked from the content-rect height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgerRhythm {
    /// Vertical pitch of one key/value row.
    pub row_pitch: f32,
    /// Gap between two sections of the same column.
    pub section_gap: f32,
    /// Bold section-title size.
    pub title_size: f32,
    /// Regular row (key + value) size.
    pub row_size: f32,
    /// Minimum width reserved for the right-aligned value column (Alt 3:
    /// values hug the column's right edge; keys take the rest minus a gap).
    pub value_zone: f32,
    /// Gutter between the two columns.
    pub col_gap: f32,
    /// Centered footer key hint.
    pub footer: &'static str,
}

impl LedgerRhythm {
    /// Compact ladder: the Alt 3 modal spec sheet. The 26px pitch is the
    /// Round 2 reference's row density — at 30px the fitted sheet needs
    /// 602px of content and starves the 580px reference canvas into its
    /// scroll branch (SI3 visual verification).
    pub const COMPACT: Self = Self {
        row_pitch: 26.0,
        section_gap: 18.0,
        title_size: theme::TITLE_SIZE,
        row_size: theme::LABEL_SIZE,
        value_zone: 210.0,
        col_gap: 20.0,
        footer: FOOTER_COMPACT,
    };
    /// Roomy ladder: the full-viewport HUD layout (D2 alt 2).
    pub const ROOMY: Self = Self {
        row_pitch: 44.0,
        section_gap: 48.0,
        title_size: theme::TITLE_SIZE,
        row_size: theme::LABEL_SIZE,
        value_zone: 280.0,
        col_gap: 50.0,
        footer: FOOTER_ROOMY,
    };

    /// The roomy ladder on tall content rects (≥ [`ROOMY_MIN_HEIGHT`]), the
    /// compact modal ladder otherwise.
    pub fn for_rect(rect: Rect) -> Self {
        if rect.height() >= ROOMY_MIN_HEIGHT {
            Self::ROOMY
        } else {
            Self::COMPACT
        }
    }

    /// Height of the section-title band: text + `#4D4D4D` rule + row
    /// breathing room.
    fn title_band(&self) -> f32 {
        self.title_size + 14.0
    }
}

/// One titled ledger section: a bold title over a `#4D4D4D` rule plus its
/// key/value rows.
#[derive(Debug, Clone, PartialEq)]
pub struct LedgerSection {
    /// Bold section title (static, from the S3 grammar).
    pub title: &'static str,
    /// `(key, value)` rows; keys uppercase, values pre-formatted.
    pub rows: Vec<(String, String)>,
}

/// The four SI2 sections of a [`SystemInfoSnapshot`]: **SYSTEM**, **MEMORY
/// & SWAP**, **CPU**, **STORAGE & GPU** — ordered so the two-column split
/// pairs the eight-row identity section with the two-row memory section
/// (left) and the processor section with the device section (right), the
/// balanced column split of SI-2. SYSTEM carries the SI1 Tier B identity
/// rows (DESKTOP / BOOT MODE / BOARD / BIOS) and STORAGE & GPU the device
/// rows (GPU DRIVER / DISPLAY / LOCAL IP) per the content spec §3.
/// Unavailable fields degrade to the `Unavailable` placeholder instead of
/// dropping their row (the temp-orbit graceful-absence precedent keeps the
/// ledger rhythm intact).
pub fn ledger_sections(snap: &SystemInfoSnapshot) -> [LedgerSection; 4] {
    [
        LedgerSection {
            title: "SYSTEM",
            rows: vec![
                ("OS".into(), or_unavailable(os_label(snap).as_deref())),
                (
                    "KERNEL".into(),
                    or_unavailable(snap.kernel_version.as_deref()),
                ),
                ("HOSTNAME".into(), or_unavailable(snap.hostname.as_deref())),
                ("UPTIME".into(), format::format_uptime(snap.uptime_secs)),
                (
                    "DESKTOP".into(),
                    or_unavailable(snap.desktop_session.as_deref()),
                ),
                (
                    "BOOT MODE".into(),
                    or_unavailable(snap.boot_mode.as_deref()),
                ),
                (
                    "BOARD".into(),
                    or_unavailable(snap.board_vendor_model.as_deref()),
                ),
                ("BIOS".into(), or_unavailable(snap.bios_version.as_deref())),
            ],
        },
        LedgerSection {
            title: "MEMORY & SWAP",
            rows: vec![
                (
                    "RAM TOTAL".into(),
                    bytes_or_unavailable(snap.total_ram_bytes),
                ),
                (
                    "SWAP TOTAL".into(),
                    bytes_or_unavailable(snap.total_swap_bytes),
                ),
            ],
        },
        LedgerSection {
            title: "CPU",
            rows: vec![
                (
                    "CPU MODEL".into(),
                    or_unavailable(snap.cpu_brand.as_deref()),
                ),
                ("ARCH".into(), or_unavailable(snap.cpu_arch.as_deref())),
                ("CORES".into(), cores_label(snap)),
                ("MAX FREQUENCY".into(), max_freq_label(snap)),
            ],
        },
        LedgerSection {
            title: "STORAGE & GPU",
            rows: storage_rows(snap),
        },
    ]
}

// ── Height math (SI2: identity band + note band join the fit) ────────────

/// Vertical height of the ledger columns for `sections` at `rhythm`: the
/// taller of the two painted columns — the first two sections (SYSTEM,
/// MEMORY & SWAP) left, the last two (CPU, STORAGE & GPU) right — matching
/// [`ledger::paint_column`]'s layout math exactly.
pub fn columns_height(sections: &[LedgerSection], rhythm: &LedgerRhythm) -> f32 {
    column_height(&sections[0..2], rhythm).max(column_height(&sections[2..4], rhythm))
}

/// One column's height: per section, title band + rule gap + rows, plus the
/// inter-section gap (nothing before the first section).
fn column_height(sections: &[LedgerSection], rhythm: &LedgerRhythm) -> f32 {
    let mut h = 0.0;
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            h += rhythm.section_gap;
        }
        h += rhythm.title_band() + 10.0 + section.rows.len() as f32 * rhythm.row_pitch;
    }
    h
}

/// QW8b/N3: ceiling of the extra row pitch the fitted sheet may stretch to
/// absorb body slack — the dead charcoal band between the last spec row and
/// the pinned footer/note bands closes without distorting the rhythm.
const ROW_STRETCH_CAP: f32 = 6.0;

/// QW8b/N3: per-row pitch growth when `columns_h` of content sits in a
/// `body_h`-tall body with `rows` key/value rows — absorbs the slack evenly,
/// capped at [`ROW_STRETCH_CAP`]; exact fit, overflow or no rows → 0.
pub(super) fn row_stretch(columns_h: f32, body_h: f32, rows: usize) -> f32 {
    if rows == 0 {
        return 0.0;
    }
    let slack = body_h - columns_h;
    if slack <= 0.0 {
        return 0.0;
    }
    (slack / rows as f32).min(ROW_STRETCH_CAP)
}

/// Full content-rect height the Alt 3 surface needs to render without
/// scrolling: identity band + section lead + columns + footer band + note
/// band.
fn content_height_of(sections: &[LedgerSection], rhythm: &LedgerRhythm) -> f32 {
    IDENTITY_BAND + SECTION_LEAD + columns_height(sections, rhythm) + FOOTER_BAND + NOTE_BAND
}

/// Full content-rect height the ledger needs for `snap` at `rhythm`.
pub fn content_height(snap: &SystemInfoSnapshot, rhythm: &LedgerRhythm) -> f32 {
    content_height_of(&ledger_sections(snap), rhythm)
}

/// Modal panel height that fits the Alt 3 surface exactly:
/// [`content_height_of`] on the compact ladder — re-derived on the roomy
/// ladder if the compact fit would itself cross [`ROOMY_MIN_HEIGHT`] (a
/// many-disk snapshot) — plus the [`crate::widgets::detail_shell`] modal
/// chrome. The shell clamps this to `screen − 2·margin`; below that the
/// ledger body scrolls beneath the pinned footer + note.
pub fn needed_panel_height(snap: &SystemInfoSnapshot) -> f32 {
    let sections = ledger_sections(snap);
    let mut rhythm = LedgerRhythm::COMPACT;
    let mut content = content_height_of(&sections, &rhythm);
    if content >= ROOMY_MIN_HEIGHT {
        rhythm = LedgerRhythm::ROOMY;
        content = content_height_of(&sections, &rhythm);
    }
    content + crate::widgets::detail_shell::MODAL_CHROME_HEIGHT
}

// ── Render orchestration ──────────────────────────────────────────────────

/// Renders the Alt 3 surface inside `rect` (a [`crate::widgets::detail_shell`]
/// content rect): the identity strip pinned to the top, the two-column ledger
/// (roomy rhythm on tall rects, compact otherwise), the dim Tier C note and
/// the centered footer hint pinned to the rect bottom. The detail shell sizes
/// the modal to [`needed_panel_height`] so everything fits exactly; a starved
/// rect (the shell's small-screen clamp, or a taller snapshot) scrolls the
/// ledger body beneath the pinned footer/note instead of clipping it. Pure
/// painter code — no interactivity.
pub fn render_sysinfo(ui: &mut egui::Ui, rect: Rect, snap: &SystemInfoSnapshot) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    // SI2: DISPLAY is a UI-layer viewport read (content spec §3.4) — fill it
    // from the active viewport when the provider left it `None`.
    let snap = with_display_res(snap, ui.ctx());
    let rhythm = LedgerRhythm::for_rect(rect);
    let sections = ledger_sections(&snap);
    let columns_h = columns_height(&sections, &rhythm);
    // Alt 3 split-header identity strip pinned to the content top.
    paint_identity(ui, rect, &snap);
    // Footer hint + Tier C note pinned to the content-rect bottom: always
    // visible, both when the ledger fits and while the body scrolls beneath.
    let ctx = ui.ctx();
    label_node(ctx, rhythm.footer);
    ui.painter().text(
        Pos2::new(rect.center().x, rect.max.y - FOOTER_PAD),
        Align2::CENTER_BOTTOM,
        rhythm.footer,
        theme::exo(theme::LABEL_SIZE),
        FOOTER_INK,
    );
    let note_y = rect.max.y - FOOTER_BAND - NOTE_GAP - NOTE_LINE_H / 2.0;
    label_node(ctx, TIER_C_NOTE);
    ui.painter().text(
        Pos2::new(rect.min.x, note_y),
        Align2::LEFT_CENTER,
        TIER_C_NOTE,
        theme::exo(NOTE_SIZE),
        // SI-5: the omission note is trust-surface copy — one ink tier up
        // from the faintest chrome so the Tier C story stays legible.
        theme::INK_SUB,
    );
    // Ledger body: below the identity band, above the pinned footer/note.
    let body_top = rect.min.y + IDENTITY_BAND + SECTION_LEAD;
    let body_bottom = (rect.max.y - FOOTER_BAND - NOTE_BAND).max(body_top);
    if columns_h <= body_bottom - body_top {
        // The ledger fits — the content-fitted modal lands exactly here.
        // QW8b/N3: on a slack-carrying surface (the fixed 640×580 Alt 3
        // reference canvas) the row pitch stretches so the sheet fills the
        // body down to the pinned footer/note bands instead of stranding a
        // dead charcoal band; the content-fitted modal keeps its natural
        // rhythm (zero slack, zero stretch).
        let rows: usize = sections.iter().map(|s| s.rows.len()).sum();
        let stretch = row_stretch(columns_h, body_bottom - body_top, rows);
        let rhythm = LedgerRhythm {
            row_pitch: rhythm.row_pitch + stretch,
            ..rhythm
        };
        ledger::paint_ledger(
            ui,
            Pos2::new(rect.min.x, body_top),
            rect.width(),
            &sections,
            &rhythm,
        );
    } else {
        // B6: starved rect — scroll the ledger body beneath the pinned
        // footer/note instead of clipping it.
        let body = Rect::from_min_max(
            Pos2::new(rect.min.x, body_top),
            Pos2::new(rect.max.x, body_bottom),
        );
        ledger::paint_ledger_scrolled(ui, body, columns_h, &sections, &rhythm);
    }
}

// ── Value helpers ─────────────────────────────────────────────────────────

/// Fills [`SystemInfoSnapshot::display_res`] from the active viewport when
/// the provider left it `None` (content spec §3.4: a UI-layer read — egui
/// viewport native pixel size; ott-core stays UI-free).
fn with_display_res(snap: &SystemInfoSnapshot, ctx: &egui::Context) -> SystemInfoSnapshot {
    if snap.display_res.is_some() {
        return snap.clone();
    }
    let mut filled = snap.clone();
    filled.display_res = viewport_display_res(ctx);
    filled
}

/// `W × H` (spaced `×`) of the active viewport in native pixels; `None`
/// when the runtime reports no usable viewport (headless contexts).
fn viewport_display_res(ctx: &egui::Context) -> Option<String> {
    let vp = ctx.input(|i| i.viewport().clone());
    let size = vp.inner_rect.map(|r| r.size()).or(vp.monitor_size)?;
    let size = size * vp.native_pixels_per_point.unwrap_or(1.0);
    if size.x >= 1.0 && size.y >= 1.0 {
        Some(format!(
            "{} × {}",
            size.x.round() as u32,
            size.y.round() as u32
        ))
    } else {
        None
    }
}

/// `Some(non-empty)` → owned, else the `Unavailable` placeholder.
fn or_unavailable(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| "Unavailable".to_owned())
}

/// Byte totals degrade to `Unavailable` at 0 (the snapshot's unreadable
/// sentinel), otherwise the v1 binary format.
fn bytes_or_unavailable(bytes: u64) -> String {
    if bytes == 0 {
        "Unavailable".to_owned()
    } else {
        format::format_binary_bytes(bytes)
    }
}

/// OS name + version joined (`Ubuntu 24.04.1 LTS`).
fn os_label(snap: &SystemInfoSnapshot) -> Option<String> {
    match (&snap.os_name, &snap.os_version) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name.clone()),
        (None, Some(version)) => Some(version.clone()),
        (None, None) => None,
    }
}

/// Physical / logical core count (`4 / 8 THREADS`).
fn cores_label(snap: &SystemInfoSnapshot) -> String {
    match (snap.physical_cores, snap.logical_cores) {
        (Some(physical), Some(logical)) => format!("{physical} / {logical} THREADS"),
        (None, Some(logical)) => format!("{logical} THREADS"),
        _ => "Unavailable".to_owned(),
    }
}

/// Rated maximum frequency at two decimals (`3.60 GHz`, the mock readout).
fn max_freq_label(snap: &SystemInfoSnapshot) -> String {
    match snap.max_freq_ghz {
        Some(ghz) if ghz.is_finite() => format!("{ghz:.2} GHz"),
        _ => "Unavailable".to_owned(),
    }
}

/// SI1 Tier B device rows (GPU DRIVER / DISPLAY / LOCAL IP) first, then one
/// row per disk (`NAME → capacity · fs · kind`).
fn storage_rows(snap: &SystemInfoSnapshot) -> Vec<(String, String)> {
    let mut rows = vec![
        (
            "GPU MODEL".into(),
            or_unavailable(snap.gpu_model.as_deref()),
        ),
        (
            "GPU DRIVER".into(),
            or_unavailable(snap.gpu_driver.as_deref()),
        ),
        (
            "DISPLAY".into(),
            or_unavailable(snap.display_res.as_deref()),
        ),
        ("LOCAL IP".into(), or_unavailable(snap.local_ip.as_deref())),
    ];
    for disk in &snap.disks {
        let mut value = format::format_disk_bytes(disk.total_bytes);
        if !disk.fs_type.is_empty() {
            value.push_str(&format!(" · {}", disk.fs_type));
        }
        if let Some(kind) = &disk.kind {
            value.push_str(&format!(" · {kind}"));
        }
        rows.push((disk.name.to_uppercase(), value));
    }
    rows
}

/// Registers painter-only text as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (same pattern as the other widgets, T4).
pub(super) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("sysinfo_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

#[cfg(test)]
mod tests;
