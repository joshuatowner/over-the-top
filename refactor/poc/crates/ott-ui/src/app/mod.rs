//! Top-level `eframe::App` for the Over-the-Top dashboard.
//!
//! Live mode polls telemetry on a background thread (repaint-on-demand);
//! history rings advance **only** when a new snapshot actually arrives.
//! `--demo` mode samples a mock provider synchronously and animates on a
//! timed repaint; headless tests keep explicit deterministic stepping.

mod cadence;
mod probes;

pub use cadence::UpdateCadence;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::anim::HEADLESS_TICK_MS;
use crate::{layout, theme, widgets};

/// Live-mode animation repaint interval (~30fps): while any T20 primitive
/// (speed interpolation, core ease, 5s fade) is still moving between polls,
/// the UI re-arms itself so the motion actually advances on screen.
const ANIM_REPAINT: Duration = Duration::from_millis(33);

/// Shared, thread-safe handle to a telemetry source.
pub type ProviderHandle = Arc<Mutex<Box<dyn ott_core::TelemetryProvider>>>;

/// Background telemetry poller: sends fresh snapshots over a channel and
/// requests repaints on the UI thread.
pub struct TelemetryPoller {
    rx: Receiver<ott_core::SystemSnapshot>,
    /// Drop this to stop the thread.
    stop: Option<Sender<()>>,
}

impl TelemetryPoller {
    /// Spawn a polling thread using `provider` at `interval`, requesting a
    /// repaint on every new snapshot. `egui::Context` is internally
    /// `Arc`-backed, so it is cheap and safe to move into the thread.
    pub fn spawn(provider: ProviderHandle, interval: Duration, ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();

        std::thread::Builder::new()
            .name("ott-telemetry".into())
            .spawn(move || {
                loop {
                    let snapshot = {
                        // Poison-safe: snapshots are plain data.
                        let mut p = provider.lock().unwrap_or_else(|e| e.into_inner());
                        p.sample()
                    };
                    if tx.send(snapshot).is_err() {
                        break; // UI gone.
                    }
                    ctx.request_repaint();
                    // Sleep the poll interval, waking early if asked to stop.
                    if stop_rx.recv_timeout(interval).is_ok() {
                        break;
                    }
                }
            })
            .expect("spawn telemetry thread");

        Self {
            rx,
            stop: Some(stop_tx),
        }
    }

    /// Build a poller around pre-built channels without spawning a thread.
    ///
    /// Test seam: behavioral tests deliver snapshots on demand through `rx`
    /// and verify that history advances only for those deliveries.
    pub fn from_channels(rx: Receiver<ott_core::SystemSnapshot>, stop: Option<Sender<()>>) -> Self {
        Self { rx, stop }
    }

    /// Take the newest snapshot that arrived **since the previous call**.
    ///
    /// Returns `None` when no new poll landed — plain UI repaints must never
    /// be mistaken for fresh telemetry.
    pub fn poll_new(&mut self) -> Option<ott_core::SystemSnapshot> {
        let mut newest = None;
        while let Ok(snapshot) = self.rx.try_recv() {
            newest = Some(snapshot);
        }
        newest
    }
}

