//! FU6: the File Usage shell dispatch — the landing surface of the Disk
//! Deep-Dive `ANALYZE USAGE` trigger (E14 §2 T1: "scan root = that mount
//! point"). Split out of `overlays.rs` for the line budget (P0.0 pattern):
//! the overlay *state* lives in [`super::overlays`], the open/drain/paint
//! dispatch lives here.
//!
//! Contract:
//!
//! - **Open** launches a real background [`ott_core::ScanJob`] over the
//!   mount point (the pool walker, HDD auto-degrade via
//!   [`ott_core::recommended_workers`]); the volume label rides the
//!   mounted partition's capacity from the last good deep-dive frame —
//!   best-effort, degrading to `—` and never blocking (E14 per-field
//!   honesty). The test/preview seam swaps in the deterministic
//!   [`ott_core::MockFileUsage`] walker (E12 §6.3 loop convention).
//! - **Drain** is the never-block per-frame event pump (E12 §5.3): the
//!   widget's cancel request reaches the job first, then every ready
//!   event is applied in one pass; the terminal event ends the scan and
//!   drops the job handle.
//! - **Close** (`Esc`/✕ via the shell) drops the overlay — `ScanJob`'s
//!   `Drop` cancels the walker thread (RAII, E12 §5.4), so a closed
//!   modal can never leak a scanner worker.
//!
//! Red discipline: nothing here fires `#c40606` — the File Usage surface
//! has no ≥90% / firing story (E12 palette note).

use eframe::egui;

use super::{overlays::FileUsageOverlay, OverTheTopApp};
use crate::widgets;

impl OverTheTopApp {
    /// FU6: open the File Usage shell scoped to `mount` — the Disk
    /// Deep-Dive `ANALYZE USAGE` trigger (E14 T1) over the production
    /// pool walker.
    pub(super) fn open_file_usage(&mut self, mount: &str) {
        self.open_file_usage_scan(ott_core::PoolWalker, mount);
    }

    /// FU6 seam: open over an explicit walker — the deterministic
    /// [`ott_core::MockFileUsage`] in tests/preview, the pool walker in
    /// production (the `ScanWalker` seam, E12 §5.4). Re-triggering swaps
    /// the instance in place (E14: one shell, content swapped).
    pub(super) fn open_file_usage_scan(
        &mut self,
        walker: impl ott_core::ScanWalker + 'static,
        mount: &str,
    ) {
        let mut state = widgets::file_usage::FileUsageState::new(mount);
        if let Some((volume, used, total)) = self.mount_stats(mount) {
            state.set_volume(volume);
            state.set_partition(used, total);
        }
        let options = ott_core::ScanOptions {
            workers: ott_core::recommended_workers(std::path::Path::new(mount)),
            ..ott_core::ScanOptions::default()
        };
        let job = ott_core::ScanJob::start_with(walker, mount, options);
        self.overlays.file_usage = Some(FileUsageOverlay {
            state,
            job: Some(job),
        });
    }

    /// FU6/FU2: the mounted volume's real stats for a mount scan — the
    /// capacity label + used/total bytes off the last good deep-dive
    /// frame's statvfs join (best-effort; `None` degrades the volume label
    /// to `—` and hides the FU2 partition band, never blocks — E14 §2).
    /// `used` rides the join's used-percent against the partition capacity.
    fn mount_stats(&self, mount: &str) -> Option<(String, u64, u64)> {
        let frame = self.overlays.disk_frame.as_ref()?;
        let part = frame.disk.partitions.iter().find(|p| {
            frame
                .usage
                .iter()
                .any(|u| u.name == p.name && u.mount.as_deref() == Some(mount))
        })?;
        let usage = frame
            .usage
            .iter()
            .find(|u| u.name == part.name && u.mount.as_deref() == Some(mount))?;
        let pct = usage.usage_pct?;
        let total = part.size_bytes;
        let used = (pct as f64 / 100.0 * total as f64) as u64;
        Some((crate::format::format_binary_bytes(total), used, total))
    }

    /// FU6: advance the open scan — honour the widget's cancel request,
    /// then drain every ready event into the state (never blocks; one
    /// pass per frame, E12 §5.3). The terminal event ends the scan and
    /// drops the job handle; `None` afterwards means "nothing ready".
    pub(super) fn drain_file_usage(&mut self) {
        let Some(overlay) = self.overlays.file_usage.as_mut() else {
            return;
        };
        // The CANCEL seam: the widget's request reaches the job before
        // this frame's drain (the walker observes it within one dir).
        if overlay.state.take_cancel_request() {
            if let Some(job) = &overlay.job {
                job.cancel();
            }
        }
        let mut job = overlay.job.take();
        let mut terminal = false;
        while let Some(j) = &job {
            match j.try_recv() {
                Some(ev) => {
                    terminal = matches!(
                        ev,
                        ott_core::ScanEvent::Done(_)
                            | ott_core::ScanEvent::Cancelled(_)
                            | ott_core::ScanEvent::Failed { .. }
                    );
                    overlay.state.apply(&ev);
                    if terminal {
                        break;
                    }
                }
                None => break,
            }
        }
        if terminal {
            // The channel closes after the terminal event (FIFO); dropping
            // the handle past it is a no-op cancel.
            job = None;
        }
        overlay.job = job;
    }

    /// FU6: paints the File Usage shell — the shared `detail_shell`
    /// chrome over [`widgets::file_usage::render`]. The FU chrome band
    /// draws its own meta beside the title (P0.1 `header_slots` grammar),
    /// so the shell meta slot stays empty. `Esc`/✕ closes and drops the
    /// scan job (RAII cancel); the T35 process modal keeps the slot.
    pub(super) fn paint_file_usage_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        if self.overlays.process_detail.is_some() || self.overlays.file_usage.is_none() {
            return;
        }
        self.drain_file_usage();
        let Some(mut overlay) = self.overlays.file_usage.take() else {
            return;
        };
        let opener = widgets::file_usage::NoopReveal;
        // FU3/FU4: the viz painters read the FU1 config depths (the
        // effective accessors keep a hand-built config inside its band).
        let depths = widgets::file_usage::viz::VizDepths {
            sunburst: self.config.effective_sunburst_depth(),
            treemap: self.config.effective_treemap_depth(),
        };
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            title: widgets::file_usage::TITLE,
            meta: "",
            panel_size: egui::Vec2::new(1120.0, 720.0),
            id: "file_usage",
        };
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            widgets::file_usage::render(ui, rect, &mut overlay.state, &opener, depths)
        });
        if !close {
            self.overlays.file_usage = Some(overlay);
        }
        // Closed: the overlay (and its job) drops here — RAII cancel.
    }
}
