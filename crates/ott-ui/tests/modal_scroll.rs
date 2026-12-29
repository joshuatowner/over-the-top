//! NM1 regression: modal scroll must never bleed through to the base
//! dashboard's process viewer.
//!
//! egui routes the wheel by geometry, not occlusion: every `ScrollArea`
//! whose rect contains the pointer consumes `smooth_scroll_delta` (and
//! clears it for later scroll areas). The detail shells and the T35 modal
//! paint into the SAME root layer as the dashboard, so a base scroll area
//! painted first — the processes list — used to eat the wheel before the
//! modal's table ever saw it. The app now denies the base list its wheel
//! (the panel child ui is disabled while `any_shell_open()`), so a wheel
//! over the modal only ever scrolls the modal.
//!
//! The harness drives the full app headless (no `render()` → no GPU
//! device) over a provider seam whose process table is big enough that
//! BOTH scroll areas genuinely overflow: 30 groups (the base list) and a
//! 40-PID target group (the modal table). The pointer is parked on the
//! base list region *under* the modal — the exact overlap the bug lived
//! in — and the wheel is injected there.

use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use ott_ui::app::{OverTheTopApp, ProviderHandle};

/// The group the modal opens for: highest CPU (row 0 of the default
/// Cpu-descending sort) and 40 PIDs, so its detail table overflows.
const TARGET: &str = "GRP29";
const GROUP_COUNT: u32 = 30;
const TARGET_PID_BASE: u32 = 1001;
const TARGET_PID_COUNT: u32 = 40;

/// NM1 provider seam: the deterministic mock with the 5-group mock table
/// swapped for a big one — every other method delegates, so the layout
/// (GPU strip on, battery off) matches the default mock exactly.
struct BigProcessTable {
    inner: ott_core::MockTelemetryProvider,
}

impl BigProcessTable {
    fn groups(&mut self) -> Vec<ott_core::ProcessGroup> {
        (0..GROUP_COUNT)
            .map(|i| {
                let name = format!("GRP{i:02}");
                let target = name == TARGET;
                let pids = if target { TARGET_PID_COUNT } else { 1 };
                ott_core::ProcessGroup {
                    name: name.clone(),
                    cpu: if target { 99.0 } else { 1.0 + i as f32 },
                    mem: 512 * 1024 * 1024,
                    processes: (0..pids)
                        .map(|p| ott_core::ProcessInstance {
                            // Target PIDs 1001..=1040 — unique to the modal
                            // table's PID column; the others never open.
                            pid: if target {
                                TARGET_PID_BASE + p
                            } else {
                                5000 + i
                            },
                            name: name.clone(),
                            command: format!("--cmd-{i}-{p}"),
                            cpu: 1.0,
                            mem: 64 * 1024 * 1024,
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

impl ott_core::TelemetryProvider for BigProcessTable {
    fn sample(&mut self) -> ott_core::SystemSnapshot {
        self.inner.next_snapshot()
    }

    fn sample_processes(&mut self) -> Vec<ott_core::ProcessGroup> {
        self.groups()
    }

    fn sample_network(&mut self) -> Option<ott_core::NetworkSnapshot> {
        self.inner.sample_network()
    }

    fn sample_disks(&mut self) -> Vec<ott_core::PartitionInfo> {
        self.inner.sample_disks()
    }

    fn sample_gpu(&mut self) -> Option<ott_core::GpuSnapshot> {
        self.inner.sample_gpu()
    }

    fn gpu_available(&self) -> bool {
        self.inner.gpu_available()
    }
}

/// The active var_c layout rect for `panel` at 1440×900 — the same
/// dispatch the app paints from (GPU strip on via the provider probe,
/// battery/lens gates mirroring the default mock).
fn active_rect(panel: ott_ui::layout::Panel) -> egui::Rect {
    let rects = ott_ui::layout::active_panels(
        egui::vec2(1440.0, 900.0),
        ott_ui::layout::LayoutOptions {
            gpu_enabled: true,
            global_net_enabled: true,
            ..Default::default()
        },
    );
    rects
        .into_iter()
        .find(|(p, _)| *p == panel)
        .map(|(_, r)| r)
        .expect("Processes panel in the active layout")
}

/// Every painted text shape paired with its screen position — the
/// `FullOutput::shapes` probe (painter text never reaches the widget
/// tree, so shapes are the only headless witness of scroll offsets).
fn text_shapes(harness: &Harness<OverTheTopApp>) -> Vec<(String, egui::Pos2)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos)),
            _ => None,
        })
        .collect()
}

/// The base viewer's group-name rows: name texts right of the panel's
/// left edge (the modal's header/NAME-column copies of the same names
/// all sit left of it), as a sorted `(name, y)` list.
fn base_rows(texts: &[(String, egui::Pos2)], min_x: f32) -> Vec<(String, f32)> {
    let mut rows: Vec<(String, f32)> = texts
        .iter()
        .filter(|(s, p)| s.starts_with("GRP") && p.x >= min_x)
        .map(|(s, p)| (s.clone(), p.y))
        .collect();
    rows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    rows
}

/// The modal table's PID rows (the `1001..=1040` column — unique to it),
/// as a sorted `(pid, y)` list.
fn pid_rows(texts: &[(String, egui::Pos2)]) -> Vec<(String, f32)> {
    let pids: Vec<String> = (TARGET_PID_BASE..TARGET_PID_BASE + TARGET_PID_COUNT)
        .map(|p| p.to_string())
        .collect();
    let mut rows: Vec<(String, f32)> = texts
        .iter()
        .filter(|(s, _)| pids.contains(s))
        .map(|(s, p)| (s.clone(), p.y))
        .collect();
    rows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    rows
}

/// NM1: with the process-detail modal open, a wheel injected over the
/// base process viewer *underneath* the modal scrolls the modal's PID
/// table and leaves the base list's row offsets at exactly 0.
#[test]
fn modal_scroll_never_bleeds_to_base_process_viewer() {
    // No `.wgpu()`: the probe reads `output().shapes` and never renders,
    // so the lazy renderer never creates a GPU device (no GPU lock).
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(BigProcessTable {
        inner: ott_core::MockTelemetryProvider::new(),
    })));
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .build_eframe(|cc| OverTheTopApp::with_direct_provider(cc, provider));
    harness.step();

