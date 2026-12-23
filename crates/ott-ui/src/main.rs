//! Over-the-Top native GPU dashboard (egui/eframe).
//!
//! Usage: `ott-ui [--demo]`
//!   (no flag)  live `sysinfo` telemetry via a background polling thread.
//!   `--demo`   deterministic [`MockTelemetryProvider`], animated on a
//!              timed repaint at the configured poll interval.

use std::sync::{Arc, Mutex};

use ott_ui::app::OverTheTopApp;

fn main() -> eframe::Result<()> {
    let demo = std::env::args().any(|a| a == "--demo");

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Over-the-Top")
        .with_inner_size([1280.0, 800.0]);

    // Headless environments (CI) have no GPU/window system; fall back to
    // a 1x1 softbuffer viewport instead of aborting.
    if std::env::var_os("OTT_HEADLESS").is_some() {
        viewport = viewport.with_inner_size([1.0, 1.0]);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..eframe::NativeOptions::default()
    };

    if demo {
        eframe::run_native(
            "Over-the-Top",
            options,
            Box::new(|cc| {
                let provider: ott_ui::app::ProviderHandle =
                    Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
                Ok(Box::new(OverTheTopApp::with_demo_provider(cc, provider)))
            }),
        )
    } else {
        eframe::run_native(
            "Over-the-Top",
            options,
            Box::new(|cc| Ok(Box::new(OverTheTopApp::new(cc)))),
        )
    }
}
