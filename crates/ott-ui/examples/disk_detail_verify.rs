//! DD5 headless visual verification harness: the three approved-mock
//! stories of the redesigned Disk Deep-Dive at the 1280×760 viewport —
//! the A1 tab-merged overview with the mock's `p5 /` selected, the same
//! overview with the small floored `p1` pinned, and the dedicated
//! `SMART ↗` sub-view (`comp_a1_tab_merge.png` + row `S2` of
//! `opt_a1_smart_triggers.png`). Each story renders offscreen through
//! the real `detail_shell` + `disk_detail::render` (the v3_preview
//! harness pattern) at `pixels_per_point = 1.0` and exports one 1:1 PNG.
//!
//! The fixture is the A1 mock's seven-tile disk story (floored EFI/MSR/
//! SWAP tiles, `p4 /home` 62 %, `p5 /` 90 % — the localized `#c40606`
//! usage story — `p6 /data` 47 % and the 54.5 GiB hatched `FREE` tail);
//! the telemetry is fixture data for layout verification only.
//!
//! Usage: `cargo run -p ott-ui --example disk_detail_verify`
//! Output: `refactor/research/v0134_ux/disk_deep_dive_verify/`.

use std::path::{Path, PathBuf};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::{
    Bus, DetailWindowMode, DiskClass, DiskIoSample, DiskPartition, PartitionUsage, PhysicalDisk,
    SmartHealth, SmartSnapshot,
};

use ott_ui::theme;
use ott_ui::widgets::detail_shell::{show_detail_shell, ShellSpec};
use ott_ui::widgets::disk_detail::{self, DiskDetailUiState, DiskDetailView};

/// Viewport of every verification shot (the task's 1280×760).
const SIZE: (f32, f32) = (1280.0, 760.0);
/// MiB / GiB and the GPT 1 MiB head (the mock's exact arithmetic).
const MIB: u64 = 1_048_576;
const GIB: u64 = 1_024 * MIB;
const FIRST_LBA: u64 = 2_048;

// ── the A1 mock fixture (layout verification data) ───────────────────────────

/// The A1 mock's disk: KIOXIA 2.0 TB NVMe, six partitions tiling the
/// capacity from LBA 2048 plus the 54.5 GiB `FREE` tail.
fn a1_disk() -> PhysicalDisk {
    let part = |name: &str, size: u64, start: u64| DiskPartition {
        name: name.to_owned(),
        size_bytes: size,
        start_sector: start,
        partname: None,
        fs_type: None,
        fs_label: None,
    };
    let mut lba = FIRST_LBA;
    let mut at = |size: u64| {
        let start = lba;
        lba += size / 512;
        start
    };
    PhysicalDisk {
        name: "nvme0n1".to_owned(),
        vendor: None,
        model: Some("KIOXIA EXCERIA PLUS G3".to_owned()),
        serial: Some("2403PG412877".to_owned()),
        bus: Bus::Nvme,
        disk_class: DiskClass::NvmeSsd,
        size_bytes: 2_000_398_934_016,
        rotational: Some(false),
        removable: false,
        partitions: vec![
            part("nvme0n1p1", 512 * MIB, at(512 * MIB)),
            part("nvme0n1p2", 16 * MIB, at(16 * MIB)),
            part("nvme0n1p3", 16 * GIB, at(16 * GIB)),
            part("nvme0n1p4", 512 * GIB, at(512 * GIB)),
            part("nvme0n1p5", 256 * GIB, at(256 * GIB)),
            part("nvme0n1p6", 1024 * GIB, at(1024 * GIB)),
        ],
    }
}

/// The mock's mount/usage join: EFI 34 %, MSR unmounted, SWAP unmounted,
/// `/home` 62 %, `/` **90 %** (the red story), `/data` 47 %.
fn a1_usage() -> Vec<PartitionUsage> {
    let row =
        |name: &str, mount: Option<&str>, fs: Option<&str>, pct: Option<f32>| PartitionUsage {
            name: name.to_owned(),
            mount: mount.map(str::to_owned),
            fs_type: fs.map(str::to_owned),
            usage_pct: pct,
        };
    vec![
        row("nvme0n1p1", Some("/boot/efi"), Some("vfat"), Some(34.0)),
        row("nvme0n1p2", None, Some("msftres"), None),
        row("nvme0n1p3", None, Some("swap"), None),
        row("nvme0n1p4", Some("/home"), Some("ext4"), Some(62.0)),
        row("nvme0n1p5", Some("/"), Some("ext4"), Some(90.0)),
        row("nvme0n1p6", Some("/data"), Some("btrfs"), Some(47.0)),
    ]
}

/// The mock's hero story: GOOD · 0 ERRORS · 41 °C · 97 % left · 8,742 H.
fn a1_smart() -> SmartSnapshot {
    SmartSnapshot {
        disk: "nvme0n1".to_owned(),
        status: SmartHealth::Good,
        health_pct: Some(97),
        health_source: ott_core::HealthSource::NvmePctUsed,
        temp_c: Some(41),
        power_on_hours: Some(8_742),
        power_cycle_count: Some(612),
        data_units_written: Some(130_140_625),
        percentage_used: Some(3),
        available_spare: Some(100),
        critical_warning: Some(0),
        media_errors: Some(0),
        reallocated_sectors: None,
        pending_sectors: None,
        attributes: Vec::new(),
        updated_epoch_s: 0,
    }
}

