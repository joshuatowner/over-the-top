//! SI2 Alt 3 compact split-header identity strip — the top band of the
//! System Info surface (`sysinfo_alt3_compact_640x580.png`).
//!
//! One rectilinear band: the monochrome OS crest (the OI1 authentic mark
//! pack — real simple-icons/devicons logos, mapped from the snapshot's OS
//! name), the hostname in bold caps with its `OS · DESKTOP` subtitle beneath,
//! the boot/arch + uptime meta run right-aligned, all closed by a full-width
//! `#4D4D4D` rule.
//!
//! Grammar note: the Round-2 mock carries a red `#c40606` summit dot on the
//! emblem; the standing HUD grammar reserves red strictly for critical /
//! ≥90% / firing / low-battery signals, so the crest stays monochrome here —
//! the white-alpha OI1 mask tinted `theme::PRIMARY` on `#242424`.

use eframe::egui::{self, Align2, Pos2, Rect, Stroke};
use ott_core::SystemInfoSnapshot;

use crate::{format, theme};

use super::label_node;
use super::os_icons::OsIcon;

/// Height of the identity band: crest + title + subtitle + the closing
/// rule. The ledger body starts [`super::SECTION_LEAD`] below it.
pub const IDENTITY_BAND: f32 = 78.0;
/// OS crest: 44px emblem centered on the identity stack at the old hex-peak
/// emblem's footprint (PA6 P1 — zero layout shift for the text column).
const CREST_SIZE: f32 = 44.0;
const CREST_CX: f32 = 26.0;
const CREST_CY: f32 = 40.0;
/// Text gutter: title/subtitle left edge from the content left.
const TEXT_DX: f32 = 62.0;
/// Title / subtitle centers (mock baselines 36 / 54 on the 78px band).
const TITLE_CY: f32 = 31.0;
const SUBTITLE_CY: f32 = 49.0;
/// Right-meta line centers (mock baselines 36 / 54).
const META_LINE1_CY: f32 = 32.0;
const META_LINE2_CY: f32 = 50.0;

/// Paints the identity strip at the top of `rect`: OS crest + hostname/OS·DE
/// identity left, boot·arch / uptime meta right, closed by the `#4D4D4D`
/// rule at [`IDENTITY_BAND`]. Pure painter code — no interactivity.
pub fn paint_identity(ui: &mut egui::Ui, rect: Rect, snap: &SystemInfoSnapshot) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    OsIcon::from_os_name(snap.os_name.as_deref().unwrap_or_default()).paint(
        painter,
        Pos2::new(rect.min.x + CREST_CX, rect.min.y + CREST_CY),
        CREST_SIZE,
    );
    let title = identity_title(snap);
    label_node(ctx, &title);
    painter.text(
        Pos2::new(rect.min.x + TEXT_DX, rect.min.y + TITLE_CY),
        Align2::LEFT_CENTER,
        &title,
        theme::exo_bold(theme::VALUE_SIZE),
        theme::PRIMARY,
    );
    let subtitle = identity_subtitle(snap);
    label_node(ctx, &subtitle);
    painter.text(
        Pos2::new(rect.min.x + TEXT_DX, rect.min.y + SUBTITLE_CY),
        Align2::LEFT_CENTER,
        &subtitle,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_SUB,
    );
    let [platform, uptime] = identity_meta(snap);
    for (text, cy) in [(platform, META_LINE1_CY), (uptime, META_LINE2_CY)] {
        label_node(ctx, &text);
        painter.text(
            Pos2::new(rect.max.x, rect.min.y + cy),
            Align2::RIGHT_CENTER,
            &text,
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
    }
    // Closing rule: the band's full-width `#4D4D4D` hairline.
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + IDENTITY_BAND - 0.5,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// Identity title: the hostname in HUD caps; `UNAVAILABLE` without it.
pub fn identity_title(snap: &SystemInfoSnapshot) -> String {
    snap.hostname
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(str::to_uppercase)
        .unwrap_or_else(|| "UNAVAILABLE".to_owned())
}

/// Identity subtitle: `OS · DESKTOP` in HUD caps (content spec §3.1: the
/// desktop and session-type pair is the identity signal), joined over the
/// parts that exist; `UNAVAILABLE` when neither does.
pub fn identity_subtitle(snap: &SystemInfoSnapshot) -> String {
    let parts = [snap.os_name.as_deref(), snap.desktop_session.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase)
        .collect::<Vec<_>>();
    if parts.is_empty() {
        "UNAVAILABLE".to_owned()
    } else {
        parts.join(" · ")
    }
}

/// Right-aligned meta run `[BOOT · ARCH, UPTIME]` in HUD caps (the Alt 3
/// header's right block): platform identity over the live uptime read.
pub fn identity_meta(snap: &SystemInfoSnapshot) -> [String; 2] {
    let platform = [snap.boot_mode.as_deref(), snap.cpu_arch.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase)
        .collect::<Vec<_>>()
        .join(" · ");
    let platform = if platform.is_empty() {
        "UNAVAILABLE".to_owned()
    } else {
        platform
    };
    [
        platform,
        format!("UPTIME {}", format::format_uptime(snap.uptime_secs)).to_uppercase(),
    ]
}

#[cfg(test)]
mod tests;
