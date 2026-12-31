//! DD5/DF4/Q6: the Disk Deep-Dive shell dispatch — the P0.0 line-budget
//! split of `overlays.rs` (the `file_usage.rs` pattern): the overlay
//! *state* lives in [`super::overlays::Overlays`], the click resolution +
//! open/paint dispatch lives here.
//!
//! Contract:
//!
//! - **Click** resolves a panel label onto the disk the Deep-Dive opens:
//!   the parent physical disk (`parent_disk_for`), the macOS volume owner
//!   (DF3), or — DF4 — a `dm-*`/`mapper/*` dm-crypt/LUKS/LVM row's
//!   backing physical disk + pre-selected backing partition. A label no
//!   path resolves opens nothing, never a guessed disk.
//! - **Q6:** a dm click also carries the clicked volume's mount point
//!   ([`dm_mount_overlay`]) — the deep-dive's inspector rides it onto the
//!   pre-selected backing partition (the kernel join never mounts the
//!   LUKS container itself), so `FILE USAGE ↗` stays live for the mounted
//!   encrypted drive. Normal disk clicks never carry the overlay; it
//!   clears with the shell (close or unplug).
//! - **Paint** re-samples the inventory + SMART + usage join per frame
//!   under the never-block `try_lock` contract (a busy provider keeps the
//!   last good frame); the shell auto-closes when the disk leaves the
//!   inventory (unplug/teardown).

use eframe::egui;

use super::overlays::DiskFrame;
use super::OverTheTopApp;
use crate::widgets;

impl OverTheTopApp {
    /// DD5/DF4: resolve a clicked partition label to the disk the Deep-Dive
    /// opens + the partition to pre-select (never-block `try_lock` — a busy
    /// provider means the click opens nothing this frame, T6 contract).
    /// DF3: a volume-name miss falls through to the macOS mount-table
    /// resolver; DF4: a `dm-*`/`mapper/*` encrypted or LVM row falls
    /// through to its backing physical disk.
    pub(super) fn resolve_disk_target(&mut self, label: &str) -> Option<(String, Option<String>)> {
        let mut provider = self.provider.try_lock().ok()?;
        let disks = provider.sample_disk_inventory();
        if let Some(disk) = super::panels::parent_disk_for(label, &disks) {
            return Some((disk, None));
        }
        if let Some(disk) = ott_core::disk_deep::volume_owner(label, &disks) {
            return Some((disk, None));
        }
        ott_core::disk_deep::dm_backing(label, &disks)
            .map(|backing| (backing.disk, backing.partition))
    }

    /// Q6: the dm click's mount overlay — `(backing partition, the clicked
    /// panel row's mount point)` when the click resolved onto a pre-selected
    /// backing partition (the DF4 dm resolver's leg) and the row carries a
    /// mount; `None` for normal disk clicks, whole-disk dm clicks or a row
    /// the chart no longer knows. The deep-dive's inspector rides it onto
    /// the selected partition, keeping `FILE USAGE ↗` live for the mounted
    /// encrypted/virtual drive.
    pub(super) fn dm_mount_overlay(
        &self,
        part: Option<&str>,
        label: &str,
    ) -> Option<(String, String)> {
        let part = part?;
        let mount = self.disk_partitions.iter().find(|p| p.label == label)?;
        let mount = mount.mount_point.trim();
        (!mount.is_empty()).then(|| (part.to_owned(), mount.to_owned()))
    }

    /// DD5: open the Disk Deep-Dive shell for a clicked partition label —
    /// resolved onto the parent physical disk; the key-toggled shells
    /// yield to the click. DF4: a dm-crypt/LUKS/LVM click also queues its
    /// backing partition for pre-selection (consumed by the shell's first
    /// paint); Q6: a pre-selected click carries the volume's mount overlay
    /// so the inspector's `FILE USAGE ↗` chip stays live; a label no path
    /// resolves opens nothing.
    pub(super) fn open_disk_detail(&mut self, label: &str) {
        if let Some((disk, partition)) = self.resolve_disk_target(label) {
            let dm_mount = self.dm_mount_overlay(partition.as_deref(), label);
            self.overlays.disk_detail = Some(disk);
            self.overlays.disk_preselect = partition;
            self.overlays.disk_dm_mount = dm_mount;
            self.overlays.sysinfo_open = false;
            self.overlays.settings_open = false;
        }
    }

