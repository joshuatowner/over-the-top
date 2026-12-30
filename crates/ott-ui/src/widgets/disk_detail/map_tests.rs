//! DD2 Space Map contract tests: the water-filling min-floor allocator
//! (sum-equals-available + floored flags), the tile model / label grammar,
//! the `FREE` tail threshold, the selection resolvers, the red-usage ink
//! discipline, the hatch clip and the painted click-pin interaction.

use eframe::egui::{Pos2, Rect, Vec2};

use ott_core::{
    mock_partition_usage, DiskInventoryProvider as _, DiskPartition, MockDiskInventory,
    MockSmartBackend, PhysicalDisk, SmartBackend as _,
};

use crate::widgets::testutil::click_at;

use super::partitions;
use super::{DiskDetailUiState, DiskDetailView};

/// The mock disk by name.
fn disk(name: &str) -> PhysicalDisk {
    MockDiskInventory::standard()
        .scan_disks()
        .into_iter()
        .find(|d| d.name == name)
        .expect("mock disk")
}

/// The mock SMART snapshot by name.
fn smart(name: &str) -> ott_core::SmartSnapshot {
    MockSmartBackend::standard()
        .smart_for(name)
        .expect("mock smart snapshot")
}

#[test]
fn water_fill_floors_small_tiles_and_sums_to_available() {
    // The A1 mock's tile weights: 512M, 16M, 16G, 512G, 256G, 1T across
    // 1180 px with 4 px gutters.
    let weights = [
        512.0f64 * 1024.0 * 1024.0,
        16.0 * 1024.0 * 1024.0,
        16.0 * 1024.0 * 1024.0 * 1024.0,
        512.0 * 1024.0 * 1024.0 * 1024.0,
        256.0 * 1024.0 * 1024.0 * 1024.0,
        1024.0 * 1024.0 * 1024.0 * 1024.0,
    ];
    let slots = partitions::water_fill(
        1180.0,
        &weights,
        partitions::MIN_TILE_W,
        partitions::TILE_GAP,
    );
    assert_eq!(slots.len(), weights.len());
    // The allocator's contract: widths + gutters fill the available width.
    let drawn: f32 = slots.iter().map(|s| s.width).sum::<f32>()
        + (weights.len() - 1) as f32 * partitions::TILE_GAP;
    assert!((drawn - 1180.0).abs() < 0.01, "drawn {drawn}");
    // The tiny tiles floor at the min width; the 1T tile stays proportional
    // and out-grows the 512G one.
    for i in [0usize, 1, 2] {
        assert!(slots[i].floored, "tile {i} floors");
        assert!((slots[i].width - partitions::MIN_TILE_W).abs() < 0.01);
    }
    assert!(!slots[3].floored && !slots[5].floored);
    assert!(slots[5].width > slots[3].width, "1T > 512G share");
}

#[test]
fn water_fill_degrades_when_the_floor_cannot_fit() {
    // 6 tiles of a 66 px floor cannot hold 200 px: pure proportional,
    // never a spill, never a fake floor.
    let weights = [1.0f64; 6];
    let slots = partitions::water_fill(
        200.0,
        &weights,
        partitions::MIN_TILE_W,
        partitions::TILE_GAP,
    );
    let drawn: f32 = slots.iter().map(|s| s.width).sum::<f32>() + 5.0 * partitions::TILE_GAP;
    assert!((drawn - 200.0).abs() < 0.01, "drawn {drawn}");
    assert!(slots.iter().all(|s| !s.floored));
    // Degenerate inputs stay honest.
    assert!(partitions::water_fill(500.0, &[], 66.0, 4.0).is_empty());
    let zero = partitions::water_fill(500.0, &[0.0, 0.0], 66.0, 4.0);
    assert_eq!(zero.len(), 2);
    assert!(zero.iter().all(|s| s.width == 0.0));
}

#[test]
fn compact_size_matches_the_mock_tile_grammar() {
    assert_eq!(partitions::compact_size(512 * 1024 * 1024), "512M");
    assert_eq!(partitions::compact_size(16 * 1024 * 1024), "16M");
    assert_eq!(partitions::compact_size(16 * 1024 * 1024 * 1024), "16G");
    assert_eq!(
        partitions::compact_size((54.5 * 1024.0 * 1024.0 * 1024.0) as u64),
        "54.5G"
    );
    assert_eq!(partitions::compact_size(1024 * 1024 * 1024 * 1024), "1T");
}