    // The bug's living room: the base list region ∩ the modal table body.
    // The pointer parks here — over the base viewer, under the modal.
    let proc_geo =
        ott_ui::widgets::processes::geometry(active_rect(ott_ui::layout::Panel::Processes));
    let list = proc_geo.list;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let geo = ott_ui::widgets::process_detail::modal_geometry(screen, false, false);
    let overlap = list.intersect(geo.table_body);
    assert!(
        !overlap.is_negative(),
        "the modal table must overlap the base list region for the probe to mean anything"
    );
    let pointer = overlap.center();

    // Open the modal: click row 0 (GRP29 — the highest-CPU row).
    let row0 = egui::pos2(
        proc_geo.name_x + 40.0,
        list.min.y + 0.5 * ott_ui::widgets::processes::ROW_HEIGHT,
    );
    harness.hover_at(row0);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: row0,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
    harness.step();
    let open = text_shapes(&harness);
    assert!(
        open.iter().any(|(s, _)| s == "STOP ALL"),
        "the modal must be open before the wheel probe"
    );

    // Before: the wheel-less baseline of both tables.
    let before = text_shapes(&harness);

    // Pointer over the base viewer under the modal, then the wheel.
    harness.hover_at(pointer);
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -200.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    // Let the scroll physics settle (same 60-step window as the sysinfo
    // wheel test in `ui_snapshots.rs`).
    for _ in 0..60 {
        harness.step();
    }
    let after = text_shapes(&harness);

    // 1. The modal scrolled: its PID rows moved.
    assert_ne!(
        pid_rows(&before),
        pid_rows(&after),
        "the modal's PID table must scroll — the wheel must not die before it"
    );
    // 2. The base viewer did NOT: every group-name row kept its exact y.
    assert_eq!(
        base_rows(&before, list.min.x),
        base_rows(&after, list.min.x),
        "the base process viewer must not scroll while the modal is open"
    );
    // 3. Sanity: the modal survived the wheel storm.
    assert!(
        text_shapes(&harness).iter().any(|(s, _)| s == "STOP ALL"),
        "the modal must stay open through the wheel"
    );
}