    /// DD5: the Disk Deep-Dive detail shell — a blob/row click on the
    /// dashboard opens it for the parent physical disk (`panels.rs`
    /// resolves the label); `Esc`/✕ closes. While open, the inventory +
    /// SMART + usage join re-sample per frame under the never-block
    /// `try_lock` contract (a busy provider keeps the last good frame),
    /// and the I/O band reads the app-owned 1 Hz [`ott_core::DiskIoTracker`]
    /// ring. Auto-closes when the disk leaves the inventory (unplug).
    pub(super) fn paint_disk_detail_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(name) = self.overlays.disk_detail.clone() else {
            return;
        };
        // T35: the process-detail modal owns the overlay slot.
        if self.overlays.process_detail.is_some() {
            return;
        }
        // FU6: the File Usage shell (launched from this sheet's `ANALYZE
        // USAGE` trigger) owns the screen while open — this shell keeps
        // its frame state frozen and yields the draw slot, resuming when
        // the child closes (Esc/✕).
        if self.overlays.file_usage.is_some() {
            return;
        }
        // Never-block re-sample while open: the guard drops before the
        // shell paints, so the frame write is a plain `&mut self` call.
        if let Ok(mut provider) = self.provider.try_lock() {
            match provider
                .sample_disk_inventory()
                .into_iter()
                .find(|d| d.name == name)
            {
                Some(disk) => {
                    let smart = provider.smart_snapshot(&disk.name).unwrap_or_else(|| {
                        ott_core::SmartSnapshot::unavailable(
                            &disk.name,
                            ott_core::SmartUnavailableReason::NoClient,
                        )
                    });
                    let usage = provider.sample_partition_usage();
                    self.overlays.disk_frame = Some(DiskFrame { disk, smart, usage });
                }
                // The disk left the inventory (unplug/teardown): close
                // cleanly instead of rendering a stale frame (the Q6 dm
                // overlay dies with the shell).
                None => {
                    self.overlays.disk_detail = None;
                    self.overlays.disk_frame = None;
                    self.overlays.disk_dm_mount = None;
                    return;
                }
            }
        }
        let Some(frame) = self.overlays.disk_frame.as_ref() else {
            // Provider busy on the very first frame: the shell simply
            // does not paint yet (never a blank flash).
            return;
        };
        // The 60 s window: the tracker ring, oldest → newest.
        let io: Vec<ott_core::DiskIoSample> = self
            .disk_io
            .history(&name)
            .map(|ring| ring.iter().copied().collect())
            .unwrap_or_default();
        let view = widgets::disk_detail::DiskDetailView {
            disk: &frame.disk,
            smart: &frame.smart,
            usage: &frame.usage,
            io: &io,
        };
        let title = widgets::disk_detail::shell_title(&name);
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            title: &title,
            meta: "",
            panel_size: egui::Vec2::new(1120.0, 720.0),
            id: "disk",
        };
        // DF4: a dm-crypt/LUKS/LVM click pre-selects its backing
        // partition — pin it into the surface's persisted UI state before
        // the first paint (one-shot: `take` clears the queue; a pin the
        // disk no longer claims degrades to the default selection).
        if let Some(part) = self.overlays.disk_preselect.take() {
            let mut state = widgets::disk_detail::load_ui_state(ui.ctx());
            state.selected_partition = Some(part);
            widgets::disk_detail::store_ui_state(ui.ctx(), &state);
        }
        // Q6: the dm volume's mount rides the pre-selected backing
        // partition's inspector — the widget gates the overlay to the
        // current selection (it clears with the shell, above).
        let dm_mount = self
            .overlays
            .disk_dm_mount
            .as_ref()
            .map(|(part, mount)| (part.as_str(), mount.as_str()));
        // FU6: the sheet's `ANALYZE USAGE` trigger hands back the clicked
        // mount point (E14 T1); the closure captures it for the dispatch
        // below.
        let mut analyzed: Option<String> = None;
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            analyzed = widgets::disk_detail::render(ui, rect, &view, dm_mount);
        });
        if close {
            self.overlays.disk_detail = None;
            self.overlays.disk_frame = None;
            self.overlays.disk_dm_mount = None;
        } else if let Some(mount) = analyzed {
            // The deep-dive sheet stays open underneath; the File Usage
            // shell stacks above it from the next paint pass.
            self.open_file_usage(&mount);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Direct-mode app over the mock provider (no poller thread — the
    /// `direct_mode_*` pins' construction).
    fn app() -> OverTheTopApp {
        let provider: crate::app::ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let config = ott_core::Config::default();
        let probes = crate::app::probes::ProbeSource::direct(&config);
        OverTheTopApp::assemble(provider, None, config, probes)
    }

    /// Q6: the dm click's mount overlay — `(backing partition, the panel
    /// row's mount)` when the resolver pre-selected a partition and the
    /// row carries a mount; a whole-disk dm click, an unknown row or a
    /// mountless row all carry no overlay.
    #[test]
    fn dm_mount_overlay_queues_the_volume_mount_for_a_preselected_click() {
        let mut app = app();
        app.disk_partitions = vec![ott_core::PartitionInfo {
            label: "mapper/MU_Holocron".to_owned(),
            mount_point: "/mnt/crypt".to_owned(),
            fs_type: "ext4".to_owned(),
            capacity: 800,
            usage: 0,
            usage_percent: 0.0,
            inodes_pct: None,
        }];
        assert_eq!(
            app.dm_mount_overlay(Some("nvme0n1p3"), "mapper/MU_Holocron"),
            Some(("nvme0n1p3".to_owned(), "/mnt/crypt".to_owned()))
        );
        // Whole-disk dm click (no pre-selection) + a row the chart no
        // longer knows …
        assert_eq!(app.dm_mount_overlay(None, "mapper/MU_Holocron"), None);
        assert_eq!(app.dm_mount_overlay(Some("nvme0n1p3"), "dm-0"), None);
        // … and a mountless row all carry no overlay.
        app.disk_partitions[0].mount_point = String::new();
        assert_eq!(
            app.dm_mount_overlay(Some("nvme0n1p3"), "mapper/MU_Holocron"),
            None
        );
    }

    /// Q6: a normal disk click opens the parent disk's deep-dive with no
    /// pre-selection and no dm overlay — the overlay is the dm resolver's
    /// leg alone (the mock inventory resolves `sdb1` onto `sdb`).
    #[test]
    fn normal_disk_click_opens_the_parent_without_a_dm_overlay() {
        let mut app = app();
        app.open_disk_detail("sdb1");
        assert_eq!(app.overlays.disk_detail.as_deref(), Some("sdb"));
        assert_eq!(app.overlays.disk_preselect, None);
        assert_eq!(app.overlays.disk_dm_mount, None);
    }
}
