//! SI2 identity-strip unit tests: the pure string helpers (Alt 3 reference
//! contract + graceful degradation) and the headless paint guard.

use super::*;
use eframe::egui::{self, Vec2};
use ott_core::MockTelemetryProvider;

/// The mock machine maps onto the Alt 3 reference strip: hostname caps
/// title, `OS · DESKTOP` subtitle, `BOOT · ARCH` + uptime right meta.
#[test]
fn identity_strings_match_the_alt3_reference() {
    let snap = MockTelemetryProvider::new().system_info();
    assert_eq!(identity_title(&snap), "OTT-DEMO");
    assert_eq!(identity_subtitle(&snap), "OTT LINUX · GNOME · WAYLAND");
    let [platform, uptime] = identity_meta(&snap);
    assert_eq!(platform, "UEFI · X86_64");
    assert_eq!(uptime, "UPTIME 3D 04:05:00");
}

/// The all-unavailable snapshot degrades every strip string to a clean
/// `UNAVAILABLE` placeholder — never blanks or panics (S2 contract).
#[test]
fn identity_strings_degrade_cleanly() {
    let snap = SystemInfoSnapshot::unavailable();
    assert_eq!(identity_title(&snap), "UNAVAILABLE");
    assert_eq!(identity_subtitle(&snap), "UNAVAILABLE");
    let [platform, uptime] = identity_meta(&snap);
    assert_eq!(platform, "UNAVAILABLE");
    assert_eq!(uptime, "UPTIME UNAVAILABLE");
    // Partial identity: the subtitle joins only the parts that exist.
    let mut partial = snap.clone();
    partial.os_name = Some("Ott Linux".into());
    assert_eq!(identity_subtitle(&partial), "OTT LINUX");
    partial.hostname = Some("  ".into()); // blank trims away → fallback
    assert_eq!(identity_title(&partial), "UNAVAILABLE");
}

/// Headless render guard: the strip paints on a bare egui context (no wgpu,
/// no fonts installed) at normal, band-exact and degenerate rects without
/// panicking.
#[test]
fn paint_identity_is_panic_free_headless() {
    let ctx = egui::Context::default();
    let snap = MockTelemetryProvider::new().system_info();
    for rect in [
        Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 512.0)),
        // Exactly the identity band — the closing rule lands on the edge.
        Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, IDENTITY_BAND)),
        Rect::from_min_size(Pos2::ZERO, Vec2::ZERO),
    ] {
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("identity_render"),
            egui::UiBuilder::new().max_rect(rect),
        );
        paint_identity(&mut ui, rect, &snap);
    }
}
