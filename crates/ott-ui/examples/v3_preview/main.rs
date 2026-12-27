//! V3 offscreen visual verification harness (P0.3).
//!
//! Lightweight per-target CLI on top of the proven `egui_kittest` wgpu
//! harness pattern from `min_size_audit.rs`: each target renders the real
//! `ott-ui` painters offscreen at `pixels_per_point = 1.0` and exports a
//! standalone 1:1 PNG into `refactor/poc/artifacts/v3_impl/` for VLM
//! comparison against the Round 2 references in
//! `refactor/research/v3_explorations/*_r2/*.png`.
//!
//! Every target owns its deterministic frame plan (warm-up → optional
//! interaction → settle) and is panic-isolated: a target that dies
//! mid-render is reported and exits non-zero instead of shipping a
//! half-written artifact. The production dashboard is never touched — the
//! example only drives public app/widget seams.
//!
//! Usage: `cargo run -p ott-ui --example v3_preview -- <target>`
//! SI3 targets: `sysinfo_modal` — the real production app (direct mock
//! provider) at 1440×900 with the System Info shell opened through the real
//! `i` binding (the P0.3 `sysinfo_baseline` smoke shot, renamed to its SI3
//! verification name); `sysinfo_alt3` — the standalone Alt 3 compact spec
//! sheet at the Round 2 reference's exact 640×580 geometry.
//! BA5 targets: `battery_horizon_420x120_{chg,dis,low}` — the standalone
//! r2 horizon card at the reference's exact 420×120 geometry per the E06 §6
//! mock states; `dashboard_1440x900_battery_{on,off}` — the production
//! dashboard with the battery band placed (on) / collapsed (off).
//! QW2b targets: `battery_horizon_420x120_{full,awaiting}` — the at-rest
//! (100% FULL) and fresh-launch (empty ring) horizon cards: the rest grammar
//! (floor step + honest caption / dashed unmeasured rule) that replaced the
//! blank-void band.
//! DD4/DD5 targets: `disk_detail_{nvme0n1,sda,sdb}_1120x720` — the Disk
//! Deep-Dive sheet (hero + stat row + partition map + 60 s I/O band +
//! SMART ledger) per the E09/E10 §6 three-disk mock stories, through the
//! real `detail_shell` chrome.
//! DF1 target: `disk_detail_live_1120x720` — the real host inventory
//! (live sysfs scan + `/proc/self/mounts` usage join) through the real
//! provider: the blank-partition regression shot.
//! FU4/FU5 targets: `file_usage_{sunburst,treemap,scanning}_1120x720` —
//! the File Usage chrome (stats band / breadcrumb / sorted ledger / mode
//! toggle) over the E12 §9 mock contract, with the FU5 viz body painted
//! (sunburst / treemap) and the indeterminate-scanning treatment.
//! GN3/GN4/GN5 targets: `global_net_{2d_map,3d_globe,discord}_1280x760` —
//! the Global Network sheet (header chips / lens toggle / filter pills /
//! proto-state-cc filters / process-grouped ledger / honest-scope band) over
//! the E15 §6 mock, GN4 dot-matrix map or GN5 wireframe globe lens (discord:
//! the dim-not-hide shot); PA10's `global_net_offline_download_1280x760`
//! carries the GEO-OFFLINE `[DOWNLOAD GEOIP DB]` empty state.
//! GN6/GN7 target: `dashboard_1440x900_embedded_global_net` — the production
//! dashboard with the embedded lens seated in the bottom band (the mock
//! provider feeds the E15 §6 table on the first cadence tick).
//! AL4 target: `alerts_bar_on_1440x900` — the production dashboard with
//! the refined global alerts bar ON, seeded with the E19 §12 mock story
//! (crit-firing disk + cooldown ping + dormant global rule). AL5 target:
//! `alerts_bar_expanded_1440x900` — the same story with the drawer expanded
//! (firing crit card + ACK, cooldown/dormant rows, history ring, rules).
//! AL6 targets: `alerts_bar_off_1440x900` (the bar-OFF baseline: exact 0px
//! reservation + the dim corner reopen chip) and
//! `alerts_bar_on_hdmi1_2560x733` (the ON bar, HDMI-1 zero-overlap regime).
//! FI1 targets: `final_1440x900` + `final_2560x733` — the fully integrated
//! V3 dashboard (battery band ON + alerts bar ON over the §12 firing story):
//! the release-verification VLM spot-check renders.
//! OI2 target: `os_icons_identity` — the OI1 authentic OS icon contact
//! sheet: nine real identity bands (one per distro mark) at the real 44px
//! crest size through the real egui texture path.
//! UN5 targets: `net_hub_{global,ports,diag}_1280x760` — the tabbed
//! network hub (header + summary band + `[GLOBAL │ PORTS │ DIAG]` bar over
//! the E15 §6 mock): the shipped GN body, the PORTS census/search/ledger
//! tab and the DIAG gateway/DNS/path tab over the host-truth fixture.

