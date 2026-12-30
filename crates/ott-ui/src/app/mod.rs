//! Top-level `eframe::App` for the Over-the-Top dashboard: live mode polls
//! telemetry on a background thread (repaint-on-demand, history rings advance
//! **only** on new snapshots); `--demo` samples a mock provider on a timed
//! repaint; headless tests keep explicit deterministic stepping.

mod alerts;
mod alerts_drawer;
/// SA4 split: the Group B metric-snapshot rows (host stats + Z/D + inodes).
mod alerts_metrics;
/// SA4 split: the pill-grammar free helpers (subject/readout formatting).
mod alerts_pills;
mod alerts_rows;
mod cadence;
/// P7: the calm-instrument lane — the poller thread's calm grid + the
/// latest-value delivery slots (zero `/proc` on the UI thread).
mod calm;
/// UN5: the DIAG probe-run driver (bounded real-probe sweep off the UI
/// thread; drained per frame while the hub's DIAG tab renders).
mod diag;
mod file_usage;
/// PA10: the GeoIP one-click download wiring (downloader handle + the
/// Ready-edge resolver hot-reload).
mod geo_install;
/// SA4 line-budget split: the config-derived cadence interval helpers.
mod intervals;
mod overlays;
mod panels;
mod poller;
mod probes;
mod sample_log;
mod sampling;
mod scale;
/// WF2: the Wi-Fi lane's sampler state (provider + last sweep + the 60-sample
/// signal ring) feeding the hub's `WI-FI` tab while the shell is open.
mod wifi;

pub use cadence::UpdateCadence;
pub use calm::CalmCadences;
pub use poller::{PollCadences, TelemetryPoller, NET_LOG_CAPACITY};
pub use sample_log::{SampleLog, SharedLog, Timed};

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::{layout, theme, widgets};
use intervals::{
    gpu_poll_interval, memory_poll_interval, network_bandwidth_interval, poll_interval,
};

/// Shared, thread-safe handle to a telemetry source.
pub type ProviderHandle = Arc<Mutex<Box<dyn ott_core::TelemetryProvider>>>;

