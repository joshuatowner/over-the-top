//! SI2 unit tests: the Alt 3 ledger data model (Tier B rows), rhythm
//! selection, the content-fit height math and the headless render guard
//! (no wgpu needed — painter-only code).

use super::*;
use eframe::egui::Vec2;
use ott_core::MockTelemetryProvider;

fn mock_snapshot() -> SystemInfoSnapshot {
    MockTelemetryProvider::new().system_info()
}

fn row<'a>(section: &'a LedgerSection, key: &str) -> &'a str {
    section
        .rows
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("missing row {key:?} in {:?}", section.title))
        .1
        .as_str()
}

/// The mock machine maps onto the four Alt 3 sections in ledger order —
/// SYSTEM + MEMORY & SWAP paint left, CPU + STORAGE & GPU right (the
/// balanced SI-2 column pairing).
#[test]
fn mock_snapshot_section_titles() {
    let sections = ledger_sections(&mock_snapshot());
    assert_eq!(
        sections.iter().map(|s| s.title).collect::<Vec<_>>(),
        ["SYSTEM", "MEMORY & SWAP", "CPU", "STORAGE & GPU"]
    );
}

/// SYSTEM grows the SI1 Tier B identity rows (DESKTOP/BOOT MODE/BOARD/BIOS)
/// behind the v2 core rows, with the content-spec §7 mock contract values.
#[test]
fn mock_system_section_rows() {
    let sections = ledger_sections(&mock_snapshot());
    assert_eq!(
        sections[0].rows.len(),
        8,
        "SYSTEM: OS/KERNEL/HOSTNAME/UPTIME + 4 Tier B rows"
    );
    assert_eq!(row(&sections[0], "OS"), "Ott Linux rolling (mock)");
    assert_eq!(row(&sections[0], "KERNEL"), "6.9.0-ott-mock");
    assert_eq!(row(&sections[0], "HOSTNAME"), "ott-demo");
    assert_eq!(row(&sections[0], "UPTIME"), "3D 04:05:00");
    assert_eq!(row(&sections[0], "DESKTOP"), "GNOME · WAYLAND");
    assert_eq!(row(&sections[0], "BOOT MODE"), "UEFI");
    assert_eq!(row(&sections[0], "BOARD"), "ASUS PRIME X670E-P WIFI");
    assert_eq!(row(&sections[0], "BIOS"), "N3A06APS · 2024-03-12");
}

/// CPU + MEMORY & SWAP keep their v2 rows and formats untouched.
#[test]
fn mock_cpu_and_memory_rows() {
    let sections = ledger_sections(&mock_snapshot());
    assert_eq!(
        row(&sections[2], "CPU MODEL"),
        "OTT Mock Processor @ 3.60GHz"
    );
    assert_eq!(row(&sections[2], "ARCH"), "x86_64");
    assert_eq!(row(&sections[2], "CORES"), "4 / 8 THREADS");
    assert_eq!(row(&sections[2], "MAX FREQUENCY"), "3.60 GHz");
    assert_eq!(row(&sections[1], "RAM TOTAL"), "16.0 GiB");
    assert_eq!(row(&sections[1], "SWAP TOTAL"), "4.00 GiB");
}

/// STORAGE & GPU grows the Tier B device rows (GPU DRIVER/DISPLAY/LOCAL IP)
/// ahead of the disk rows.
#[test]
fn mock_storage_and_gpu_rows() {
    let sections = ledger_sections(&mock_snapshot());
    assert_eq!(
        sections[3].rows.len(),
        6,
        "STORAGE & GPU: 4 device rows + the mock's two disks"
    );
    assert_eq!(row(&sections[3], "GPU MODEL"), "OTT Mock GPU 8G");
    assert_eq!(row(&sections[3], "GPU DRIVER"), "NVIDIA 550.54");
    assert_eq!(row(&sections[3], "DISPLAY"), "2560 × 1440");
    assert_eq!(row(&sections[3], "LOCAL IP"), "192.168.1.42");
    assert_eq!(row(&sections[3], "SDB2"), "1.8 TB · fuseblk · HDD");
    assert_eq!(row(&sections[3], "NVME0N1P6"), "745.6 GB · ext4 · SSD");
}

/// The all-unavailable snapshot degrades every row to `Unavailable` — the
/// ledger keeps its rhythm, no blanks or panics (S2 graceful fallbacks).
/// Tier B device rows stay present with the placeholder (never dropped).
#[test]
fn unavailable_snapshot_degrades_to_placeholders() {
    let snap = SystemInfoSnapshot::unavailable();
    let sections = ledger_sections(&snap);
    for section in &sections {
        assert!(!section.rows.is_empty());
        for (key, value) in &section.rows {
            assert_eq!(value, "Unavailable", "{} {key} row", section.title);
        }
    }
    assert_eq!(sections[0].rows.len(), 8);
    assert_eq!(
        sections[3].rows.len(),
        4,
        "GPU MODEL/GPU DRIVER/DISPLAY/LOCAL IP rows, no disks"
    );
}

/// The compact ladder drives the Alt 3 modal spec sheet; tall (full
/// viewport) content rects switch to the roomy D2 alt-2 rhythm.
#[test]
fn rhythm_follows_content_rect_height() {
    let modal = Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 512.0));
    assert_eq!(LedgerRhythm::for_rect(modal), LedgerRhythm::COMPACT);
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 831.0));
    assert_eq!(LedgerRhythm::for_rect(full), LedgerRhythm::ROOMY);
    // The boundary itself is roomy (short-side bound, C3 §2 style).
    let boundary = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, ROOMY_MIN_HEIGHT));
    assert_eq!(LedgerRhythm::for_rect(boundary), LedgerRhythm::ROOMY);
}