// DD5: the r2 I/O narrative fixtures for the deep-dive targets.
mod al4;
mod bat;
mod cpu;
mod dd;
mod fi1;
mod fu;
mod gpu_strip;
mod hub;
mod icons;
mod io;
mod net;
mod si3;

use std::sync::{Arc, Mutex};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::MockTelemetryProvider;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

/// One exportable preview target.
struct TargetSpec {
    /// CLI name: `cargo run -p ott-ui --example v3_preview -- <name>`.
    name: &'static str,
    /// Canvas size in points; `pixels_per_point` is pinned to 1.0, so the
    /// exported PNG is exactly 1:1 pixels.
    size: [f32; 2],
    /// The deterministic frame plan before the final `render()`: warm-up
    /// steps, optional interaction events, settle steps.
    run: fn(&mut Harness<'_, PreviewApp>),
    /// App builder handed to the harness (installs the theme).
    build: fn(&mut eframe::CreationContext<'_>) -> PreviewApp,
}

/// The registered targets — append one entry per new V3 preview surface.
const TARGETS: &[TargetSpec] = &[
    TargetSpec {
        name: "cpu_dial_zoom",
        size: [640.0, 640.0],
        run: cpu::run_cpu_dial,
        build: cpu::build_cpu_dial,
    },
    TargetSpec {
        name: "sysinfo_modal",
        size: [1440.0, 900.0],
        run: si3::run_sysinfo_modal,
        build: build_production,
    },
    TargetSpec {
        name: "sysinfo_alt3",
        size: [640.0, 580.0],
        run: si3::run_sysinfo_alt3,
        build: si3::build_sysinfo_alt3,
    },
    TargetSpec {
        name: "os_icons_identity",
        size: [640.0, 742.0],
        run: icons::run_os_icons,
        build: icons::build_os_icons,
    },
    TargetSpec {
        name: "battery_horizon_420x120_chg",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_charging,
    },
    TargetSpec {
        name: "battery_horizon_420x120_dis",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_discharging,
    },
    TargetSpec {
        name: "battery_horizon_420x120_low",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_low,
    },
    TargetSpec {
        name: "battery_horizon_420x120_full",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_full,
    },
    TargetSpec {
        name: "battery_horizon_420x120_awaiting",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_awaiting,
    },
    TargetSpec {
        name: "dashboard_1440x900_battery_on",
        size: [1440.0, 900.0],
        run: bat::run_dashboard_battery_on,
        build: bat::build_dashboard_battery_on,
    },
    TargetSpec {
        name: "dashboard_1440x900_battery_off",
        size: [1440.0, 900.0],
        run: bat::run_dashboard_battery_off,
        build: build_production,
    },
    TargetSpec {
        name: "disk_detail_nvme0n1_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_nvme,
    },
    TargetSpec {
        name: "disk_detail_sda_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_sda,
    },
    TargetSpec {
        name: "disk_detail_sdb_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_sdb,
    },
    TargetSpec {
        name: "disk_detail_live_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_live,
    },
    TargetSpec {
        name: "file_usage_sunburst_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_completed,
    },
    TargetSpec {
        name: "file_usage_treemap_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_treemap,
    },
    TargetSpec {
        name: "file_usage_scanning_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_scanning,
    },
    TargetSpec {
        name: "global_net_2d_map_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net,
    },
    TargetSpec {
        name: "global_net_discord_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_discord,
    },
    TargetSpec {
        name: "global_net_3d_globe_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_3d,
    },
    TargetSpec {
        name: "global_net_offline_download_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_offline,
    },
    TargetSpec {
        name: "dashboard_1440x900_embedded_global_net",
        size: [1440.0, 900.0],
        run: net::run_dashboard_global_net,
        build: build_production,
    },
    TargetSpec {
        name: "net_hub_global_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_global,
    },
    TargetSpec {
        name: "net_hub_ports_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_ports,
    },
    TargetSpec {
        name: "net_hub_diag_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_diag,
    },
    TargetSpec {
        name: "alerts_bar_on_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_alerts_bar_on,
        build: al4::build_alerts_bar_on,
    },
    TargetSpec {
        name: "alerts_bar_expanded_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_alerts_bar_expanded,
        build: al4::build_alerts_bar_on,
    },
    TargetSpec {
        name: "alerts_bar_off_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_alerts_bar_off,
        build: build_production,
    },
    TargetSpec {
        name: "alerts_bar_on_hdmi1_2560x733",
        size: [2560.0, 733.0],
        run: al4::run_alerts_bar_on,
        build: al4::build_alerts_bar_on,
    },
    TargetSpec {
        name: "final_1440x900",
        size: [1440.0, 900.0],
        run: fi1::run_final,
        build: fi1::build_final,
    },
    TargetSpec {
        name: "final_2560x733",
        size: [2560.0, 733.0],
        run: fi1::run_final,
        build: fi1::build_final,
    },
    TargetSpec {
        name: "dashboard_standard",
        size: [1440.0, 900.0],
        run: gpu_strip::run_live_dashboard,
        build: gpu_strip::build_live_dashboard,
    },
    TargetSpec {
        name: "dashboard_ultrawide_gpu",
        size: [2560.0, 733.0],
        run: gpu_strip::run_live_dashboard,
        build: gpu_strip::build_live_dashboard,
    },
    TargetSpec {
        name: "gpu_strip_v1_live",
        size: [520.0, 120.0],
        run: gpu_strip::run_gpu_strip,
        build: gpu_strip::build_gpu_strip_live,
    },
    TargetSpec {
        name: "gpu_strip_v1_degraded",
        size: [520.0, 120.0],
        run: gpu_strip::run_gpu_strip,
        build: gpu_strip::build_gpu_strip_degraded,
    },
];

/// The harness's app slot: the real production app plus the focused
/// standalone Alt 3 surface. Later V3 targets add preview-app variants here
/// as their widgets land.
enum PreviewApp {
    /// The real [`OverTheTopApp`] dashboard on a direct mock provider
    /// (boxed: the enum stays size-neutral across variants).
    Production(Box<OverTheTopApp>),
    /// SI3: the standalone Alt 3 compact spec sheet — the widget painted
    /// directly on a BG canvas at the Round 2 reference's 640×580 geometry.
    /// Boxed to keep the enum size class-neutral next to the app variant.
    SysinfoAlt3(Box<ott_core::SystemInfoSnapshot>),
    /// OI2: the OS icon contact sheet — nine mock snapshots (one per OI1
    /// mark) painted through the real identity band.
    OsIcons(Vec<ott_core::SystemInfoSnapshot>),
    /// BA5: the standalone r2 horizon card — snapshot + seeded history
    /// painted at the reference's exact 420×120 geometry.
    BatteryCard(Box<(ott_core::BatterySnapshot, ott_core::BatteryHistory)>),
    /// DD4: the Disk Deep-Dive sheet — one §6 mock disk rendered
    /// through the real `detail_shell` at the reference's 1120×720.
    DiskDetail(String),
    /// DF1: the live host Disk Deep-Dive sheet — the first disk of the
    /// real sysfs inventory with the live `/proc/self/mounts` usage join
    /// (the blank-partition regression shot), no mocks anywhere.
    DiskDetailLive,
    /// FU4: the File Usage frame — the mock-completed (or indeterminate
    /// scanning) state painted through the real `detail_shell`.
    FileUsage(Box<ott_ui::widgets::file_usage::FileUsageState>),
    /// GN3: the Global Network ledger sheet — the E15 §6 mock over the
    /// real `detail_shell` at the reference's 1280×760.
    GlobalNet(Box<ott_ui::widgets::global_network::GlobalNetworkState>),
    /// UN5: the tabbed network hub — the same mock state through the hub
    /// shell (summary band + tab bar + PORTS/DIAG tab bodies) at the r2
    /// sheet's full-bleed 1280×760.
    NetHub(Box<ott_ui::widgets::global_network::GlobalNetworkState>),
    /// PA8: the zoomed standalone CPU dial — frozen snapshot + warmed
    /// history/anims at a known 640×640 geometry.
    CpuDial(Box<cpu::DialState>),
    /// GS2: the standalone strip-v1 crop (live or degraded fixture).
    GpuStrip(Box<Option<ott_core::GpuSnapshot>>),
}

impl PreviewApp {
    /// CPU history fill count (delegated test seam — the warm-up contract).
    fn cpu_history_len(&self) -> usize {
        match self {
            PreviewApp::Production(app) => app.cpu_history_len(),
            PreviewApp::SysinfoAlt3(_)
            | PreviewApp::OsIcons(_)
            | PreviewApp::BatteryCard(_)
            | PreviewApp::DiskDetail(_)
            | PreviewApp::DiskDetailLive
            | PreviewApp::FileUsage(_)
            | PreviewApp::GlobalNet(_)
            | PreviewApp::NetHub(_)
            | PreviewApp::CpuDial(_)
            | PreviewApp::GpuStrip(_) => 0,
        }
    }
}

impl eframe::App for PreviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        match self {
            PreviewApp::Production(app) => app.ui(ui, frame),
            PreviewApp::SysinfoAlt3(snap) => si3::paint_sysinfo_alt3(ui, snap),
            PreviewApp::OsIcons(snaps) => icons::paint_os_icons_sheet(ui, snaps),
            PreviewApp::BatteryCard(card) => bat::paint_battery_card(ui, &card.0, &card.1),
            PreviewApp::DiskDetail(name) => dd::paint_disk_detail(ui, name),
            PreviewApp::DiskDetailLive => dd::paint_disk_detail_live(ui),
            PreviewApp::FileUsage(state) => fu::paint_file_usage(ui, state),
            PreviewApp::GlobalNet(state) => net::paint_global_net(ui, state),
            PreviewApp::NetHub(state) => hub::paint_net_hub(ui, state),
            PreviewApp::CpuDial(state) => cpu::paint_cpu_dial(ui, state),
            PreviewApp::GpuStrip(snap) => gpu_strip::paint_gpu_strip(ui, (**snap).as_ref()),
        }
    }
}

