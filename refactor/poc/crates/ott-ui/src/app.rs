//! Top-level `eframe::App` for the Over-the-Top dashboard.
//!
//! Live mode polls telemetry on a background thread (repaint-on-demand);
//! history rings advance **only** when a new snapshot actually arrives.
//! `--demo` mode samples a mock provider synchronously and animates on a
//! timed repaint; headless tests keep explicit deterministic stepping.
//!
//! Per T19, the memory block-matrix refreshes on its own calm cadence
//! ([`ott_core::Config::memory_poll_interval_ms`], default 5s) instead of
//! churning on every 1s telemetry poll.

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

/// Per-subsystem refresh cadence (T19): a subsystem (here, the memory block
/// matrix) updates on its own calmer interval than the main telemetry stream,
/// so memory never churns on every 1s poll. Time is injected as elapsed
/// milliseconds by the caller, keeping the gate fully deterministic under
/// test (no wall-clock dependency inside this type).
#[derive(Debug, Clone)]
pub struct UpdateCadence {
    interval: Duration,
    last_update_ms: Option<u64>,
}

impl UpdateCadence {
    /// A cadence that refreshes at most once per `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_update_ms: None,
        }
    }

    /// Refresh interval of this gate.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// `true` (and stamps `now_ms`) when at least `interval` has elapsed
    /// since the last update; the very first call always fires so the
    /// subsystem renders immediately at startup.
    pub fn due(&mut self, now_ms: u64) -> bool {
        match self.last_update_ms {
            None => {
                self.last_update_ms = Some(now_ms);
                true
            }
            Some(last) if now_ms.saturating_sub(last) >= self.interval.as_millis() as u64 => {
                self.last_update_ms = Some(now_ms);
                true
            }
            Some(_) => false,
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
        let poller = TelemetryPoller::spawn(provider.clone(), interval, ctx);
        Self::assemble(provider, Some(poller), config)
    }

    /// Construct the app with a provider sampled synchronously on the UI
    /// thread (no background polling). Used by headless snapshot tests,
    /// which stay fully deterministic under explicit stepping.
    pub fn with_direct_provider(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
    ) -> Self {
        theme::install(cc);
        Self::assemble(provider, None, ott_core::Config::default())
    }

    /// Construct the app for `--demo` mode: synchronous mock sampling with a
    /// timed repaint (`request_repaint_after`) so the dashboard animates at
    /// the configured poll rate.
    pub fn with_demo_provider(cc: &eframe::CreationContext<'_>, provider: ProviderHandle) -> Self {
        theme::install(cc);
        let config = ott_core::Config::load_default();
        let mut app = Self::assemble(provider, None, config.clone());
        app.demo_repaint = Some(poll_interval(&config));
        app
    }

    /// Assemble the app from pre-built parts (no theme install). Shared by
    /// the public constructors and the behavioral unit tests below.
    fn assemble(
        provider: ProviderHandle,
        poller: Option<TelemetryPoller>,
        config: ott_core::Config,
    ) -> Self {
        Self {
            memory_cadence: UpdateCadence::new(memory_poll_interval(&config)),
            memory_snapshot: None,
            memory_permutations: widgets::memory::PermutationCache::default(),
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
            match arrived {
                Some(snapshot) => {
                    self.current = Some(snapshot.clone());
                    self.push_history(&snapshot);
                    snapshot
                }
                // No new telemetry: redraw the last snapshot (or a zeroed one
                // before the first poll lands) WITHOUT touching history or the
                // provider mutex.
                None => self
                    .current
                    .clone()
                    .unwrap_or_else(ott_core::SystemSnapshot::zeroed),
            }
        } else {
            // Direct mode: synchronous sample; each frame is a new snapshot.
            // Poison-safe: telemetry snapshots are plain data.
            let snapshot = {
                let mut provider = self.provider.lock().unwrap_or_else(|e| e.into_inner());
                provider.sample()
            };
            self.push_history(&snapshot);
            snapshot
        };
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
                    widgets::cpu::paint(
                        ui.ctx(),
                        &painter,
                        *rect,
                        &snapshot.cpu,
                        &self.cpu_history,
                        &self.cpu_anims,
                        now_ms,
                    );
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
                // T21 reserves these lattice rects; their widgets land in T23+
                // and must not paint placeholder content in the meantime.
                layout::Panel::Network
                | layout::Panel::PingWeb
                | layout::Panel::Processes
                | layout::Panel::Disk
                | layout::Panel::Gpu => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ott_core::TelemetryProvider as _;

    /// Assemble a live-mode app whose poller is fed by a test-controlled
    /// channel (no background thread). Returns `(app, tx)`; sending on `tx`
    /// simulates one new telemetry poll landing.
    fn live_app() -> (OverTheTopApp, Sender<ott_core::SystemSnapshot>) {
        let (tx, rx) = mpsc::channel();
        let (stop_tx, _stop_rx) = mpsc::channel();
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let poller = TelemetryPoller::from_channels(rx, Some(stop_tx));
        (
            OverTheTopApp::assemble(provider, Some(poller), ott_core::Config::default()),
            tx,
        )
    }

    /// T6 contract: 10 consecutive UI frames with no new poll must NOT push
    /// duplicate history entries — only genuine arrivals advance the rings.
    #[test]
    fn frames_without_new_polls_do_not_duplicate_history() {
        let (mut app, tx) = live_app();
        let mut mock = ott_core::MockTelemetryProvider::new();

        // Frame 1: one snapshot arrives → each ring advances exactly once.
        tx.send(mock.sample()).expect("send");
        let first = app.take_frame_snapshot();
        assert_eq!(app.cpu_history.sample_count(), 1);

        // Frames 2..=11: plain repaints, no new poll → no duplicate pushes,
        // and the cached snapshot is redrawn unchanged.
        for _ in 0..10 {
            let redrawn = app.take_frame_snapshot();
            assert_eq!(redrawn, first, "repaints must reuse the last snapshot");
            assert_eq!(app.cpu_history.sample_count(), 1);
        }

        // A second genuine arrival pushes exactly one more sample.
        tx.send(mock.sample()).expect("send");
        let second = app.take_frame_snapshot();
        assert_ne!(second, first, "mock frames must differ");
        assert_eq!(app.cpu_history.sample_count(), 2);
    }

    /// Before the first poll lands, live mode renders a zeroed snapshot
    /// without pushing anything into history.
    #[test]
    fn live_mode_before_first_poll_renders_zeroed() {
        let (mut app, _tx) = live_app();
        let snapshot = app.take_frame_snapshot();
        assert_eq!(snapshot, ott_core::SystemSnapshot::zeroed());
        assert_eq!(app.cpu_history.sample_count(), 0);
    }

    /// Direct mode (headless tests / `--demo`): every frame samples the
    /// provider synchronously and pushes one history entry per frame.
    #[test]
    fn direct_mode_pushes_one_sample_per_frame() {
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let mut app = OverTheTopApp::assemble(provider, None, ott_core::Config::default());
        assert!(
            app.demo_repaint.is_none(),
            "headless mode must not auto-repaint"
        );
        for _ in 0..10 {
            app.take_frame_snapshot();
        }
        assert_eq!(app.cpu_history.sample_count(), 10);
    }

    /// Live mode must never lock the provider mutex on the UI thread: the
    /// poller thread owns it. Holding the lock across a frame proves the
    /// frame path cannot deadlock on it.
    #[test]
    fn live_mode_frame_does_not_lock_provider() {
        let (tx, rx) = mpsc::channel();
        let (stop_tx, _stop_rx) = mpsc::channel();
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let mut app = OverTheTopApp::assemble(
            provider.clone(),
            Some(TelemetryPoller::from_channels(rx, Some(stop_tx))),
            ott_core::Config::default(),
        );

        // Simulate the poller thread holding the provider lock.
        let held = provider.lock().expect("lock provider");
        let snapshot = app.take_frame_snapshot(); // must not block/deadlock
        assert_eq!(snapshot, ott_core::SystemSnapshot::zeroed());
        drop(held);

        // Sanity: once data arrives through the channel it is still used.
        let mut mock = ott_core::MockTelemetryProvider::new();
        tx.send(mock.sample()).expect("send");
        let snapshot = app.take_frame_snapshot();
        assert_ne!(snapshot, ott_core::SystemSnapshot::zeroed());
    }

    /// The demo repaint timer is armed from the configured poll interval.
    #[test]
    fn demo_repaint_interval_follows_config() {
        let config = ott_core::Config {
            poll_interval_ms: 250,
            ..ott_core::Config::default()
        };
        assert_eq!(poll_interval(&config), Duration::from_millis(250));

        // A 0ms interval would busy-loop; it must clamp to 1ms.
        let zero = ott_core::Config {
            poll_interval_ms: 0,
            ..ott_core::Config::default()
        };
        assert_eq!(poll_interval(&zero), Duration::from_millis(1));
    }

    /// T19: the memory cadence gate fires on the first call, then at most
    /// once per interval (injected elapsed-ms keeps it deterministic).
    #[test]
    fn update_cadence_fires_first_then_on_interval() {
        let mut cadence = UpdateCadence::new(Duration::from_millis(5_000));
        assert!(cadence.due(0), "the first call must fire immediately");
        assert!(!cadence.due(1_000), "inside the interval: no refresh");
        assert!(!cadence.due(4_999));
        assert!(cadence.due(5_000), "exactly at the interval: refresh");
        assert!(!cadence.due(5_001), "re-stamped by the 5s fire");
        assert!(cadence.due(10_000));
    }

    /// T19: the memory widget snapshot refreshes only on the calm 5s
    /// cadence — the CPU stream keeps advancing every frame while memory
    /// stays pinned to the first sample.
    #[test]
    fn memory_refreshes_only_on_the_calm_cadence() {
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let mut app = OverTheTopApp::assemble(provider, None, ott_core::Config::default());
        assert_eq!(
            app.memory_cadence.interval(),
            Duration::from_millis(5_000),
            "default config: calm 5s memory cadence"
        );

        // Frame 1: the cadence fires → memory seeds with sample 0.
        let first = app.take_frame_snapshot();
        let seeded = app
            .memory_snapshot()
            .cloned()
            .expect("first frame seeds memory");
        assert_eq!(seeded, first.memory);

        // Frames 2..=11 (microseconds apart, far inside 5s): the mock's
        // memory moves every frame, but the widget snapshot stays pinned.
        for _ in 0..10 {
            let snapshot = app.take_frame_snapshot();
            assert_ne!(snapshot.memory, seeded, "mock memory must evolve");
            assert_eq!(
                app.memory_snapshot(),
                Some(&seeded),
                "memory must not churn between cadence fires"
            );
        }
    }

    /// T19: the memory cadence interval comes from the config and clamps to
    /// ≥1ms like the poll interval.
    #[test]
    fn memory_poll_interval_follows_config_and_clamps() {
        let config = ott_core::Config {
            memory_poll_interval_ms: 7_500,
            ..ott_core::Config::default()
        };
        assert_eq!(memory_poll_interval(&config), Duration::from_millis(7_500));

        let zero = ott_core::Config {
            memory_poll_interval_ms: 0,
            ..ott_core::Config::default()
        };
        assert_eq!(memory_poll_interval(&zero), Duration::from_millis(1));
    }

    /// T20: non-live modes advance the frozen virtual animation clock by
    /// [`HEADLESS_TICK_MS`] per pushed sample, so headless snapshots stay
    /// byte-deterministic (the clock is a pure function of the push count).
    #[test]
    fn virtual_animation_clock_advances_per_push_outside_live_mode() {
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let mut app = OverTheTopApp::assemble(provider, None, ott_core::Config::default());
        assert_eq!(app.anim_clock_ms, 0);
        for _ in 0..5 {
            app.take_frame_snapshot();
        }
        assert_eq!(app.anim_clock_ms, 5 * HEADLESS_TICK_MS);
    }

    /// T20: a pushed sample starts the 5s fade + 250ms ease, so live mode
    /// reports "animating" right after an arrival (and gates repaints on it);
    /// a fresh app with no pushes animates nothing.
    #[test]
    fn live_mode_gates_repaints_on_active_animations() {
        let (mut app, tx) = live_app();
        let now = app.anim_now_ms();
        assert!(!app.cpu_anims.animating(now), "fresh app: nothing moves");
        let mut mock = ott_core::MockTelemetryProvider::new();
        tx.send(mock.sample()).expect("send");
        app.take_frame_snapshot();
        assert!(
            app.cpu_anims.animating(now),
            "a fresh sample must keep the dial animating (fade + ease windows)"
        );
    }
}
