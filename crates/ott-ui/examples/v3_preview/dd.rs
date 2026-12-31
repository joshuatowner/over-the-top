//! DD4/DD5/DF1: the Disk Deep-Dive preview targets — the §6 three-disk
//! mock stories plus the DF1 **live host** shot (the real `SysinfoProvider`
//! with the live `/proc/self/mounts` usage join), split out of `main.rs`
//! for the line budget.

use eframe::egui;
use egui_kittest::Harness;
use ott_core::{DiskInventoryProvider, SmartBackend, TelemetryProvider};

use super::PreviewApp;

/// DD4/DD5: one §6 mock disk resolved from the deterministic DD1/DD3
/// mocks + the DD4 usage join + the r2 I/O narrative, rendered through
/// the real `detail_shell`.
pub fn paint_disk_detail(ui: &mut egui::Ui, name: &str) {
    let mut inventory = ott_core::MockDiskInventory::standard();
    let mut backend = ott_core::MockSmartBackend::standard();
    let Some(disk) = inventory.scan_disks().into_iter().find(|d| d.name == name) else {
        return;
    };
    let smart = backend.smart_for(&disk.name).unwrap_or_else(|| {
        ott_core::SmartSnapshot::unavailable(&disk.name, ott_core::SmartUnavailableReason::NoClient)
    });
    let usage = ott_core::mock_partition_usage(&disk.name);
    let io = super::io::io_samples(&disk.name, super::bat::unix_now_s());
    paint_disk_detail_sheet(ui, &disk, &smart, &usage, &io);
}

/// DD4 target: the deep-dive sheet with the dedicated `SMART ↗` sub-view
/// preset open — the UI state is egui temp data, so the first frame stores
/// the flag before the shell paints (the S2 trigger's destination).
pub fn paint_disk_detail_smart(ui: &mut egui::Ui, name: &str) {
    let mut inventory = ott_core::MockDiskInventory::standard();
    let mut backend = ott_core::MockSmartBackend::standard();
    let Some(disk) = inventory.scan_disks().into_iter().find(|d| d.name == name) else {
        return;
    };
    let smart = backend.smart_for(&disk.name).unwrap_or_else(|| {
        ott_core::SmartSnapshot::unavailable(&disk.name, ott_core::SmartUnavailableReason::NoClient)
    });
    let usage = ott_core::mock_partition_usage(&disk.name);
    let io = super::io::io_samples(&disk.name, super::bat::unix_now_s());
    ott_ui::widgets::disk_detail::store_ui_state(
        ui.ctx(),
        &ott_ui::widgets::disk_detail::DiskDetailUiState {
            selected_partition: None,
            smart_subview: true,
        },
    );
    paint_disk_detail_sheet(ui, &disk, &smart, &usage, &io);
}

/// DF1 target: the **real** host — the first disk of the live sysfs
/// inventory through the real `SysinfoProvider` (live `/proc/self/mounts`
/// usage join + the SA1 UDisks2 SMART backend on Linux + `udisks`, the
/// honest `NoSmartBackend` degrade elsewhere). No mocks: this is the
/// blank-partition regression shot.
pub fn paint_disk_detail_live(ui: &mut egui::Ui) {
    let mut provider = ott_core::SysinfoProvider::new();
    let Some(disk) = provider.sample_disk_inventory().into_iter().next() else {
        return; // container/chroot: no inventory, nothing to verify
    };
    let smart = provider.smart_snapshot(&disk.name).unwrap_or_else(|| {
        ott_core::SmartSnapshot::unavailable(&disk.name, ott_core::SmartUnavailableReason::NoClient)
    });
    let usage = provider.sample_partition_usage();
    paint_disk_detail_sheet(ui, &disk, &smart, &usage, &[]);
}

/// The deep-dive sheet chrome shared by the mock and DF1 live targets:
/// the real `detail_shell` at the r2's full-bleed 1120×720 geometry
/// (full viewport — the in-app modal lands on the same widget via `Auto`).
fn paint_disk_detail_sheet(
    ui: &mut egui::Ui,
    disk: &ott_core::PhysicalDisk,
    smart: &ott_core::SmartSnapshot,
    usage: &[ott_core::PartitionUsage],
    io: &[ott_core::DiskIoSample],
) {
    let view = ott_ui::widgets::disk_detail::DiskDetailView {
        disk,
        smart,
        usage,
        io,
    };
    let title = ott_ui::widgets::disk_detail::shell_title(&disk.name);
    let spec = ott_ui::widgets::detail_shell::ShellSpec {
        mode: ott_core::DetailWindowMode::InlineFull,
        title: &title,
        meta: "",
        panel_size: egui::Vec2::new(1120.0, 720.0),
        id: "disk",
    };
    let _ = ott_ui::widgets::detail_shell::show_detail_shell(
        ui,
        ui.max_rect(),
        &spec,
        &mut |ui, rect| {
            // FU6: the sheet's `ANALYZE USAGE` trigger return is inert
            // in the standalone preview (no app layer behind it). Q6: the
            // dm mount overlay is app-layer state the preview never has.
            let _ = ott_ui::widgets::disk_detail::render(ui, rect, &view, None);
        },
    );
}

pub fn build_disk_detail_nvme(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetail("nvme0n1".to_owned())
}

pub fn build_disk_detail_sda(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetail("sda".to_owned())
}

pub fn build_disk_detail_sdb(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetail("sdb".to_owned())
}

/// DD4 targets: the three §6 stories with the SMART sub-view open.
pub fn build_disk_detail_smart_nvme(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetailSmart("nvme0n1".to_owned())
}

pub fn build_disk_detail_smart_sda(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetailSmart("sda".to_owned())
}

pub fn build_disk_detail_smart_sdb(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetailSmart("sdb".to_owned())
}

/// DF1 target: the live host sheet (the real provider, no mocks).
pub fn build_disk_detail_live(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::DiskDetailLive
}

/// DD4/DD5/DF1 target: the sheet paints in one frame, ready for
/// `render()` (the live target's usage percents vary per host, but the
/// frame plan stays a single step).
pub fn run_disk_detail(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}
