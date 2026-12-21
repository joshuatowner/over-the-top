//! Top-level `eframe::App` for the Over-the-Top dashboard: live mode polls
//! telemetry on a background thread (repaint-on-demand, history rings advance
//! **only** on new snapshots); `--demo` samples a mock provider on a timed
//! repaint; headless tests keep explicit deterministic stepping.

mod cadence;
mod panels;
mod poller;
mod probes;
mod sample_log;

pub use cadence::UpdateCadence;
pub use poller::{PollCadences, TelemetryPoller, NET_LOG_CAPACITY};
pub use sample_log::{SampleLog, SharedLog, Timed};

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::anim::HEADLESS_TICK_MS;
use crate::{layout, theme, widgets};

/// Shared, thread-safe handle to a telemetry source.
pub type ProviderHandle = Arc<Mutex<Box<dyn ott_core::TelemetryProvider>>>;

/// The Over-the-Top dashboard application.
pub struct OverTheTopApp {
    /// Loaded user config (`Config::load_default()` at startup); drives the
    /// poller and per-widget cadence intervals.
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
    /// T20: dial motion state, advanced once per pushed sample.
    cpu_anims: widgets::cpu::CpuAnims,
    /// T20: deterministic virtual animation clock (ms) for non-live modes —
    /// advances [`HEADLESS_TICK_MS`] per pushed sample so headless snapshots
    /// stay byte-deterministic.
    anim_clock_ms: u64,
    /// T19: the memory block-matrix refreshes on its own calm cadence
    /// (`config.memory_poll_interval_ms`, default 5s), not every telemetry
    /// poll.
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
    /// T35: open process-detail modal (group + PID selection + kill feedback);
    /// `None` when closed.
    process_detail: Option<widgets::process_detail::ProcessDetailState>,
    /// T27: network dotflow state (per-lane interpolators + column ring).
    network: widgets::network::NetworkState,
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
    /// T34: latest GPU/VRAM sample for the strip widget (refreshed on the
    /// calm 4s cadence; `None` renders v1's pre-first-update gray strip).
    gpu_snapshot: Option<ott_core::GpuSnapshot>,
    /// T34: GPU sampling cadence (v1 `gpu.timing.updateInterval`: 4s).
    gpu_cadence: UpdateCadence,
    /// T34: GPU strip enabled = config toggle AND provider boot probe
    /// (v1 `gpuPresent()`); off by default so dashboards stay byte-identical.
    gpu_enabled: bool,
    /// Monotonic reference for the cadence clocks (elapsed since assembly).
    started: Instant,
    /// `Some(interval)` in `--demo` mode: each frame re-arms a timed repaint
    /// so the mock data animates. `None` in live and headless modes.
    demo_repaint: Option<Duration>,
}