impl Drop for TelemetryPoller {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// The Over-the-Top dashboard application.
pub struct OverTheTopApp {
    /// Loaded user config (`Config::load_default()` at startup). Drives the
    /// poller and memory cadence intervals; widget-level settings arrive in
    /// later phases.
    #[allow(dead_code)]
    config: ott_core::Config,
    provider: ProviderHandle,
    /// Live background polling (real mode). `None` for headless tests and
    /// `--demo`, which sample the provider synchronously each frame.
    poller: Option<TelemetryPoller>,
    /// Most recent snapshot seen in live mode; redrawn on frames where no
    /// new telemetry arrived (never re-pushed into history).
    current: Option<ott_core::SystemSnapshot>,
    /// Rolling CPU usage history for the annulus widget.
    cpu_history: widgets::cpu::CpuHistory,
    /// T20: dial motion state (lagged speed interpolation, 250ms per-core
    /// ease, 5s per-slot fade clocks), advanced once per pushed sample.
    cpu_anims: widgets::cpu::CpuAnims,
    /// T20: deterministic virtual animation clock (ms) for non-live modes —
    /// advances [`HEADLESS_TICK_MS`] per pushed sample so headless snapshots
    /// stay byte-deterministic. Live mode ignores it and uses the wall clock.
    anim_clock_ms: u64,
    /// T19: the memory block-matrix refreshes on its own calm cadence
    /// (`config.memory_poll_interval_ms`, default 5s) instead of churning on
    /// every telemetry poll.
    memory_cadence: UpdateCadence,
    /// The memory snapshot last handed to the widget (refreshed only when
    /// [`memory_cadence`](Self::memory_cadence) fires).
    memory_snapshot: Option<ott_core::MemorySnapshot>,
    /// T19: shuffled fill-order permutation, cached per grid size and
    /// regenerated only on resize.
    memory_permutations: widgets::memory::PermutationCache,
    /// T25: grouped read-only process list for the processes widget
    /// (providers cache internally at the 3s cadence).
    process_groups: Vec<ott_core::ProcessGroup>,
    /// T25: processes-list sort attribute (v1 default: CPU descending).
    process_sort: ott_core::ProcessSort,
    /// T27: network dotflow state (per-lane interpolators + column ring).
    network: widgets::network::NetworkState,
    /// T27: live-mode network sampling cadence (v1 2s `bandwidthUpdateInterval`).
    network_cadence: UpdateCadence,
    /// T29: partition list for the disk widget (providers filter + sort).
    disk_partitions: Vec<ott_core::PartitionInfo>,
    /// T29: live-mode disk sampling cadence (calm 5s; v1 loads once on mount).
    disk_cadence: UpdateCadence,
    /// T33: Voronoi blob chart cache (the T30–T32 pipeline reruns only when
    /// the partition table changes).
    disk_blobs: widgets::disk_blobs::DiskBlobsState,
    /// T33: hover shared between the blob chart and the T29 partition list
    /// (v1 `hoveredDiskId`), reset every frame.
    disk_hovered: Option<String>,
    /// T28: hexagon status-badge state (ping/web probe outcomes).
    net_status: widgets::net_status::NetStatusState,
    /// T28: probe source feeding the badges (mock in direct, thread in live).
    probes: probes::ProbeSource,
    /// Monotonic reference for the cadence clocks (elapsed since assembly).
    started: Instant,
    /// `Some(interval)` in `--demo` mode: each frame re-arms a timed repaint
    /// so the mock data animates smoothly. `None` in live and headless modes
    /// (tests keep explicit, deterministic stepping).
    demo_repaint: Option<Duration>,
}

impl OverTheTopApp {
    /// Construct the app with the default provider: live `sysinfo` telemetry
    /// on a background poll thread, polling at the configured interval.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::with_provider(
            cc,
            Arc::new(Mutex::new(Box::new(ott_core::SysinfoProvider::new()))),
        )
    }

    /// Construct the app with an explicit provider, spawning the live polling
    /// thread (real telemetry mode). The poll interval comes from the loaded
    /// user config (`~/.config/over-the-top/config.toml`, defaults if absent).
    pub fn with_provider(cc: &eframe::CreationContext<'_>, provider: ProviderHandle) -> Self {
        theme::install(cc);
        let config = ott_core::Config::load_default();
        let interval = poll_interval(&config);
        let ctx = cc.egui_ctx.clone();
        let poller = TelemetryPoller::spawn(provider.clone(), interval, ctx.clone());
        let probes = probes::ProbeSource::spawn_live(ctx);
        Self::assemble(provider, Some(poller), config, probes)
    }

    /// Construct the app with a provider sampled synchronously on the UI
    /// thread (no background polling). Used by headless snapshot tests,
    /// which stay fully deterministic under explicit stepping.
    pub fn with_direct_provider(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
    ) -> Self {
        theme::install(cc);
        let probes = probes::ProbeSource::direct();
        Self::assemble(provider, None, ott_core::Config::default(), probes)
    }

    /// Construct the app for `--demo` mode: synchronous mock sampling with a
    /// timed repaint (`request_repaint_after`) so the dashboard animates at
    /// the configured poll rate.
    pub fn with_demo_provider(cc: &eframe::CreationContext<'_>, provider: ProviderHandle) -> Self {
        theme::install(cc);
        let config = ott_core::Config::load_default();
        let probes = probes::ProbeSource::direct();
        let mut app = Self::assemble(provider, None, config.clone(), probes);
        app.demo_repaint = Some(poll_interval(&config));
        app
    }

    /// Assemble the app from pre-built parts (no theme install). Shared by
    /// the public constructors and the behavioral unit tests below.
    fn assemble(
        provider: ProviderHandle,
        poller: Option<TelemetryPoller>,
        config: ott_core::Config,
        probes: probes::ProbeSource,
    ) -> Self {
        Self {
            net_status: widgets::net_status::NetStatusState::new(),
            probes,
            memory_cadence: UpdateCadence::new(memory_poll_interval(&config)),
            memory_snapshot: None,
            memory_permutations: widgets::memory::PermutationCache::default(),
            process_groups: Vec::new(),
            process_sort: ott_core::ProcessSort::default(),
            network: widgets::network::NetworkState::new(),
            network_cadence: UpdateCadence::new(Duration::from_millis(
                widgets::network::POLL_INTERVAL_MS,
            )),
            disk_partitions: Vec::new(),
            disk_cadence: UpdateCadence::new(Duration::from_millis(
                widgets::disk::POLL_INTERVAL_MS,
            )),
            disk_blobs: widgets::disk_blobs::DiskBlobsState::default(),
            disk_hovered: None,
            started: Instant::now(),
            config,
            provider,
            poller,
            current: None,
            cpu_history: widgets::cpu::CpuHistory::new(),
            cpu_anims: widgets::cpu::CpuAnims::new(),
            anim_clock_ms: 0,
            demo_repaint: None,
        }
    }

    /// Pull the snapshot for the frame being drawn, advancing the rolling
    /// histories **only when a genuinely new snapshot arrives** — never on
    /// plain repaints.
    ///
    /// Live mode drains the poller channel and never locks the provider
    /// mutex on the UI thread (the background poller owns it), so startup
    /// frames render instantly from the cached/zeroed snapshot. Direct mode
    /// (tests, `--demo`) samples synchronously; every frame is a new sample.
    fn take_frame_snapshot(&mut self) -> ott_core::SystemSnapshot {
        let snapshot = if self.poller.is_some() {
            let arrived = self.poller.as_mut().and_then(|poller| poller.poll_new());
            let snapshot = match arrived {
                Some(snapshot) => {
                    self.current = Some(snapshot.clone());
                    self.push_history(&snapshot);
                    snapshot
                }
                // No new telemetry: redraw the last snapshot (or a zeroed one
                // before the first poll lands) WITHOUT touching history.
                None => self
                    .current
                    .clone()
                    .unwrap_or_else(ott_core::SystemSnapshot::zeroed),
            };
            // T25: refresh the process list with a NON-BLOCKING lock — the
            // poller thread may hold it; a busy UI thread must never wait.
            if let Ok(mut provider) = self.provider.try_lock() {
                self.process_groups = provider.sample_processes();
            }
            // T27: sample the network at the calm v1 cadence (same
            // never-block contract as the process list).
            if self
                .network_cadence
                .due(self.started.elapsed().as_millis() as u64)
            {
                if let Ok(mut provider) = self.provider.try_lock() {
                    if let Some(net) = provider.sample_network() {
                        self.network.push(&net, self.anim_now_ms());
                    }
                }
            }
            // T29: partition list on the same calm cadence + never-block contract.
            if self
                .disk_cadence
                .due(self.started.elapsed().as_millis() as u64)
            {
                if let Ok(mut provider) = self.provider.try_lock() {
                    self.disk_partitions = provider.sample_disks();
                }
            }
            snapshot
        } else {
            // Direct mode: synchronous sample; each frame is a new snapshot.
            // Poison-safe: telemetry snapshots are plain data.
            let snapshot = {
                let mut provider = self.provider.lock().unwrap_or_else(|e| e.into_inner());
                let snapshot = provider.sample();
                self.process_groups = provider.sample_processes();
                if let Some(net) = provider.sample_network() {
                    self.network.push(&net, self.anim_now_ms());
                }
                self.disk_partitions = provider.sample_disks();
                snapshot
            };
            self.push_history(&snapshot);
            snapshot
        };
        let now = self.anim_now_ms();
        self.probes.tick(&mut self.net_status, now);
        self.refresh_memory_if_due(&snapshot);
        snapshot
    }

    /// Advance the rolling CPU history with one newly-arrived snapshot. The
    /// memory block-matrix renders from the cadence-gated
    /// [`memory_snapshot`](Self::memory_snapshot) instead (T19).
    ///
    /// Also feeds the T20 dial motion state once per sample (never on plain
    /// repaints) and, outside live mode, advances the frozen virtual
    /// animation clock so headless snapshots stay deterministic.
    fn push_history(&mut self, snapshot: &ott_core::SystemSnapshot) {
        let write_slot = self.cpu_history.next_slot();
        self.cpu_history
            .push(snapshot.cpu.overall, snapshot.cpu.temp);
        self.cpu_anims
            .on_push(write_slot, &snapshot.cpu, self.anim_now_ms());
        if self.poller.is_none() {
            self.anim_clock_ms += HEADLESS_TICK_MS;
        }
    }

    /// T20 animation clock for this frame: the wall clock in live mode (the
    /// 250ms ease and 5s fades advance in real time between polls), the
    /// deterministic virtual tick in direct/`--demo` modes.
    fn anim_now_ms(&self) -> u64 {
        if self.poller.is_some() {
            self.started.elapsed().as_millis() as u64
        } else {
            self.anim_clock_ms
        }
    }

    /// T19: refresh the widget-visible memory snapshot only when the calm
    /// memory cadence fires (default: every 5s, first frame always fires).
    fn refresh_memory_if_due(&mut self, snapshot: &ott_core::SystemSnapshot) {
        if self
            .memory_cadence
            .due(self.started.elapsed().as_millis() as u64)
        {
            self.memory_snapshot = Some(snapshot.memory.clone());
        }
    }

    /// The memory snapshot the widget renders for this frame (T19: refreshed
    /// only on the calm 5s cadence). Test seam.
    pub fn memory_snapshot(&self) -> Option<&ott_core::MemorySnapshot> {
        self.memory_snapshot.as_ref()
    }

    /// Samples currently buffered in the CPU history ring. Test seam: SPEC
    /// §6.2 snapshot tests step the app until the ring holds the full
    /// 60-sample pre-seed run.
    pub fn cpu_history_len(&self) -> usize {
        self.cpu_history.sample_count()
    }
}

