//! OI2 target: the authentic OS icon contact sheet — the nine OI1 marks at
//! the real 44px crest size inside the real `identity.rs` header style (one
//! stacked identity band per OS, self-labeled by hostname), rendered through
//! the real egui texture path (lazy decode + wgpu upload at render time).

use eframe::egui;
use egui_kittest::Harness;

use super::PreviewApp;

/// Sheet canvas pad — the Alt 3 sheet's 20px side-pad grammar.
const SHEET_PAD: f32 = 20.0;

/// The nine OS names of the OI1 pack — each resolves through the real
/// `OsIcon::from_os_name` mapping to its authentic mark.
const OS_NAMES: [&str; 9] = [
    "Arch Linux",
    "Ubuntu 24.04",
    "Debian GNU/Linux 12",
    "Fedora Linux 41",
    "NixOS 24.05",
    "Linux",
    "macOS 14.5",
    "Windows 11 Pro",
    "FreeBSD 14.1",
];

/// OI2 target: theme installed (Exo resolves offscreen); one mock snapshot
/// per OS with the hostname set to the OS name so every band self-labels.
pub(super) fn build_os_icons(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let snaps = OS_NAMES
        .iter()
        .map(|name| {
            let mut snap = ott_core::MockTelemetryProvider::new().system_info();
            snap.os_name = Some((*name).to_owned());
            snap.hostname = Some((*name).to_owned());
            snap
        })
        .collect();
    PreviewApp::OsIcons(snaps)
}

/// OI2 target: painter-only and deterministic — one frame paints the sheet,
/// ready for `render()` (the texture upload lands there).
pub(super) fn run_os_icons(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// The sheet: nine real identity bands stacked on a BG canvas, each at the
/// Alt 3 band width (canvas − 2·pad) and the real [`IDENTITY_BAND`] height —
/// the crest, title, subtitle, meta and closing rule exactly as production
/// paints them.
pub(super) fn paint_os_icons_sheet(ui: &mut egui::Ui, snaps: &[ott_core::SystemInfoSnapshot]) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    let band_w = screen.width() - 2.0 * SHEET_PAD;
    for (i, snap) in snaps.iter().enumerate() {
        let band = egui::Rect::from_min_size(
            egui::pos2(
                SHEET_PAD,
                SHEET_PAD + i as f32 * ott_ui::widgets::sysinfo::IDENTITY_BAND,
            ),
            egui::vec2(band_w, ott_ui::widgets::sysinfo::IDENTITY_BAND),
        );
        ott_ui::widgets::sysinfo::paint_identity(ui, band, snap);
    }
}