#[test]
fn space_tiles_join_the_usage_story_and_label_honestly() {
    let d = disk("nvme0n1");
    let u = mock_partition_usage("nvme0n1");
    let tiles = partitions::space_tiles(&d, &u);
    assert_eq!(
        tiles.len(),
        3,
        "no FREE tail: the mock disk is fully allocated"
    );
    assert_eq!(tiles[0].label, "EFI");
    assert_eq!(tiles[0].mount.as_deref(), Some("/boot/efi"));
    assert_eq!(tiles[0].usage_pct, Some(34.0));
    assert!(!tiles[0].critical);
    // p2: unmounted msftres — MSR label, no story, never a guess.
    assert_eq!(tiles[1].label, "MSR");
    assert_eq!(tiles[1].mount, None);
    assert_eq!(tiles[1].usage_pct, None);
    assert!(!tiles[1].is_free);
    assert_eq!(tiles[2].label, "p3");
    assert_eq!(tiles[2].usage_pct, Some(62.0));
    // sda carries the §6 red-usage story on the joined tile.
    let (sd, su) = (disk("sda"), mock_partition_usage("sda"));
    let tiles = partitions::space_tiles(&sd, &su);
    assert!(tiles[1].critical && tiles[1].usage_pct == Some(91.0));
    assert!(!tiles[0].critical);
}

#[test]
fn free_tail_appears_only_above_one_mib() {
    let part = |name: &str, size: u64| DiskPartition {
        name: name.to_owned(),
        size_bytes: size,
        start_sector: 0,
        partname: None,
        fs_type: None,
        fs_label: None,
    };
    let mut d = PhysicalDisk {
        name: "vdx".to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: ott_core::Bus::Unknown,
        disk_class: ott_core::DiskClass::Unknown,
        size_bytes: 100 * 1024 * 1024,
        rotational: None,
        removable: false,
        partitions: vec![part("vdx1", 64 * 1024 * 1024)],
    };
    // 36 MiB unallocated > 1 MiB → the FREE tail joins the map.
    let tiles = partitions::space_tiles(&d, &[]);
    assert_eq!(tiles.len(), 2);
    assert!(tiles[1].is_free);
    assert_eq!(tiles[1].label, "FREE");
    assert_eq!(tiles[1].size_bytes, 36 * 1024 * 1024);
    // Exactly 1 MiB unallocated does not (the mock sdb's honest remainder).
    d.size_bytes = 64 * 1024 * 1024 + partitions::FREE_MIN_BYTES;
    assert_eq!(partitions::space_tiles(&d, &[]).len(), 1);
    // The sdb mock pins the same strictness on real geometry.
    let sdb = disk("sdb");
    assert_eq!(
        partitions::allocated_and_free(&sdb).1,
        partitions::FREE_MIN_BYTES
    );
    assert_eq!(partitions::space_tiles(&sdb, &[]).len(), 1);
}

#[test]
fn tile_label_names_swap_and_efi_from_reported_fields() {
    let d = disk("nvme0n1");
    let part = d.partitions[0].clone();
    let row = ott_core::PartitionUsage {
        name: "x".to_owned(),
        mount: None,
        fs_type: Some("swap".to_owned()),
        usage_pct: None,
    };
    assert_eq!(partitions::tile_label(&d, &part, Some(&row)), "SWAP");
    let row = ott_core::PartitionUsage {
        name: "x".to_owned(),
        mount: Some("[SWAP]".to_owned()),
        fs_type: None,
        usage_pct: None,
    };
    assert_eq!(partitions::tile_label(&d, &part, Some(&row)), "SWAP");
    // No story at all: the partition's own name stays honest.
    assert_eq!(partitions::tile_label(&d, &part, None), "p1");
}

/// DF5: one enriched partition row (the UDisks2 merge's output shape).
fn enriched_part(
    name: &str,
    fs: Option<&str>,
    label: Option<&str>,
    partname: Option<&str>,
) -> DiskPartition {
    DiskPartition {
        name: name.to_owned(),
        size_bytes: 64 * 1024 * 1024,
        start_sector: 0,
        partname: partname.map(str::to_owned),
        fs_type: fs.map(str::to_owned),
        fs_label: label.map(str::to_owned),
    }
}

/// DF5: an unmounted partition with the cached UDisks2 enrichment and
/// no usage row still earns its honest tile story — `msftres`/`swap`
/// name the tile and the real fs rides the meta row instead of `—`;
/// the kernel's live mount fs outranks the enrichment when both speak.
#[test]
fn unmounted_tiles_carry_the_enriched_fs_story() {
    let d = PhysicalDisk {
        name: "sdx".to_owned(),
        vendor: None,
        model: None,
        serial: None,
        bus: ott_core::Bus::Unknown,
        disk_class: ott_core::DiskClass::Unknown,
        size_bytes: 192 * 1024 * 1024,
        rotational: None,
        removable: false,
        partitions: vec![
            enriched_part(
                "sdx1",
                Some("msftres"),
                None,
                Some("Microsoft reserved partition"),
            ),
            enriched_part("sdx2", Some("swap"), None, None),
            enriched_part("sdx3", Some("ntfs"), Some("Games and Data"), None),
            enriched_part("sdx4", None, None, None),
        ],
    };
    // No usage rows at all — the unmounted seam.
    let tiles = partitions::space_tiles(&d, &[]);
    assert_eq!(tiles.len(), 4, "fully allocated: no FREE tail");
    assert_eq!(tiles[0].label, "MSR");
    assert_eq!(tiles[1].label, "SWAP");
    assert_eq!(tiles[0].fs.as_deref(), Some("msftres"));
    assert_eq!(tiles[2].fs.as_deref(), Some("ntfs"));
    // The label never leaks into the tile's fs slot — the bare
    // partition keeps `—` for both (per-field degrade).
    assert_eq!(tiles[3].label, "sdx4");
    assert_eq!(tiles[3].fs, None);
    // Mounted: the kernel's live mount fs outranks the enrichment.
    let mut mounted = d.clone();
    mounted.partitions[2].fs_type = Some("ntfs".to_owned());
    let usage = vec![ott_core::PartitionUsage {
        name: "sdx3".to_owned(),
        mount: Some("/data".to_owned()),
        fs_type: Some("fuseblk".to_owned()),
        usage_pct: Some(44.0),
    }];
    let tiles = partitions::space_tiles(&mounted, &usage);
    assert_eq!(tiles[2].fs.as_deref(), Some("fuseblk"));
    assert_eq!(tiles[2].label, "sdx3");
}

