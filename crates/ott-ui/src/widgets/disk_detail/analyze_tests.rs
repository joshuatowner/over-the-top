//! FU6 trigger contract tests (split out of `tests.rs` for the line
//! budget): the `analyze_target` primary-mount resolution, the chip
//! label/geometry grammar, and the painted interaction (click hands the
//! mount point back, hover claims the pointing hand) through the
//! two-pass click harness.

use eframe::egui::{self, Pos2, Rect};

use ott_core::{
    mock_partition_usage, DiskInventoryProvider as _, MockDiskInventory, MockSmartBackend,
    PhysicalDisk, SmartBackend as _,
};

use crate::widgets::testutil::{click_at, cursor_icon_at};

use super::partitions::{
    analyze_chip_for, analyze_chip_label, analyze_chip_rect, analyze_target, paint_partitions,
    ANALYZE_CHIP_H,
};
use super::DiskDetailView;

/// The sda fixture: two mounted partitions, sda2 `/home` the largest.
fn sda_fixtures() -> (
    PhysicalDisk,
    ott_core::SmartSnapshot,
    Vec<ott_core::PartitionUsage>,
) {
    let disk = MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == "sda")
        .expect("mock sda");
    let usage = mock_partition_usage("sda");
    let smart = MockSmartBackend::standard()
        .smart_for("sda")
        .expect("mock sda smart");
    (disk, smart, usage)
}

/// A theme-installed context for the measure-then-paint chip geometry.
fn themed_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

/// FU6: the trigger targets the **largest** mounted partition — the
/// "where did the space go" volume (nvme0n1 → `/`, sda → `/home`,
/// sdb → `/data`); an unmounted disk targets nothing and the chip hides.
#[test]
fn analyze_target_picks_the_largest_mount() {
    let inventory = MockDiskInventory::standard().scan_disks();
    for (name, expect) in [
        ("nvme0n1", ("nvme0n1p3", "/")),
        ("sda", ("sda2", "/home")),
        ("sdb", ("sdb1", "/data")),
    ] {
        let disk = inventory
            .iter()
            .find(|d| d.name == name)
            .expect("mock disk");
        let usage = mock_partition_usage(name);
        assert_eq!(
            analyze_target(disk, &usage),
            Some(expect),
            "{name} primary mount"
        );
    }
    // Unmounted: no target, the chip hides (degrade, never block).
    let sdb = inventory
        .iter()
        .find(|d| d.name == "sdb")
        .expect("mock sdb");
    assert_eq!(analyze_target(sdb, &[]), None);
}

/// FU6: ties keep the first partition in LBA order (deterministic), and
/// whitespace-only mounts are not mounts.
#[test]
fn analyze_target_ties_and_blanks() {
    let part = |name: &str| ott_core::DiskPartition {
        name: name.to_owned(),
        size_bytes: 100,
        start_sector: 0,
    };
    let disk = PhysicalDisk {
        name: "vdx".to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: ott_core::Bus::Unknown,
        disk_class: ott_core::DiskClass::Unknown,
        size_bytes: 0,
        rotational: None,
        removable: false,
        partitions: vec![part("vdx1"), part("vdx2")],
    };
    let usage = vec![
        ott_core::PartitionUsage {
            name: "vdx1".to_owned(),
            mount: Some("  ".to_owned()),
            fs_type: None,
            usage_pct: None,
        },
        ott_core::PartitionUsage {
            name: "vdx2".to_owned(),
            mount: Some("/two".to_owned()),
            fs_type: None,
            usage_pct: None,
        },
    ];
    // Equal sizes + the blank first mount → vdx2 `/two` wins; had the
    // blank slipped through, the tie would have kept `vdx1` instead.
    assert_eq!(analyze_target(&disk, &usage), Some(("vdx2", "/two")));
}

/// FU6: the chip label is upper-case micro-caps over the mount
/// (`ANALYZE USAGE · /HOME`), and the rect is right-anchored on the P0.1
/// annunciator height.
#[test]
fn analyze_chip_label_and_rect_grammar() {
    assert_eq!(analyze_chip_label("/home"), "ANALYZE USAGE · /HOME");
    // PA5 DD-2: the root mount reads as the word ROOT, never a stray slash.
    assert_eq!(analyze_chip_label("/"), "ANALYZE USAGE · ROOT");
    let ctx = themed_ctx();
    let rect = analyze_chip_rect(&ctx, 564.0, 16.0, "ANALYZE USAGE · /HOME");
    assert_eq!(rect.max.x, 564.0, "right-anchored");
    assert_eq!(rect.height(), ANALYZE_CHIP_H);
    assert!(rect.min.x < rect.max.x, "non-degenerate width");
}

/// FU6 painted interaction: the chip click hands the primary mount back
/// to the caller (the app layer launches the File Usage shell from it)
/// and the hover claims the pointing hand; an unmounted disk paints no
/// chip and stays inert.
#[test]
fn analyze_chip_clicks_and_hovers() {
    let (disk, smart, usage) = sda_fixtures();
    let view = DiskDetailView {
        disk: &disk,
        smart: &smart,
        usage: &usage,
        io: &[],
    };
    // A body rect with the r2 left-column width.
    let section = Rect::from_min_size(Pos2::ZERO, egui::vec2(588.5, 300.0));
    let ctx = themed_ctx();
    let (chip, mount) = analyze_chip_for(&ctx, section, &disk, &usage).expect("chip fits");
    assert_eq!(mount, "/home");
    // Click: the mount point comes back through `paint_partitions`.
    let mut analyzed: Option<String> = None;
    click_at(section, chip.center(), |ui| {
        analyzed = paint_partitions(ui, section, &view);
    });
    assert_eq!(analyzed.as_deref(), Some("/home"));
    // Hover: the pointing-hand cursor claims the pointer.
    let cursor = cursor_icon_at(section, chip.center(), |ui| {
        let _ = paint_partitions(ui, section, &view);
    });
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
    // Unmounted: no chip resolves and the section stays inert.
    let bare = DiskDetailView {
        disk: &disk,
        smart: &smart,
        usage: &[],
        io: &[],
    };
    assert!(analyze_chip_for(&ctx, section, &disk, &[]).is_none());
    let mut inert = Some(String::new());
    click_at(section, chip.center(), |ui| {
        inert = paint_partitions(ui, section, &bare);
    });
    assert_eq!(inert, None);
}