/// SI2/SI3: the fitted height tracks the real Alt 3 arithmetic — identity
/// band + section lead + the taller painted column at the compact rhythm
/// (the balanced SI-2 split lands both columns at 354 with the mock's
/// two-disk right column) + footer band + Tier C note band; each extra disk
/// row grows its column by exactly one row pitch, and the fit follows the
/// disk column once it overtakes the left.
#[test]
fn fitted_height_tracks_sections_and_disk_rows() {
    let snap = mock_snapshot();
    let compact = LedgerRhythm::COMPACT;
    let sections = ledger_sections(&snap);
    assert_eq!(columns_height(&sections, &compact), 354.0);
    let content = content_height(&snap, &compact);
    assert_eq!(
        content,
        IDENTITY_BAND + SECTION_LEAD + 354.0 + FOOTER_BAND + NOTE_BAND
    );
    let mut busy = snap.clone();
    for i in 0..5 {
        busy.disks.push(ott_core::DiskSummary {
            name: format!("sd{i}"),
            total_bytes: 1 << 30,
            fs_type: "ext4".into(),
            kind: Some("SSD".into()),
        });
    }
    let busy_sections = ledger_sections(&busy);
    assert_eq!(
        column_height(&busy_sections[2..4], &compact) - column_height(&sections[2..4], &compact),
        5.0 * compact.row_pitch,
        "five more disks add five row pitches to the right column"
    );
    // 354 + 5·26 = 484 > 354 → the fitted height now follows the disk column.
    assert_eq!(columns_height(&busy_sections, &compact), 484.0);
}

/// SI2/SI3: the value zone clamps per column width so the 640px reference's
/// ~290px columns keep their keys legible, while roomy columns keep the
/// rhythm's full zone untouched. (SI-1: the per-row value zone widens past
/// this floor against the measured key — pinned by the render test below.)
#[test]
fn value_zone_clamps_on_narrow_columns() {
    let compact = LedgerRhythm::COMPACT;
    // 640px reference sheet: (640 − 20 pad − 20 gap) / 2 = 300px columns.
    let narrow = super::ledger::value_zone_for(300.0, &compact);
    assert_eq!(
        narrow, 160.0,
        "290→300px columns clamp to 140px key reserve"
    );
    assert!(
        300.0 - narrow - 12.0 >= 128.0,
        "the key zone must stay wide enough for MAX FREQUENCY"
    );
    // The 960px modal's columns ((920 − 20) / 2 = 450): the clamp is inert.
    assert_eq!(
        super::ledger::value_zone_for(450.0, &compact),
        compact.value_zone
    );
}

/// Headless render guard: both surfaces, a starved rect (the ledger body
/// scrolls beneath the pinned footer/note) and a degenerate zero rect paint
/// without panicking on a bare egui context (no wgpu, no widgets).
#[test]
fn render_sysinfo_is_panic_free_headless() {
    let ctx = egui::Context::default();
    let snap = mock_snapshot();
    for rect in [
        Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 512.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 831.0)),
        // Alt 3 compact width (the 640px reference surface): narrow columns
        // exercise the key/value zone truncation.
        Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 478.0)),
        // B6: starved rect — cannot hold the identity band + columns +
        // footer/note bands, so the scroll branch takes over.
        Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 200.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::ZERO),
    ] {
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("sysinfo_render"),
            egui::UiBuilder::new().max_rect(rect),
        );
        render_sysinfo(&mut ui, rect, &snap);
    }
}

/// SI2: the DISPLAY row reads the live viewport when the provider left it
/// `None` (content spec §3.4 — a UI-layer read); a mock-supplied value and
/// a headless (viewport-less) context both resolve without panicking.
#[test]
fn display_row_fills_from_viewport() {
    let snap = mock_snapshot();
    let ctx = egui::Context::default();
    // Mock already carries the contract value — it is never overwritten.
    let kept = with_display_res(&snap, &ctx);
    assert_eq!(kept.display_res.as_deref(), Some("2560 × 1440"));
    // A fresh context reports no usable viewport → clean `None` (the row
    // then degrades to `Unavailable` through `ledger_sections`).
    let mut bare = SystemInfoSnapshot::unavailable();
    bare.display_res = None;
    let filled = with_display_res(&bare, &ctx);
    assert!(
        filled.display_res.is_none(),
        "a viewport-less context must not invent a DISPLAY: {:?}",
        filled.display_res
    );
    // Everything else rides through the fill untouched.
    assert_eq!(filled.hostname, bare.hostname);
    assert_eq!(filled.disks.len(), bare.disks.len());
}

/// QW8b/N3: the fitted sheet's row-pitch stretch absorbs the body slack
/// evenly, capped at [`ROW_STRETCH_CAP`]; exact fit, overflow and empty
/// sections carry no stretch (the content-fitted modal keeps its rhythm).
#[test]
fn row_stretch_absorbs_slack_within_the_cap() {
    // 40px slack across 20 rows → +2px per row.
    assert!((row_stretch(400.0, 440.0, 20) - 2.0).abs() < 1e-6);
    // A slack that would exceed the cap is clamped.
    assert!((row_stretch(100.0, 1000.0, 10) - ROW_STRETCH_CAP).abs() < 1e-6);
    // Exact fit, overflow and no rows: natural rhythm.
    assert_eq!(row_stretch(440.0, 440.0, 20), 0.0);
    assert_eq!(row_stretch(500.0, 440.0, 20), 0.0);
    assert_eq!(row_stretch(400.0, 440.0, 0), 0.0);
}