#[test]
fn selection_picks_highest_usage_then_degrades() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    // p3 `/` 62 % outranks p1 `/boot/efi` 34 %; p2 unmounted never wins.
    assert_eq!(
        partitions::default_selection(&d, &u).as_deref(),
        Some("nvme0n1p3")
    );
    let (sd, su) = (disk("sda"), mock_partition_usage("sda"));
    assert_eq!(
        partitions::default_selection(&sd, &su).as_deref(),
        Some("sda2")
    );
    // Nothing mounted: the first partition in LBA order.
    assert_eq!(
        partitions::default_selection(&d, &[]).as_deref(),
        Some("nvme0n1p1")
    );
    // A stale pin degrades to the default; a live pin stays.
    assert_eq!(
        partitions::resolve_selection(&d, &u, Some("nvme0n1p9")).as_deref(),
        Some("nvme0n1p3")
    );
    assert_eq!(
        partitions::resolve_selection(&d, &u, Some("nvme0n1p1")).as_deref(),
        Some("nvme0n1p1")
    );
    // A disk with no partitions selects nothing.
    let empty = PhysicalDisk {
        partitions: vec![],
        ..d.clone()
    };
    assert_eq!(partitions::default_selection(&empty, &[]), None);
}

#[test]
fn usage_ink_red_only_at_ninety() {
    assert_eq!(partitions::usage_ink(None), crate::theme::INK_DIM);
    assert_eq!(partitions::usage_ink(Some(89.9)), crate::theme::PRIMARY);
    assert_eq!(partitions::usage_ink(Some(90.0)), crate::theme::ERROR);
    assert_eq!(partitions::usage_ink(Some(100.0)), crate::theme::ERROR);
}

#[test]
fn header_right_line_carries_used_total_and_floor_note() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let line = partitions::map_header_right(&d, &u);
    assert!(
        line.ends_with("USED · MIN TILE 66 PX (≈ FLOORED)"),
        "{line}"
    );
    // The 2 TB mock disk reads in TiB.
    assert!(line.contains("/ 1.82 TiB"), "{line}");
}

#[test]
fn hatch_segments_stay_inside_their_rect() {
    let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(66.0, 8.0));
    let segs = partitions::hatch_45(rect, 5.0);
    assert!(!segs.is_empty(), "hatch produces segments");
    for [a, b] in segs {
        for p in [a, b] {
            assert!(p.x >= rect.min.x - 0.01 && p.x <= rect.max.x + 0.01);
            assert!(p.y >= rect.min.y - 0.01 && p.y <= rect.max.y + 0.01);
        }
    }
}

/// The painted interaction: clicking the small `p1` EFI tile pins it as the
/// selected partition (the default `p3` yields to the click).
#[test]
fn clicking_a_tile_pins_the_selection() {
    let (d, u) = (disk("nvme0n1"), mock_partition_usage("nvme0n1"));
    let s = smart("nvme0n1");
    let view = DiskDetailView {
        disk: &d,
        smart: &s,
        usage: &u,
        io: &[],
    };
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, partitions::MAP_BAND_H));
    let weights: Vec<f64> = partitions::space_tiles(&d, &u)
        .iter()
        .map(|t| t.size_bytes as f64)
        .collect();
    let slots = partitions::water_fill(
        rect.width(),
        &weights,
        partitions::MIN_TILE_W,
        partitions::TILE_GAP,
    );
    let first = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.min.y + partitions::TILE_TOP),
        Vec2::new(slots[0].width, partitions::TILE_H),
    );
    let mut state = DiskDetailUiState::default();
    click_at(rect, first.center(), |ui| {
        super::spacemap::paint_space_map(ui, rect, &view, &mut state);
    });
    assert_eq!(state.selected_partition.as_deref(), Some("nvme0n1p1"));
}