/// Poll interval from config, clamped to ≥1ms (a 0ms interval would turn
/// the poll thread into a busy loop).
fn poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.poll_interval_ms.max(1))
}

/// T19: memory refresh interval from config, clamped to ≥1ms (a 0ms value
/// would refresh memory on every frame — the opposite of the calm cadence).
fn memory_poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.memory_poll_interval_ms.max(1))
}

impl eframe::App for OverTheTopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // `--demo` mode: re-arm a timed repaint so the mock data animates on
        // the poll cadence. Live mode repaints on demand from the poll thread;
        // headless tests repaint only when driven explicitly.
        if let Some(interval) = self.demo_repaint {
            ui.ctx().request_repaint_after(interval);
        }

        // Dot-grid background covering the whole viewport.
        let screen_rect = ui.max_rect();
        widgets::dot_grid::paint(ui, screen_rect);

        let layout = layout::Layout::compute(screen_rect.size());
        let snapshot = self.take_frame_snapshot();
        let now_ms = self.anim_now_ms();

        // T20: in live mode, keep repainting while any dial primitive is
        // still moving between polls (lagged speed interpolation, 250ms core
        // ease, 5s fade clocks). Direct/headless modes repaint only when
        // driven explicitly — their frozen clock makes frames deterministic.
        if self.poller.is_some() && self.cpu_anims.animating(now_ms) {
            ui.ctx().request_repaint_after(ANIM_REPAINT);
        }

        for (panel, rect) in &layout.rects {
            // Borderless floating widgets (§3.3): no frames, title bars, or
            // borders — each widget paints directly onto the dot-lattice
            // canvas within its exact lattice rect.
            let painter = ui.painter_at(*rect);
            match panel {
                layout::Panel::Cpu => {
                    widgets::cpu::paint(widgets::cpu::CpuPaint {
                        ctx: ui.ctx(),
                        painter: &painter,
                        rect: *rect,
                        snapshot: &snapshot.cpu,
                        history: &self.cpu_history,
                        anims: &self.cpu_anims,
                        now_ms,
                    });
                }
                layout::Panel::Memory => {
                    // T19: render the cadence-gated memory snapshot (refreshed
                    // on the calm 5s cadence), never the per-poll one.
                    let zeroed = ott_core::SystemSnapshot::zeroed();
                    let memory = self.memory_snapshot.as_ref().unwrap_or(&zeroed.memory);
                    widgets::memory::paint(
                        ui.ctx(),
                        &painter,
                        *rect,
                        memory,
                        &mut self.memory_permutations,
                    );
                }
                layout::Panel::Processes => {
                    // T25: interactive list — needs a real child ui (scroll
                    // area, hover, sort buttons), not a painter-at.
                    let max_mem = self
                        .memory_snapshot
                        .as_ref()
                        .map_or(snapshot.memory.total, |m| m.total);
                    let mut child = egui::Ui::new(
                        ui.ctx().clone(),
                        egui::Id::unique("processes_panel"),
                        egui::UiBuilder::new().max_rect(*rect),
                    );
                    widgets::processes::paint(
                        &mut child,
                        &self.process_groups,
                        max_mem,
                        &mut self.process_sort,
                    );
                }
                layout::Panel::Network => {
                    // T27: dotflow lanes + legend row (painter-only, no
                    // interactivity — same never-block fetch as processes).
                    widgets::network::paint(ui.ctx(), &painter, *rect, &mut self.network);
                }
                layout::Panel::PingWeb => {
                    // T28: hexagon status badges (painter-only floater).
                    let st = &mut self.net_status;
                    widgets::net_status::paint(ui.ctx(), &painter, *rect, st, now_ms);
                }
                layout::Panel::Disk => {
                    // T33: v1 `DiskDisplay` — blob chart + divider + list.
                    self.disk_hovered = None;
                    widgets::disk_blobs::paint_display(
                        ui,
                        *rect,
                        &mut self.disk_blobs,
                        &self.disk_partitions,
                        &mut self.disk_hovered,
                    );
                }
                // T21 reserves this lattice rect; the GPU widget lands in a
                // later phase and must not paint placeholder content yet.
                layout::Panel::Gpu => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
