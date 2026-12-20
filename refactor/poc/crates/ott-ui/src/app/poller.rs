//! Background telemetry poller (T6), split out of `mod.rs` to keep the app
//! module under the T24 file-size gate.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui;

use super::ProviderHandle;

/// Background telemetry poller: sends fresh snapshots over a channel and
/// requests repaints on the UI thread.
pub struct TelemetryPoller {
    rx: Receiver<ott_core::SystemSnapshot>,
    /// Drop this to stop the thread.
    stop: Option<Sender<()>>,
}

impl TelemetryPoller {
    /// Spawn a polling thread using `provider` at `interval`, requesting a
    /// repaint on every new snapshot. `egui::Context` is internally
    /// `Arc`-backed, so it is cheap and safe to move into the thread.
    pub fn spawn(provider: ProviderHandle, interval: Duration, ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();

        std::thread::Builder::new()
            .name("ott-telemetry".into())
            .spawn(move || {
                loop {
                    let snapshot = {
                        // Poison-safe: snapshots are plain data.
                        let mut p = provider.lock().unwrap_or_else(|e| e.into_inner());
                        p.sample()
                    };
                    if tx.send(snapshot).is_err() {
                        break; // UI gone.
                    }
                    ctx.request_repaint();
                    // Sleep the poll interval, waking early if asked to stop.
                    if stop_rx.recv_timeout(interval).is_ok() {
                        break;
                    }
                }
            })
            .expect("spawn telemetry thread");

        Self {
            rx,
            stop: Some(stop_tx),
        }
    }

    /// Build a poller around pre-built channels without spawning a thread.
    ///
    /// Test seam: behavioral tests deliver snapshots on demand through `rx`
    /// and verify that history advances only for those deliveries.
    pub fn from_channels(rx: Receiver<ott_core::SystemSnapshot>, stop: Option<Sender<()>>) -> Self {
        Self { rx, stop }
    }

    /// Take the newest snapshot that arrived **since the previous call**.
    ///
    /// Returns `None` when no new poll landed — plain UI repaints must never
    /// be mistaken for fresh telemetry.
    pub fn poll_new(&mut self) -> Option<ott_core::SystemSnapshot> {
        let mut newest = None;
        while let Ok(snapshot) = self.rx.try_recv() {
            newest = Some(snapshot);
        }
        newest
    }
}

impl Drop for TelemetryPoller {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
