//! DD5 painted click-chain pins: the two chains that wire the redesigned
//! surface together — a small Space Map tile pinning the Selected
//! Partition Inspector (and following its `FILE USAGE ↗` target), and the
//! S2 `SMART ↗` micro-link opening the dedicated sub-view whose
//! `← BACK TO OVERVIEW` chip closes it. The painters' click geometry is
//! shared with these pins through the pure resolvers
//! ([`hero::health_link_layout`], [`inspector::file_usage_chip`],
//! [`smart_view::back_chip_rect`]), so a painted target can never drift
//! from the clicked one.

use eframe::egui::{self, Pos2, Rect, Vec2};

use ott_core::{
    mock_partition_usage, DiskInventoryProvider as _, MockDiskInventory, MockSmartBackend,
    PhysicalDisk, SmartBackend as _, SmartSnapshot,
};

use crate::widgets::testutil::click_at;

use super::{hero, inspector, partitions, smart_view, spacemap};
use super::{DiskDetailUiState, DiskDetailView, HERO_BAND_H};

/// The mock disk by name.
fn disk(name: &str) -> PhysicalDisk {
    MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == name)
        .expect("mock disk")
}

/// The mock SMART snapshot by name.
fn smart(name: &str) -> SmartSnapshot {
    MockSmartBackend::standard()
        .smart_for(name)
        .expect("mock smart snapshot")
}

/// A theme-installed context for the measure-then-paint chip geometry.
fn themed_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

/// DD5 pin 2: clicking the small floored `p1` EFI tile switches the
/// Selected Partition Inspector from the default `p3 /` to `p1
/// /boot/efi`, and the inspector's `FILE USAGE ↗` target follows the
/// pin (`/` → `/boot/efi`).
#[test]
fn small_tile_pin_switches_inspector_and_file_usage_target() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let s = smart("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let ctx = themed_ctx();
    // The default selection pins the highest-usage mounted p3 `/` …
    let model = inspector::inspector_model(&d, &u, None).expect("default model");
    assert_eq!(model.name, "nvme0n1p3");
    assert_eq!(model.mount.as_deref(), Some("/"));
    // … and the painted `FILE USAGE ↗` chip hands `/` back.
    let insp_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, inspector::INSPECTOR_H));
    let mut opened: Option<String> = None;
    click_at(
        insp_rect,
        inspector::file_usage_chip(&ctx, insp_rect).center(),
        |ui| {
            opened = inspector::paint_inspector(ui, insp_rect, &model, None);
        },
    );
    assert_eq!(opened.as_deref(), Some("/"));
    // Clicking the small floored p1 EFI tile pins it …
    let map_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, partitions::MAP_BAND_H));
    let weights: Vec<f64> = partitions::space_tiles(&d, &u)
        .iter()
        .map(|t| t.size_bytes as f64)
        .collect();
    let slots = partitions::water_fill(
        map_rect.width(),
        &weights,
        partitions::MIN_TILE_W,
        partitions::TILE_GAP,
    );
    assert!(slots[0].floored, "p1 is the floored small tile");
    let first = Rect::from_min_size(
        Pos2::new(map_rect.min.x, map_rect.min.y + partitions::TILE_TOP),
        Vec2::new(slots[0].width, partitions::TILE_H),
    );
    let mut state = DiskDetailUiState::default();
    click_at(map_rect, first.center(), |ui| {
        spacemap::paint_space_map(ui, map_rect, &view, &mut state);
    });
    assert_eq!(state.selected_partition.as_deref(), Some("nvme0n1p1"));
    // … the inspector now pins p1 and the FILE USAGE target follows.
    let model =
        inspector::inspector_model(&d, &u, state.selected_partition.as_deref()).expect("pinned");
    assert_eq!(model.name, "nvme0n1p1");
    assert_eq!(model.mount.as_deref(), Some("/boot/efi"));
    let mut opened: Option<String> = None;
    click_at(
        insp_rect,
        inspector::file_usage_chip(&ctx, insp_rect).center(),
        |ui| {
            opened = inspector::paint_inspector(ui, insp_rect, &model, None);
        },
    );
    assert_eq!(opened.as_deref(), Some("/boot/efi"));
}

/// DD5 pin 3: the S2 `SMART ↗` micro-link click opens the dedicated
/// sub-view, and the sub-view's `← BACK TO OVERVIEW` chip returns to the
/// overview.
#[test]
fn smart_link_opens_subview_and_back_chip_closes_it() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let s = smart("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let ctx = themed_ctx();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 480.0));
    let band = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, HERO_BAND_H));
    // The S2 link's painted click-target on the HEALTH sub-line …
    let cells = hero::health_cells(&view);
    let link = hero::health_link_layout(&ctx, band, &cells[0].sub);
    let mut state = DiskDetailUiState::default();
    click_at(rect, link.rect.center(), |ui| {
        hero::paint_hero(ui, rect, &view, &mut state);
    });
    assert!(state.smart_subview, "the S2 click opens the sub-view");
    // … and the sub-view's ← BACK TO OVERVIEW chip closes it.
    state.smart_subview = true;
    click_at(
        rect,
        smart_view::back_chip_rect(&ctx, rect).center(),
        |ui| {
            smart_view::paint_smart_subview(ui, rect, &view, &mut state);
        },
    );
    assert!(!state.smart_subview, "the back chip returns to overview");
}
