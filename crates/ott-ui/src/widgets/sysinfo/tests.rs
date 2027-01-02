//! W3 unit tests: the Var C grouped section model (Tier B + F6c rows), the
//! neofetch hero rows, the rhythm + responsive grid math, the unified
//! scroll content height and the headless render guard (no wgpu needed —
//! painter-only code).

use super::*;
use eframe::egui::Vec2;
use ott_core::{BatterySnapshot, BatteryState, MockBatteryProvider, MockTelemetryProvider};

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

/// The mock machine maps onto the four W3 grouped sections in grid order —
/// HARDWARE + OS & KERNEL paint left, GRAPHICS & DISPLAY + NETWORK &
/// STORAGE right on wide content (the Var C mock's split).
#[test]
fn mock_snapshot_section_titles() {
    let sections = grouped_sections(&mock_snapshot());
    assert_eq!(
        sections.iter().map(|s| s.title).collect::<Vec<_>>(),
        [
            "HARDWARE",
            "OS & KERNEL",
            "GRAPHICS & DISPLAY",
            "NETWORK & STORAGE"
        ]
    );
}

/// HARDWARE carries the board/BIOS/boot + processor + memory totals; the
/// content-spec §7 mock contract values stay untouched by the regrouping.
/// F6c adds the SYSTEM MODEL + CACHE rows; the mock's BATTERY stays
/// omitted (the desktop-launch default — the §5 omission grammar).
#[test]
fn mock_hardware_section_rows() {
    let sections = grouped_sections(&mock_snapshot());
    assert_eq!(
        sections[0].rows.len(),
        11,
        "HARDWARE: board→swap + F6c rows"
    );
    assert_eq!(row(&sections[0], "BOARD"), "ASUS PRIME X670E-P WIFI");
    assert_eq!(row(&sections[0], "BIOS"), "N3A06APS · 2024-03-12");
    assert_eq!(row(&sections[0], "SYSTEM MODEL"), "OTT Mock Workstation");
    assert_eq!(row(&sections[0], "BOOT MODE"), "UEFI");
    assert_eq!(
        row(&sections[0], "CPU MODEL"),
        "OTT Mock Processor @ 3.60GHz"
    );
    assert_eq!(row(&sections[0], "ARCH"), "x86_64");
    assert_eq!(row(&sections[0], "CORES"), "4 / 8 THREADS");
    assert_eq!(row(&sections[0], "CACHE"), "L2 4.00 MiB · L3 32.0 MiB");
    assert_eq!(row(&sections[0], "MAX FREQUENCY"), "3.60 GHz");
    assert_eq!(row(&sections[0], "RAM TOTAL"), "16.0 GiB");
    assert_eq!(row(&sections[0], "SWAP TOTAL"), "4.00 GiB");
    assert!(
        sections[0].rows.iter().all(|(key, _)| key != "BATTERY"),
        "the desktop-default mock must omit BATTERY"
    );
}

/// OS & KERNEL carries the identity rows the old SYSTEM section owned plus
/// the F6c identity triad; the mock's TERMINAL stays omitted (the
/// desktop-launch default pins the omission grammar).
#[test]
fn mock_os_kernel_section_rows() {
    let sections = grouped_sections(&mock_snapshot());
    assert_eq!(sections[1].rows.len(), 7);
    assert_eq!(row(&sections[1], "OS"), "Ott Linux rolling (mock)");
    assert_eq!(row(&sections[1], "KERNEL"), "6.9.0-ott-mock");
    assert_eq!(row(&sections[1], "HOSTNAME"), "ott-demo");
    assert_eq!(row(&sections[1], "UPTIME"), "3D 04:05:00");
    assert_eq!(row(&sections[1], "DESKTOP"), "GNOME · WAYLAND");
    assert_eq!(row(&sections[1], "TIMEZONE"), "UTC");
    assert_eq!(row(&sections[1], "SHELL"), "zsh");
    assert!(
        sections[1].rows.iter().all(|(key, _)| key != "TERMINAL"),
        "the desktop-launch mock must omit TERMINAL"
    );
}

/// GRAPHICS & DISPLAY + NETWORK & STORAGE carry the device rows (F6c adds
/// VRAM TOTAL + the network trio) and the per-disk inventory rows (the
/// Tier B device rows ahead of the disks).
#[test]
fn mock_graphics_and_storage_rows() {
    let sections = grouped_sections(&mock_snapshot());
    assert_eq!(
        sections[2].rows.len(),
        4,
        "GPU MODEL/DRIVER + VRAM TOTAL + DISPLAY"
    );
    assert_eq!(row(&sections[2], "GPU MODEL"), "OTT Mock GPU 8G");
    assert_eq!(row(&sections[2], "GPU DRIVER"), "NVIDIA 550.54");
    assert_eq!(row(&sections[2], "VRAM TOTAL"), "8.00 GiB");
    assert_eq!(row(&sections[2], "DISPLAY"), "2560 × 1440");
    assert_eq!(
        sections[3].rows.len(),
        6,
        "NETWORK & STORAGE: LOCAL IP + the F6c trio + the mock's two disks"
    );
    assert_eq!(row(&sections[3], "LOCAL IP"), "192.168.1.42");
    assert_eq!(row(&sections[3], "INTERFACE"), "enp6s0");
    assert_eq!(row(&sections[3], "GATEWAY"), "192.168.1.1");
    assert_eq!(row(&sections[3], "MAC"), "02:ab:cd:ef:01:42");
    assert_eq!(row(&sections[3], "SDB2"), "1.8 TB · fuseblk · HDD");
    assert_eq!(row(&sections[3], "NVME0N1P6"), "745.6 GB · ext4 · SSD");
}