impl OverTheTopApp {
    /// Construct the app with the default provider: live `sysinfo` telemetry
    /// on a background poll thread, polling at the configured interval.
    ///
    /// O3: the user config loads **before** the provider is constructed, so
    /// v1's cadences (process/temp intervals) and the interface preference
    /// are wired into the provider itself.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = ott_core::Config::load_default();
        let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
            ott_core::SysinfoProvider::with_config(&config),
        )));
        Self::with_provider_config(cc, provider, config)
    }

    /// Construct the app with an explicit provider, spawning the live polling
    /// thread (real telemetry mode). The poll/network cadences come from the
    /// given config (O3: loaded via `Config::load_default()` in
    /// [`new`](Self::new)).
    pub fn with_provider_config(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
        config: ott_core::Config,
    ) -> Self {
        theme::install(cc);
        let interval = poll_interval(&config);
        let net_interval = network_bandwidth_interval(&config);
        // T34: boot-probe GPU availability BEFORE the poller thread can hold
        // the provider lock (v1 `gpuPresent()` semantics).
        let gpu_enabled = config.gpu_enabled && provider_gpu_available(&provider);
        let ctx = cc.egui_ctx.clone();
        // F2: shared timestamped logs — the poller thread records every
        // sample, the UI drains them, so history survives frame-less frames.
        // O3: the CPU log capacity follows `history_samples` (one entry per
        // dial segment), so a frozen-UI catch-up replays a full ring.
        let cpu_log: SharedLog<ott_core::SystemSnapshot> =
            Arc::new(Mutex::new(SampleLog::new(config.history_samples)));
        let net_log: SharedLog<ott_core::NetworkSnapshot> =
            Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
        let poller = TelemetryPoller::spawn(
            provider.clone(),
            PollCadences {
                cpu: interval,
                net: net_interval,
            },
            ctx.clone(),
            cpu_log,
            net_log,
        );
        let probes = probes::ProbeSource::spawn_live(ctx, &config);
        let mut app = Self::assemble(provider, Some(poller), config, probes);
        app.gpu_enabled = gpu_enabled;
        app
    }

    /// Construct the app with a provider sampled synchronously on the UI
    /// thread (no background polling). Used by headless snapshot tests,
    /// which stay fully deterministic under explicit stepping.
    pub fn with_direct_provider(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
    ) -> Self {
        Self::with_direct_provider_config(cc, provider, ott_core::Config::default())
    }

    /// Direct-mode construction with an explicit config (T34: the GPU-on
    /// snapshot tests opt in via `gpu_enabled`; O3: probe cadences/targets
    /// and the history-ring size follow this config).
    pub fn with_direct_provider_config(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
        config: ott_core::Config,
    ) -> Self {
        theme::install(cc);
        let probes = probes::ProbeSource::direct(&config);
        let mut app = Self::assemble(provider.clone(), None, config.clone(), probes);
        app.gpu_enabled = config.gpu_enabled && provider_gpu_available(&provider);
        app
    }

    /// Construct the app for `--demo` mode: synchronous mock sampling with a
    /// timed repaint so the dashboard animates at the configured poll rate.
    pub fn with_demo_provider(cc: &eframe::CreationContext<'_>, provider: ProviderHandle) -> Self {
        theme::install(cc);
        let config = ott_core::Config::load_default();
        let probes = probes::ProbeSource::direct(&config);
        let mut app = Self::assemble(provider.clone(), None, config.clone(), probes);
        app.demo_repaint = Some(poll_interval(&config));
        // T34: demo honors the config GPU toggle against the mock provider.
        app.gpu_enabled = config.gpu_enabled && provider_gpu_available(&provider);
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
        // Bind before `config` moves into the struct below.
        let history_samples = config.history_samples;
        Self {
            // O3: badge fades are tied to the configured probe cadences.
            net_status: widgets::net_status::NetStatusState::with_intervals(
                config.ping_interval_ms,
                config.web_interval_ms,
            ),
            probes,
            memory_cadence: UpdateCadence::new(memory_poll_interval(&config)),
            memory_snapshot: None,
            memory_permutations: widgets::memory::PermutationCache::default(),
            process_groups: Vec::new(),
            process_sort: ott_core::ProcessSort::default(),
            process_detail: None,
            network: widgets::network::NetworkState::new(),
            disk_partitions: Vec::new(),
            disk_cadence: UpdateCadence::new(Duration::from_millis(
                widgets::disk::POLL_INTERVAL_MS,
            )),
            disk_blobs: widgets::disk_blobs::DiskBlobsState::default(),
            disk_hovered: None,
            gpu_snapshot: None,
            gpu_cadence: UpdateCadence::new(gpu_poll_interval(&config)),
            gpu_enabled: false,
            started: Instant::now(),
            config,
            provider,
            poller,
            current: None,
            // O3: the history ring holds `history_samples` segments (default
            // 100), with one T20 fade clock per segment.
            cpu_history: widgets::cpu::CpuHistory::with_capacity(history_samples),
            cpu_anims: widgets::cpu::CpuAnims::with_capacity(history_samples),
            anim_clock_ms: 0,
            demo_repaint: None,
        }
    }

    /// Pull the snapshot for the frame being drawn, advancing the rolling
    /// histories **only when a genuinely new snapshot arrives** — never on
    /// plain repaints. Live mode drains the background poller's timestamped
    /// logs (F2 catch-up) and never blocks on the provider mutex (T6
    /// never-block contract); direct mode (tests, `--demo`) samples
    /// synchronously.
    fn take_frame_snapshot(&mut self) -> ott_core::SystemSnapshot {
        let snapshot = if self.poller.is_some() {
            // F2: drain every timestamped sample the poller recorded since the
            // previous frame — history advances at the *sample* rate, not the
            // frame rate. A throttled/frozen UI (unfocused, minimized, another
            // desktop) catches up in order on wake: nothing is lost and the
            // bounded logs guarantee no unbounded catch-up burst.
            let cpu_samples = self
                .poller
                .as_ref()
                .map_or_else(Vec::new, |poller| poller.drain_cpu());
            let net_samples = self
                .poller
                .as_ref()
                .map_or_else(Vec::new, |poller| poller.drain_net());
            let mut arrived = None;
            for timed in cpu_samples {
                self.push_history_at(&timed.value, timed.at_ms);
                arrived = Some(timed.value);
            }
            for timed in net_samples {
                self.network.push(&timed.value, timed.at_ms);
            }
            let snapshot = match arrived {
                Some(snapshot) => {
                    self.current = Some(snapshot.clone());
                    snapshot
                }
                // No new telemetry: redraw the last snapshot (or a zeroed one
                // before the first poll lands) WITHOUT touching history.
                None => self
                    .current
                    .clone()
                    .unwrap_or_else(ott_core::SystemSnapshot::zeroed),
            };
            // T25/F7: process groups arrive from the poller thread — the 3s
            // `sample_processes` refresh (~17ms) never runs on the UI thread.
            // Swap in the newest generation when one landed: a move, never a
            // deep clone, and never a provider-mutex wait.
            if let Some(groups) = self
                .poller
                .as_ref()
                .and_then(TelemetryPoller::drain_processes)
            {
                self.process_groups = groups;
            }
            // T29: partitions on the same calm cadence + never-block contract.
            if self
                .disk_cadence
                .due(self.started.elapsed().as_millis() as u64)
            {
                if let Ok(mut provider) = self.provider.try_lock() {
                    self.disk_partitions = provider.sample_disks();
                }
            }
            // T34: GPU/VRAM at v1's calm 4s cadence (same never-block contract).
            if self.gpu_enabled
                && self
                    .gpu_cadence
                    .due(self.started.elapsed().as_millis() as u64)
            {
                if let Ok(mut provider) = self.provider.try_lock() {
                    self.gpu_snapshot = provider.sample_gpu();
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
                // T34: field-level borrows keep this compatible with the
                // provider guard held above.
                if self.gpu_enabled
                    && self
                        .gpu_cadence
                        .due(self.started.elapsed().as_millis() as u64)
                {
                    self.gpu_snapshot = provider.sample_gpu();
                }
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

    /// Advance the rolling CPU history with one newly-arrived snapshot and
    /// feed the T20 dial motion state once per sample (never on plain
    /// repaints); outside live mode the frozen virtual animation clock
    /// advances here.
    fn push_history(&mut self, snapshot: &ott_core::SystemSnapshot) {
        self.push_history_at(snapshot, self.anim_now_ms());
        if self.poller.is_none() {
            self.anim_clock_ms += HEADLESS_TICK_MS;
        }
    }

    /// Push one snapshot into the history ring + T20 motion state at an
    /// explicit animation timestamp — the F2 catch-up drain replays each
    /// buffered sample at its own recorded `at_ms`.
    fn push_history_at(&mut self, snapshot: &ott_core::SystemSnapshot, now_ms: u64) {
        let write_slot = self.cpu_history.next_slot();
        self.cpu_history
            .push(snapshot.cpu.overall, snapshot.cpu.temp);
        self.cpu_anims.on_push(write_slot, &snapshot.cpu, now_ms);
    }

    /// T20 animation clock for this frame: the wall clock in live mode, the
    /// deterministic virtual tick in direct/`--demo` modes.
    fn anim_now_ms(&self) -> u64 {
        if self.poller.is_some() {
            self.started.elapsed().as_millis() as u64
        } else {
            self.anim_clock_ms
        }
    }

    /// T19: refresh the widget-visible memory snapshot only when the calm
    /// memory cadence fires (the first frame always fires).
    fn refresh_memory_if_due(&mut self, snapshot: &ott_core::SystemSnapshot) {
        if self
            .memory_cadence
            .due(self.started.elapsed().as_millis() as u64)
        {
            self.memory_snapshot = Some(snapshot.memory.clone());
        }
    }

    /// The memory snapshot the widget renders for this frame (T19). Test seam.
    pub fn memory_snapshot(&self) -> Option<&ott_core::MemorySnapshot> {
        self.memory_snapshot.as_ref()
    }

    /// Samples buffered in the CPU history ring. Test seam: SPEC §6.2
    /// snapshot tests step the app until the ring holds the full
    /// `history_samples`-sample pre-seed run (O3 default: 100).
    pub fn cpu_history_len(&self) -> usize {
        self.cpu_history.sample_count()
    }

    /// F7: the delay until the next frame that can change the rendered
    /// output — the fastest moving source wins (dial ease → speed walk →
    /// fades, plus the badges' fade clocks), snapped to an event landing
    /// sooner. `None` when nothing moves: the app sleeps until the poller's
    /// `request_repaint` lands the next sample (F1 measured the old fixed
    /// 33ms re-arm at 100% duty, 30–44 Hz forever).
    fn repaint_delay_ms(&self, now_ms: u64) -> Option<u64> {
        let cpu = self.cpu_anims.repaint_step_ms(now_ms);
        let net = self.net_status.repaint_step_ms(now_ms);
        match (cpu, net) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (some, none) => some.or(none),
        }
    }
}

/// Poll interval from config: O3 clamps to the [`ott_core::MIN_POLL_INTERVAL_MS`]
/// floor (a sub-500ms value would burn CPU for no visible gain, and a 0ms
/// value would turn the poll thread into a busy loop).
fn poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.effective_poll_interval_ms())
}

