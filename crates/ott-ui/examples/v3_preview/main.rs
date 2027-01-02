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
//! T6b targets: `global_net_city_{2d_map,3d_globe,2d_map_hover}_1280x760` —
//! the City-DB showcase table: exact city coordinates plot on both lenses,
//! the tooltips + ledger carry `city, cc` and the lens meta reads
//! `city coordinates`.
//! W2 targets: `w2_dense_{2d_map,2d_map_bay_hover,2d_map_eu_hover,
//! 3d_globe,3d_globe_hover}_1280x760` — the dense-city fixture (Bay Area
//! ×5 and Western Europe ×4 tight clusters plus two spread cities): the
//! Option 4 primary-ring / micro-pinpoint render and the cluster-roster
//! hover on both lenses.
//! GN6/GN7 target: `dashboard_1440x900_embedded_global_net` — the production
//! dashboard with the embedded lens seated in the bottom band (the mock
//! provider feeds the E15 §6 table on the first cadence tick).
//! QW5b target: `global_net_embedded_640x260` — the standalone compact mini
//! lens over the 66-row busy host: the dedupe containment stress shot
//! (arcs + endpoint rings strictly inside the frame, same-destination rows
//! folded to one exact landing).
//! QW5d target: `global_net_2d_map_hover_1280x760` — the 2D map with the
//! pointer locked on a JP endpoint dot: the hover highlight + crisp tooltip
//! shot.
//! T9 targets: `t9_{calm,warn,crit,drawer}_{1440x900,hdmi1_2560x733}` —
//! the unified title bar (W1b Round 4 Option C) at both anchor sizes: the
//! quiet dim `0`, the firing `#c40606` triangle group under a warn-seeded
//! and a crit-seeded engine (the bar's state is count-driven — the severity
//! ladder lives in the drawer) and the floating dropdown drawer opened
//! through the real alert-group click.
//! Titlebar-hostname target: `titlebar_hostname_sysinfo_1440x900` — the
//! production dashboard with the SysInfo shell opened through the real
//! title click (the bar's left title is the `user@hostname` identity;
//! clicking it opens the detail view).
//! FI1 targets: `final_1440x900` + `final_2560x733` — the fully integrated
//! V3 dashboard (battery band ON + alerts bar ON over the §12 firing story):
//! the release-verification VLM spot-check renders.
//! OI2 target: `os_icons_identity` — the OI1 authentic OS icon contact
//! sheet: nine real identity bands (one per distro mark) at the real 44px
//! crest size through the real egui texture path.
//! W3 targets: `w3_sysinfo_varc_{initial,scrolled}_1280x760` — the real app
//! at 1280×760 with the System Info shell open: the Var C refined surface
//! (centered neofetch hero card + grouped 2-col grid, all in one unified
//! scroll) initial and wheel-scrolled (hero card scrolls away).
//! UN5 targets: `net_hub_{global,ports,diag}_1280x760` — the tabbed
//! network hub (header + summary band + `[GLOBAL │ PORTS │ DIAG]` bar over
//! the E15 §6 mock): the shipped GN body, the PORTS census/search/ledger
//! tab and the DIAG gateway/DNS/path tab over the host-truth fixture.

// DD5: the r2 I/O narrative fixtures for the deep-dive targets.
mod al4;
mod bat;
mod cpu;
mod dd;
/// W2: the dense nearby-city Option 4 fixture (the `w2_dense_*` targets).
mod dense;
mod fi1;
mod fu;
mod gpu_strip;
mod hub;
mod icons;
mod io;
mod net;
mod showcase;
mod si3;
mod t3;
mod targets;

use std::sync::{Arc, Mutex};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::MockTelemetryProvider;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use targets::{TargetSpec, TARGETS};

/// The harness's app slot: the real production app plus the focused
/// standalone Alt 3 surface. Later V3 targets add preview-app variants here
/// as their widgets land.
pub(crate) enum PreviewApp {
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
    /// DD4: the Disk Deep-Dive sheet with the dedicated `SMART ↗`
    /// sub-view preset open (the persisted UI state stored before the
    /// first frame).
    DiskDetailSmart(String),
    /// DF1: the live host Disk Deep-Dive sheet — the first disk of the
    /// real sysfs inventory with the live `/proc/self/mounts` usage join
    /// (the blank-partition regression shot), no mocks anywhere.
    DiskDetailLive,
    /// FU4: the File Usage frame — the mock-completed (or indeterminate
    /// scanning) state painted through the real `detail_shell`.
    FileUsage(Box<ott_ui::widgets::file_usage::FileUsageState>),
    /// FU5: the File Usage sheet on the inline-modal surface (the expand
    /// button's home) — the runner clicks the header expand so the shell
    /// fills the display area (the `expanded_modal.png` mock state).
    FileUsageModal(Box<ott_ui::widgets::file_usage::FileUsageState>),
    /// GN3: the Global Network ledger sheet — the QW5e showcase table
    /// (all 14 centroids) over the real `detail_shell` at the reference's
    /// 1280×760.
    GlobalNet(Box<ott_ui::widgets::global_network::GlobalNetworkState>),
    /// QW5e: the standalone compact mini lens at its 640×260 geometry over
    /// the same showcase table (the glance grammar at compact scale).
    GlobalNetMini(Box<ott_ui::widgets::global_network::GlobalNetworkState>),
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
            | PreviewApp::DiskDetailSmart(_)
            | PreviewApp::DiskDetailLive
            | PreviewApp::FileUsage(_)
            | PreviewApp::FileUsageModal(_)
            | PreviewApp::GlobalNet(_)
            | PreviewApp::GlobalNetMini(_)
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
            PreviewApp::DiskDetailSmart(name) => dd::paint_disk_detail_smart(ui, name),
            PreviewApp::DiskDetailLive => dd::paint_disk_detail_live(ui),
            PreviewApp::FileUsage(state) => fu::paint_file_usage(ui, state),
            PreviewApp::FileUsageModal(state) => fu::paint_file_usage_modal(ui, state),
            PreviewApp::GlobalNet(state) => net::paint_global_net(ui, state),
            PreviewApp::GlobalNetMini(state) => net::paint_global_net_mini(ui, state),
            PreviewApp::NetHub(state) => hub::paint_net_hub(ui, state),
            PreviewApp::CpuDial(state) => cpu::paint_cpu_dial(ui, state),
            PreviewApp::GpuStrip(snap) => gpu_strip::paint_gpu_strip(ui, (**snap).as_ref()),
        }
    }
}

/// The production dashboard on the deterministic pre-seeded mock provider
/// (direct mode: no background poller, every frame is deterministic).
pub(crate) fn build_production(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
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