/// The Over-the-Top dashboard application.
pub struct OverTheTopApp {
    /// Loaded user config (`Config::load_default()` at startup); drives the
    /// poller and per-widget cadence intervals.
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
    /// advanced by [`HEADLESS_TICK_MS`](crate::anim::HEADLESS_TICK_MS) per
    /// pushed sample (see `sampling.rs`) so headless snapshots stay
    /// byte-deterministic.
    anim_clock_ms: u64,
    /// T19: the memory block-matrix refreshes on its own calm cadence
    /// (`config.memory_poll_interval_ms`, default 5s), not every telemetry
    /// poll.
    memory_cadence: UpdateCadence,
    /// The memory snapshot last handed to the widget (refreshed only when
    /// [`memory_cadence`](Self::memory_cadence) fires).
    memory_snapshot: Option<ott_core::MemorySnapshot>,
    /// P2: RAM/swap cell-grid meshes, cached per `(grid rect, filled, ppp)`;
    /// unchanged frames between telemetry ticks submit the cached mesh.
    /// Also carries the T19 fill-order permutation the rebuilds feed from.
    memory_cell_meshes: widgets::memory::CellMeshCache,
    /// T25: grouped read-only process list for the processes widget
    /// (providers cache internally at the 3s cadence).
    process_groups: Vec<ott_core::ProcessGroup>,
    /// T25: processes-list sort attribute (v1 default: CPU descending).
    process_sort: ott_core::ProcessSort,
    /// S3/S4/T35: detail-shell + process-modal overlay state (grouped by the
    /// P0.0 line-budget split; dispatch lives in `overlays.rs`).
    overlays: overlays::Overlays,
    /// T27: network dotflow state (per-lane interpolators + column ring).
    network: widgets::network::NetworkState,
    /// T29: partition list for the disk widget (providers filter + sort;
    /// live mode refreshed by the P7 calm lane on its 5s sub-cadence).
    disk_partitions: Vec<ott_core::PartitionInfo>,
    /// T33: Voronoi blob chart cache (the T30–T32 pipeline reruns only when
    /// the partition table changes).
    disk_blobs: widgets::disk_blobs::DiskBlobsState,
    /// T33: hover shared between the blob chart and the T29 partition list
    /// (v1 `hoveredDiskId`), reset every frame. DF1: keyed by the unique
    /// `(label, mount_point)` pair — duplicate names never light together.
    disk_hovered: Option<(String, String)>,
    /// DD5: per-device I/O counters → 60-sample rate rings (the deep-dive
    /// 60 s R/W sparkline window), app-owned state fed at ~1 Hz.
    disk_io: ott_core::DiskIoTracker,
    /// DD5: the platform's I/O counter source feeding
    /// [`disk_io`](Self::disk_io) (CG5: `/proc/diskstats` on Linux,
    /// the `IOBlockStorageDriver` registry on macOS, the
    /// disk-performance IOCTL on Windows — zero shell, zero new
    /// crates; E09 §3.1(b)).
    disk_io_provider: ott_core::SystemDiskIo,
    /// DD5: I/O sampling cadence (the DD2 ring's design cadence: 1 s).
    disk_io_cadence: UpdateCadence,
    /// P7/SA4: the latest immutable host-metrics readings bundle (iowait
    /// %, load/core, PSI, net err/drop rate). The poller thread owns the
    /// [`HostStats`](ott_core::HostStats) tracker (its `/proc` reads never
    /// run on the UI thread) and delivers bundles through the calm slots;
    /// direct mode stays dormant (every reading `None`).
    host_readings: ott_core::HostReadings,
    /// SA4: the last zombie (Z) / D-state counts from the provider's
    /// cached process walk (`None` before the first walk or off-Linux).
    proc_status: Option<ott_core::ProcStatusCounts>,
    /// T28: hexagon status-badge state (ping/web probe outcomes).
    net_status: widgets::net_status::NetStatusState,
    /// T28: probe source feeding the badges (mock in direct, thread in live).
    probes: probes::ProbeSource,
    /// UN5: the DIAG lane's probe-run state — the accumulating readings
    /// the hub's DIAG tab renders + the in-flight bounded sweep's channel
    /// (auto-spawned on first DIAG-tab open in live mode; `RUN` re-spawns).
    diag_run: diag::DiagRun,
    /// T34: latest GPU/VRAM sample for the strip widget (refreshed on the
    /// calm 4s cadence; `None` renders v1's pre-first-update gray strip).
    gpu_snapshot: Option<ott_core::GpuSnapshot>,
    /// T34: GPU sampling cadence (v1 `gpu.timing.updateInterval`: 4s).
    gpu_cadence: UpdateCadence,
    /// T34: GPU strip visibility = the provider boot probe (v1 `gpuPresent()`)
    /// **only** — no config toggle; present shows `Panel::Gpu`, absent
    /// collapses it cleanly so neighbours reclaim the cells.
    gpu_enabled: bool,
    /// BA5: latest aggregated battery sample (E06 §4: `None` = desktop
    /// auto-hide — the widget collapses with a 0px reserved gap).
    battery_snapshot: Option<ott_core::BatterySnapshot>,
    /// BA5: self-recorded 2h battery history (the BA2 ring feeding the
    /// smoothed rate/ETA and the horizon sparkline).
    battery_history: ott_core::BatteryHistory,
    /// BA5: battery-band visibility = the E06 §4 provider boot probe
    /// (`battery_available()`) — no config toggle.
    battery_enabled: bool,
    /// BA5: battery sampling cadence (E06 §4: ~30s presence re-scan).
    battery_cadence: UpdateCadence,
    /// GN6: the shared Global Network surface state — the embedded dashboard
    /// lens and the pop-out shell render **one** state (rows, filters, lens
    /// mode, identity), never copies.
    global_net: widgets::global_network::GlobalNetworkState,
    /// NC5: the one-shot dynamic home locator (public IP → bundled DB-IP
    /// city); live mode starts it once, `poll_home_ip` pushes the cached
    /// answer into `global_net` (headless/`--demo` never start it — the
    /// design-default home rides).
    home_ip: ott_core::geoip::HomeLocator,
    /// GN6: socket-table sampling cadence (E15 §2.5: the 1 Hz poll tick the
    /// ledger meta already advertises).
    global_net_cadence: UpdateCadence,
    /// GN6: churn diff stream over consecutive samples (the `60s churn`
    /// toolbar note; the first feed has no previous window to diff).
    socket_churn: ott_core::SocketChurnTracker,
    /// GN6: the embedded lens gate — the socket table is a fundamental OS
    /// surface (per-field degrade when empty, E15 §3.4), so this stays true
    /// and the [`panel_min_size`](crate::layout::panel_min_size) floor plus
    /// the slot fit checks are the only hide mechanisms.
    global_net_enabled: bool,
    /// WF2: the Wi-Fi lane's sampler state (provider + last sweep + the
    /// 60-sample signal ring) — ticked only while the Global Network shell
    /// is open (the `WI-FI` tab's only consumer).
    wifi_run: wifi::WifiRun,
    /// PA10: the GeoIP one-click download state (downloader + the last
    /// polled status + the Ready-edge reload guard).
    geoip: geo_install::GeoIpInstall,
    /// AL4: the alerts engine (bundled defaults merged with the user
    /// `alerts.toml` overlay) — ticked once per frame from
    /// [`tick_alerts`](alerts::OverTheTopApp) with the frame's telemetry.
    alert_engine: ott_core::alerts::AlertEngine,
    /// AL4: the last built [`MetricSnapshot`](ott_core::alerts::MetricSnapshot)
    /// — the dormancy derivation reads it against the rule views.
    last_metric_snapshot: Option<ott_core::alerts::MetricSnapshot>,
    /// AL4: the notification sink (NoopNotifier by default; the
    /// rate-limited desktop D-Bus notifier under `desktop-notify`).
    notifier: Box<dyn ott_core::alerts::AlertNotifier>,
    /// AL5: the alerts drawer open/closed — the bar's count chip toggles
    /// it; it self-heals shut when a shell opens or the bar turns off.
    alerts_drawer_open: bool,
    /// AL5: acknowledged firing instances ((rule, scope) keys) — the drawer's
    /// quiet `ACKD` treatment; pruned each frame against `active_alerts()`.
    acked_alerts: std::collections::HashSet<(String, Option<String>)>,
    /// T9: snoozed firing instances ((rule, scope) → expiry) — the drawer's
    /// `SNOOZE` control; snoozed instances leave the chip count, then re-join.
    snoozed_alerts: std::collections::HashMap<(String, Option<String>), std::time::SystemTime>,
    /// AL5: the drawer's quick-rules note slot — transient action feedback
    /// (test/reload results) painted over the static merge footnote.
    drawer_rule_note: Option<String>,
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
        // S4: keep the startup diagnostic so Settings can surface a
        // malformed config.toml in its banner instead of silently
        // falling back to defaults.
        let (config, file_error) = ott_core::Config::load_default_with_diagnostics();
        let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
            ott_core::SysinfoProvider::with_config(&config),
        )));
        let mut app = Self::with_provider_config(cc, provider, config);
        app.overlays.settings.file_error = file_error;
        app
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
        // the provider lock (v1 `gpuPresent()` semantics) — the strip is
        // auto-on when a GPU is present, no config toggle. P7: the battery
        // probe rides along — the poller's calm grid gates its instruments
        // with the same two flags.
        let gpu_enabled = panels::provider_gpu_available(&provider);
        let battery_enabled = panels::provider_battery_available(&provider);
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
                calm: calm::CalmCadences::production(&config, gpu_enabled, battery_enabled),
            },
            ctx.clone(),
            cpu_log,
            net_log,
        );
        let probes = probes::ProbeSource::spawn_live(ctx, &config);
        let mut app = Self::assemble(provider, Some(poller), config, probes);
        // T1: restore the boot-probed flags (`assemble`'s try_lock re-probe can read false).
        app.restore_boot_probes(gpu_enabled, battery_enabled);
        app.home_ip.start(); // NC5: the one-shot home probe (live mode only).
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

    /// Direct-mode construction with an explicit config (O3: probe
    /// cadences/targets and the history-ring size follow this config). GPU
    /// visibility follows the provider boot probe — no config toggle.
    pub fn with_direct_provider_config(
        cc: &eframe::CreationContext<'_>,
        provider: ProviderHandle,
        config: ott_core::Config,
    ) -> Self {
        theme::install(cc);
        let probes = probes::ProbeSource::direct(&config);
        Self::assemble(provider, None, config, probes)
    }

    /// Construct the app for `--demo` mode: synchronous mock sampling with a
    /// timed repaint so the dashboard animates at the configured poll rate.
    pub fn with_demo_provider(cc: &eframe::CreationContext<'_>, provider: ProviderHandle) -> Self {
        theme::install(cc);
        let (config, file_error) = ott_core::Config::load_default_with_diagnostics();
        let probes = probes::ProbeSource::direct(&config);
        let mut app = Self::assemble(provider, None, config.clone(), probes);
        app.overlays.settings.file_error = file_error;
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
        // Bind before `config` moves into the struct below.
        let history_samples = config.history_samples;
        // AL4: the Settings draft is built over defaults; seed the live bar
        // gate so a later SAVE cannot clobber the persisted toggle.
        let mut overlays = overlays::Overlays::new();
        overlays.settings.draft.alerts_bar_enabled = config.alerts_bar_enabled;
        Self {
            // O3: badge fades are tied to the configured probe cadences.
            net_status: widgets::net_status::NetStatusState::with_intervals(
                config.ping_interval_ms,
                config.web_interval_ms,
            ),
            probes,
            diag_run: diag::DiagRun::new(),
            memory_cadence: UpdateCadence::new(memory_poll_interval(&config)),
            memory_snapshot: None,
            memory_cell_meshes: widgets::memory::CellMeshCache::default(),
            process_groups: Vec::new(),
            process_sort: ott_core::ProcessSort::default(),
            // S4: fresh form over defaults; the platform config path + any
            // startup diagnostic are attached by the constructors above.
            // AL4: the bar gate is seeded from the live config above.
            overlays,
            network: widgets::network::NetworkState::new(network_bandwidth_interval(&config)),
            disk_partitions: Vec::new(),
            disk_blobs: widgets::disk_blobs::DiskBlobsState::default(),
            disk_hovered: None,
            // DD5: the 60 s I/O ring feeds at the ring's design cadence.
            disk_io: ott_core::DiskIoTracker::new(),
            disk_io_provider: ott_core::SystemDiskIo,
            disk_io_cadence: UpdateCadence::new(Duration::from_secs(1)),
            // P7/SA4: the host readings start dormant (every reading
            // `None` until the poller's first bundle lands).
            host_readings: ott_core::HostReadings::default(),
            proc_status: None,
            gpu_snapshot: None,
            gpu_cadence: UpdateCadence::new(gpu_poll_interval(&config)),
            // T34: GPU visibility follows the runtime provider probe only
            // (v1 `gpuPresent()`) — auto-on when present, collapsed when
            // absent. Never blocks: a busy provider reads as unavailable
            // (the live constructor restores its boot-probed flags after).
            gpu_enabled: panels::provider_gpu_available(&provider),
            // BA5/E06 §4: the battery band follows the provider probe only —
            // a desktop reads `false` and reserves exactly 0px.
            battery_snapshot: None,
            battery_history: ott_core::BatteryHistory::new(),
            battery_enabled: panels::provider_battery_available(&provider),
            battery_cadence: UpdateCadence::new(Duration::from_secs(30)),
            // GN6/E15: the shared surface state starts as the honest zero
            // table (GEO-OFFLINE, zero rows); the first cadence tick swaps in
            // the provider's sample. The gate stays true — the min-size floor
            // and the slot fit checks are the only hide mechanisms.
            global_net: widgets::global_network::GlobalNetworkState::build(
                &ott_core::surface_host(),
                &ott_core::surface_user(),
                Vec::new(),
                ott_core::GeoStatus::Missing,
                Vec::new(),
            ),
            global_net_cadence: UpdateCadence::new(Duration::from_secs(1)),
            socket_churn: ott_core::SocketChurnTracker::new(),
            global_net_enabled: true,
            // NC5: pending until the live constructor starts the probe.
            home_ip: ott_core::geoip::HomeLocator::new(),
            wifi_run: wifi::WifiRun::new(),
            // PA10: the one-click GeoIP downloader (poll per frame in
            // `take_frame_snapshot`; the Ready edge hot-reloads the resolver).
            geoip: geo_install::GeoIpInstall::new(),
            // AL4: the alerts engine + sink — the engine merges the bundled
            // defaults with the user `alerts.toml` overlay (degraded, never
            // fatal); the sink stays silent unless `desktop-notify` is on.
            alert_engine: Self::build_alert_engine(),
            last_metric_snapshot: None,
            notifier: Self::build_notifier(),
            alerts_drawer_open: false,
            acked_alerts: std::collections::HashSet::new(),
            snoozed_alerts: std::collections::HashMap::new(),
            drawer_rule_note: None,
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

    // T19/SPEC §6.2 test seams (`memory_snapshot` / `cpu_history_len`) moved
    // to `sampling.rs` — the NC5 line-budget split (the WF2 precedent).
}

impl eframe::App for OverTheTopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // `--demo` mode: re-arm a timed repaint so the mock data animates.
        if let Some(interval) = self.demo_repaint {
            ui.ctx().request_repaint_after(interval);
        }
        // W3: windowed runs keep var_c's sweet spot on huge raw-pixel
        // displays; headless direct mode stays deterministic at ppp 1.0.
        self.apply_windowed_zoom(ui);
        // Pure charcoal background covering the whole viewport (the v1
        // dot-lattice was removed upstream; the lattice layout math in
        // `layout::` is unchanged).
        let screen_rect = ui.max_rect();
        widgets::dot_grid::paint(ui, screen_rect);

        // W3: the active var_c layout (loop `port-var-c-and-netbar`). GN6:
        // the embedded lens gate stays true — the min-size floor + slot fits
        // are the only hide mechanisms. AL4: the bar gate reserves the
        // TopBarReservation band (exactly 0px when off).
        let options = self.layout_options();
        let rects = layout::active_panels(screen_rect.size(), options);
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
        self.paint_panels(ui, &rects, &snapshot, now_ms);

        // T9: the unified title bar (or the OFF-state reopen chip) — firing
        // alerts live strictly inside the chip/drawer; the drawer paints after.
        self.paint_title_bar(ui);
        self.paint_alerts_drawer(ui, &rects);

        // S3: System Info detail shell (`i` toggles) under the T35 modal.
        self.paint_sysinfo_shell(ui, screen_rect);

        // S4: Settings detail shell (`,` toggles) under the T35 modal.
        self.paint_settings_shell(ui, screen_rect);

        // DD5: Disk Deep-Dive shell (blob/row click opens it) under the
        // T35 modal.
        self.paint_disk_detail_shell(ui, screen_rect);

        // FU6: File Usage shell (Disk Deep-Dive `ANALYZE USAGE` trigger)
        // above the deep-dive sheet, under the T35 modal.
        self.paint_file_usage_shell(ui, screen_rect);

        // GN6: the Global Network pop-out shell (the embedded lens's sharp
        // trigger opens it; Esc/✕ closes back to the preview) under the T35
        // modal.
        self.paint_global_net_shell(ui, screen_rect);

        // T35: process-detail modal — topmost overlay.
        self.paint_process_detail_modal(ui, screen_rect);
    }
}

#[cfg(test)]
mod alerts_drawer_tests;
#[cfg(test)]
mod alerts_tests;
#[cfg(test)]
mod battery_tests;
#[cfg(test)]
mod calm_tests;
#[cfg(test)]
mod diag_tests;
#[cfg(test)]
mod f7_tests;
#[cfg(test)]
mod file_usage_tests;
#[cfg(test)]
mod geo_install_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trigger_tests;