/// O3: network throughput poll interval from config (v1 2s default),
/// clamped to ≥1ms (a 0ms value would sample network on every CPU poll).
fn network_bandwidth_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.network_bandwidth_interval_ms.max(1))
}

/// T19: memory refresh interval from config, clamped to ≥1ms (a 0ms value
/// would refresh memory on every frame — the opposite of the calm cadence).
fn memory_poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.memory_poll_interval_ms.max(1))
}

/// T34: GPU poll interval from config (v1 4s default), clamped to ≥1ms.
fn gpu_poll_interval(config: &ott_core::Config) -> Duration {
    Duration::from_millis(config.gpu_poll_interval_ms.max(1))
}

/// T34 boot-probe gate (v1 `gpuPresent()`): non-blocking availability —
/// a busy provider reads as unavailable, so the UI thread never waits on
/// the poller's lock (T6 never-block contract).
fn provider_gpu_available(provider: &ProviderHandle) -> bool {
    provider
        .try_lock()
        .map(|provider| provider.gpu_available())
        .unwrap_or(false)
}

impl eframe::App for OverTheTopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // `--demo` mode: re-arm a timed repaint so the mock data animates.
        if let Some(interval) = self.demo_repaint {
            ui.ctx().request_repaint_after(interval);
        }
        // Dot-grid background covering the whole viewport.
        let screen_rect = ui.max_rect();
        widgets::dot_grid::paint(ui, screen_rect);

        let options = layout::LayoutOptions {
            gpu_enabled: self.gpu_enabled,
        };
        let layout = layout::Layout::compute_with_options(screen_rect.size(), options);
        let snapshot = self.take_frame_snapshot();
        let now_ms = self.anim_now_ms();
        // T20/F7: live mode re-arms only while something can still change —
        // the dial's motion tiers and the badges' fade clocks, snapped to the
        // next event. When nothing moves there is no re-arm: the poller's
        // `request_repaint` wakes the app on the next sample.
        if self.poller.is_some() {
            if let Some(delay) = self.repaint_delay_ms(now_ms) {
                ui.ctx()
                    .request_repaint_after(Duration::from_millis(delay.max(1)));
            }
        }
        self.paint_panels(ui, &layout.rects, &snapshot, now_ms);

        // T35: process-detail modal — topmost overlay.
        self.paint_process_detail_modal(ui, screen_rect);
    }
}

#[cfg(test)]
mod f7_tests;
#[cfg(test)]
mod tests;