/// A deterministic 60-sample dual-trace window for the compact `LIVE I/O`
/// sparkline (fixture data — two interfering waves, never noise-garbage).
fn a1_io() -> Vec<DiskIoSample> {
    (0..60u64)
        .map(|i| {
            let w = (i as f64 / 59.0) * std::f64::consts::TAU;
            DiskIoSample {
                ts_s: 1_700_000_000 + i,
                read_bps: (18.0 + 9.0 * w.sin() + 4.0 * (2.0 * w).sin()).max(0.5) * MIB as f64,
                write_bps: (6.0 + 3.0 * (1.3 * w).cos()).max(0.2) * MIB as f64,
                read_iops: 40.0 + 20.0 * w.sin().max(0.0),
                write_iops: 12.0 + 6.0 * (0.7 * w).cos().max(0.0),
                busy_pct: 20.0 + 10.0 * w.sin().max(0.0),
            }
        })
        .collect()
}

// ── the harness ──────────────────────────────────────────────────────────────

/// One verification shot: the fixture story + the persisted UI-state
/// preset (re-stored every frame — the harness never clicks).
struct Shot {
    stem: &'static str,
    state: DiskDetailUiState,
}

fn shots() -> [Shot; 3] {
    [
        Shot {
            stem: "overview_p5_1280x760",
            state: DiskDetailUiState {
                selected_partition: Some("nvme0n1p5".to_owned()),
                smart_subview: false,
            },
        },
        Shot {
            stem: "overview_p1_1280x760",
            state: DiskDetailUiState {
                selected_partition: Some("nvme0n1p1".to_owned()),
                smart_subview: false,
            },
        },
        Shot {
            stem: "smart_subview_1280x760",
            state: DiskDetailUiState {
                selected_partition: Some("nvme0n1p5".to_owned()),
                smart_subview: true,
            },
        },
    ]
}

/// The verification app: the A1 fixture through the real shell.
struct VerifyApp {
    disk: PhysicalDisk,
    smart: SmartSnapshot,
    usage: Vec<PartitionUsage>,
    io: Vec<DiskIoSample>,
    state: DiskDetailUiState,
}

impl eframe::App for VerifyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        disk_detail::store_ui_state(ui.ctx(), &self.state);
        let view = DiskDetailView {
            disk: &self.disk,
            smart: &self.smart,
            usage: &self.usage,
            io: &self.io,
        };
        let title = disk_detail::shell_title(&self.disk.name);
        let spec = ShellSpec {
            mode: DetailWindowMode::InlineFull,
            title: &title,
            meta: "",
            panel_size: egui::Vec2::new(SIZE.0, SIZE.1),
            id: "disk",
        };
        let _ = show_detail_shell(ui, ui.max_rect(), &spec, &mut |ui, rect| {
            let _ = disk_detail::render(ui, rect, &view, None);
        });
    }
}

/// `refactor/research/v0134_ux/disk_deep_dive_verify/` — the DD5
/// verification artifact dir (sibling of the approved mocks).
fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../refactor/research/v0134_ux/disk_deep_dive_verify")
}

/// Renders one shot, asserts the exact 1:1 size + a non-blank render,
/// saves the PNG. Panics are isolated per shot.
fn render_shot(shot: &Shot) {
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut harness = Harness::builder()
            .wgpu()
            .with_size(egui::Vec2::new(SIZE.0, SIZE.1))
            .with_pixels_per_point(1.0)
            .build_eframe(|cc| {
                theme::install(cc);
                VerifyApp {
                    disk: a1_disk(),
                    smart: a1_smart(),
                    usage: a1_usage(),
                    io: a1_io(),
                    state: shot.state.clone(),
                }
            });
        harness.step();
        harness.step();
        let img = harness.render().expect("wgpu render failed");
        drop(harness);
        img
    }));
    let img = match rendered {
        Ok(img) => img,
        Err(_) => {
            eprintln!("PANIC: shot `{}` failed to render", shot.stem);
            std::process::exit(1);
        }
    };
    assert_eq!(
        (img.width(), img.height()),
        (SIZE.0 as u32, SIZE.1 as u32),
        "{}: rendered size must be exactly 1:1 with the target canvas",
        shot.stem
    );
    let mut colors = std::collections::HashSet::new();
    for px in img.pixels() {
        colors.insert(*px);
    }
    assert!(
        colors.len() > 2,
        "{}: render must be non-blank (>2 distinct colors)",
        shot.stem
    );
    let path = out_dir().join(format!("{}.png", shot.stem));
    img.save(&path).expect("save PNG");
    println!(
        "rendered {}.png ({}x{})",
        shot.stem,
        img.width(),
        img.height()
    );
}

fn main() {
    std::fs::create_dir_all(out_dir()).expect("create disk_deep_dive_verify dir");
    for shot in shots() {
        render_shot(&shot);
    }
}