/// The all-unavailable snapshot degrades every grid row to `Unavailable` —
/// the grid keeps its rhythm, no blanks or panics (S2 graceful fallbacks) —
/// while all ten F6c expansion rows omit themselves entirely (`None` → no
/// row, never a dead placeholder): the row counts stay the pre-F6c shape.
#[test]
fn unavailable_snapshot_degrades_to_placeholders() {
    let snap = SystemInfoSnapshot::unavailable();
    let sections = grouped_sections(&snap);
    for section in &sections {
        assert!(!section.rows.is_empty());
        for (key, value) in &section.rows {
            assert_eq!(value, "Unavailable", "{} {key} row", section.title);
        }
    }
    assert_eq!(
        sections.iter().map(|s| s.rows.len()).collect::<Vec<_>>(),
        vec![9, 5, 3, 1],
        "HARDWARE / OS & KERNEL / GRAPHICS & DISPLAY / NETWORK & STORAGE"
    );
}

/// The neofetch hero rows pull strictly from the mock snapshot — and the
/// all-unavailable snapshot degrades every one of them to the em-dash
/// placeholder (never a fabricated value).
#[test]
fn hero_rows_mock_and_honest_degradation() {
    let rows = hero_rows(&mock_snapshot());
    let map: std::collections::HashMap<&str, &str> =
        rows.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(map["OS"], "Ott Linux rolling (mock)");
    assert_eq!(map["KERNEL"], "6.9.0-ott-mock");
    assert_eq!(map["UPTIME"], "3D 04:05:00");
    assert_eq!(map["CPU"], "OTT Mock Processor @ 3.60GHz");
    assert_eq!(map["GPU"], "OTT Mock GPU 8G");
    assert_eq!(map["MEMORY"], "16.0 GiB");

    let dead = hero_rows(&SystemInfoSnapshot::unavailable());
    assert_eq!(dead.len(), 6);
    for (key, value) in &dead {
        assert_eq!(value, "—", "hero {key} row must degrade to the em dash");
    }
}

/// The compact ladder drives the modal spec grid; tall (full viewport)
/// content rects switch to the roomy D2 alt-2 rhythm.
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

/// The grid collapses to one stacked column below 760px and keeps two on
/// wide content (the boundary itself is two).
#[test]
fn grid_columns_follow_content_width() {
    assert_eq!(ledger::grid_columns(1280.0), 2);
    assert_eq!(ledger::grid_columns(ledger::GRID_TWO_COL_MIN_W), 2);
    assert_eq!(ledger::grid_columns(ledger::GRID_TWO_COL_MIN_W - 1.0), 1);
    assert_eq!(ledger::grid_columns(600.0), 1);
}

/// W3: the unified scroll content is the hero card + gap + grid, and a
/// starved rect always overflows it (the hero card can scroll away).
#[test]
fn scroll_content_carries_the_hero_card_first() {
    let snap = mock_snapshot();
    let compact = LedgerRhythm::COMPACT;
    let sections = grouped_sections(&snap);
    assert_eq!(
        ledger::grid_height(&sections, &compact, 2),
        525.0,
        "the balanced Var C split lands the hardware column at 525"
    );
    let card_h = hero::hero_card_height(6);
    assert_eq!(
        scroll_content_height(&snap, &compact, 920.0),
        card_h + HERO_GRID_GAP + 525.0
    );
    // Starved rect: the content overflows the scroll viewport, so the hero
    // card (first content) is reachable by scrolling away.
    let starved = Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 200.0));
    let viewport_h = starved.height() - FOOTER_BAND;
    assert!(
        scroll_content_height(&snap, &compact, starved.width()) > viewport_h,
        "a starved rect must scroll the hero card off-screen"
    );
}

/// W3: the fitted height tracks the real arithmetic — each extra disk row
/// grows the storage column by one row pitch, and the grid follows it once
/// the right column overtakes the hardware column.
#[test]
fn fitted_height_tracks_sections_and_disk_rows() {
    let snap = mock_snapshot();
    let compact = LedgerRhythm::COMPACT;
    let sections = grouped_sections(&snap);
    let mut busy = snap.clone();
    for i in 0..9 {
        busy.disks.push(ott_core::DiskSummary {
            name: format!("sd{i}"),
            total_bytes: 1 << 30,
            fs_type: "ext4".into(),
            kind: Some("SSD".into()),
        });
    }
    let busy_sections = grouped_sections(&busy);
    assert_eq!(
        ledger::column_height(&busy_sections[2..4], &compact)
            - ledger::column_height(&sections[2..4], &compact),
        9.0 * compact.row_pitch,
        "nine more disks add nine row pitches to the storage column"
    );
    // 329 + 9·24.5 = 549.5 > 525 → the grid now follows the disk column.
    assert_eq!(ledger::grid_height(&busy_sections, &compact, 2), 549.5);
}