/// The production dashboard on the deterministic pre-seeded mock provider
/// (direct mode: no background poller, every frame is deterministic).
fn build_production(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(MockTelemetryProvider::preseeded())));
    PreviewApp::Production(Box::new(OverTheTopApp::with_direct_provider(cc, provider)))
}

/// `refactor/poc/artifacts/v3_impl/` — the V3 implementation artifact dir
/// (sibling of the v1/v2 dashboard snapshots directly under `artifacts/`).
fn out_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/v3_impl")
}

/// Output file name: `<target>_<width>x<height>.png` — the size suffix
/// keeps every export self-describing, matching the Round 2 reference
/// naming (`sysinfo_alt3_compact_640x580.png`, …). Targets whose name
/// already carries the size token (BA5: `battery_horizon_420x120_*`,
/// `dashboard_1440x900_*`) export under their exact task name.
fn out_name(spec: &TargetSpec) -> String {
    let suffix = format!("{}x{}", spec.size[0] as u32, spec.size[1] as u32);
    if spec.name.contains(&suffix) {
        format!("{}.png", spec.name)
    } else {
        format!("{}_{}.png", spec.name, suffix)
    }
}

/// Renders one target offscreen, saves its 1:1 PNG and verifies the exact
/// pixel dimensions plus a non-blank render. Panics are isolated per
/// target: a dead render is reported and exits non-zero.
fn render_target(spec: &TargetSpec) {
    std::fs::create_dir_all(out_dir()).expect("create artifacts/v3_impl dir");
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut harness = Harness::builder()
            .wgpu()
            .with_size(egui::Vec2::new(spec.size[0], spec.size[1]))
            .with_pixels_per_point(1.0)
            .build_eframe(|cc| (spec.build)(cc));
        (spec.run)(&mut harness);
        let img = harness.render().expect("wgpu render failed");
        drop(harness);
        img
    }));
    let img = match rendered {
        Ok(img) => img,
        Err(_) => {
            eprintln!("PANIC: target `{}` failed to render", spec.name);
            std::process::exit(1);
        }
    };
    assert_eq!(
        (img.width(), img.height()),
        (spec.size[0] as u32, spec.size[1] as u32),
        "{}: rendered size must be exactly 1:1 with the target canvas",
        spec.name
    );
    // Verification-harness sanity: never silently export a blank frame —
    // the VLM comparison would otherwise "pass" on nothing.
    let mut colors = std::collections::HashSet::new();
    for px in img.pixels() {
        colors.insert(*px);
    }
    assert!(
        colors.len() > 2,
        "{}: render must be non-blank (>2 distinct colors)",
        spec.name
    );
    let name = out_name(spec);
    img.save(out_dir().join(&name)).expect("save PNG");
    println!("rendered {name} ({}x{})", img.width(), img.height());
}

/// Prints the CLI usage + the registered target names to stderr.
fn usage() {
    let names: Vec<&str> = TARGETS.iter().map(|t| t.name).collect();
    eprintln!("usage: cargo run -p ott-ui --example v3_preview -- <target>");
    eprintln!("targets: {}", names.join(", "));
}

fn main() {
    let Some(name) = std::env::args().nth(1) else {
        usage();
        std::process::exit(1);
    };
    match TARGETS.iter().find(|t| t.name == name) {
        Some(spec) => render_target(spec),
        None => {
            eprintln!("unknown target `{name}`");
            usage();
            std::process::exit(1);
        }
    }
}