/// SI2/SI3: the value zone clamps per column width so the 640px reference's
/// ~290px columns keep their keys legible, while roomy columns keep the
/// rhythm's full zone untouched.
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

/// Headless render guard: both surfaces, a starved rect (the unified scroll
/// takes the hero card off-screen), a narrow rect (the one-column fallback)
/// and a degenerate zero rect paint without panicking on a bare egui
/// context (no wgpu, no widgets).
#[test]
fn render_sysinfo_is_panic_free_headless() {
    let ctx = egui::Context::default();
    let snap = mock_snapshot();
    for rect in [
        Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 512.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 831.0)),
        // Alt 3 compact width (the 640px reference surface): the one-column
        // fallback exercises the stacked grid + narrow hero card.
        Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 478.0)),
        // B6: starved rect — cannot hold the hero + grid + footer band,
        // so the unified scroll takes over.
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
    // then degrades to `Unavailable` through `grouped_sections`).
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

/// F6c BATTERY row (CONTENT_SPEC §6): the mock's `with_battery` seam
/// samples into the row — the state word carries the direction, so the
/// signed wattage rides as a magnitude, and a resting pack with no power
/// source drops the wattage segment entirely.
#[test]
fn battery_row_formats_state_and_optional_wattage() {
    let discharging = MockTelemetryProvider::new().with_battery(MockBatteryProvider::discharging());
    let sections = grouped_sections(&discharging.system_info());
    assert_eq!(row(&sections[0], "BATTERY"), "46% · DISCHARGING · 14.2 W");

    let charging = MockTelemetryProvider::new().with_battery(MockBatteryProvider::charging());
    let sections = grouped_sections(&charging.system_info());
    assert_eq!(row(&sections[0], "BATTERY"), "78% · CHARGING · 34.0 W");

    // A full pack at rest (no power source): the wattage segment drops.
    let at_rest =
        MockTelemetryProvider::new().with_battery(MockBatteryProvider::fixed(BatterySnapshot {
            soc_pct: 87,
            power_w: None,
            state: BatteryState::Full,
            time_to_empty_s: None,
            time_to_full_s: None,
            health_pct: None,
            cycle_count: None,
        }));
    let sections = grouped_sections(&at_rest.system_info());
    assert_eq!(row(&sections[0], "BATTERY"), "87% · FULL");
}

/// F6c CACHE row: the present L2/L3 levels join with ` · `; a missing
/// level drops its segment and both missing omit the row entirely (the
/// §5 grammar — no dead `Unavailable` placeholder).
#[test]
fn cache_row_joins_present_levels_and_omits_when_absent() {
    let mut l2_only = mock_snapshot();
    l2_only.cpu_cache_l3_bytes = None;
    let sections = grouped_sections(&l2_only);
    assert_eq!(row(&sections[0], "CACHE"), "L2 4.00 MiB");

    let mut l3_only = mock_snapshot();
    l3_only.cpu_cache_l2_bytes = None;
    let sections = grouped_sections(&l3_only);
    assert_eq!(row(&sections[0], "CACHE"), "L3 32.0 MiB");

    let mut no_cache = mock_snapshot();
    no_cache.cpu_cache_l2_bytes = None;
    no_cache.cpu_cache_l3_bytes = None;
    let sections = grouped_sections(&no_cache);
    assert!(
        sections[0].rows.iter().all(|(key, _)| key != "CACHE"),
        "no cache source must omit the CACHE row"
    );
}

/// F6c §5 omission grammar, pinned end-to-end: the all-unavailable
/// snapshot carries none of the ten expansion rows, and a blank shell /
/// terminal value degrades exactly like `None` (the trim filter).
#[test]
fn expansion_rows_omit_on_none_and_blank() {
    let sections = grouped_sections(&SystemInfoSnapshot::unavailable());
    let keys: Vec<&str> = sections
        .iter()
        .flat_map(|s| s.rows.iter().map(|(k, _)| k.as_str()))
        .collect();
    for want in [
        "SYSTEM MODEL",
        "CACHE",
        "BATTERY",
        "TIMEZONE",
        "SHELL",
        "TERMINAL",
        "VRAM TOTAL",
        "INTERFACE",
        "GATEWAY",
        "MAC",
    ] {
        assert!(!keys.contains(&want), "{want:?} must omit on None");
    }

    let mut blank = mock_snapshot();
    blank.shell = Some("   ".to_owned());
    blank.terminal = Some(String::new());
    let sections = grouped_sections(&blank);
    assert!(
        sections[1]
            .rows
            .iter()
            .all(|(k, _)| k != "SHELL" && k != "TERMINAL"),
        "blank values must omit their rows like None"
    );
    // The populated siblings still ride through.
    assert_eq!(row(&sections[1], "TIMEZONE"), "UTC");
}
