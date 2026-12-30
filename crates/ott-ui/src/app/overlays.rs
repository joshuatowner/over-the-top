//! S3/S4/T35/DD5 overlay state & dispatch for [`OverTheTopApp`] — the
//! detail shells and process-detail modal that stack above the dashboard
//! panels. P0.0 line-budget split: the overlay/modal state fields
//! (previously flat on the app struct) live here as [`Overlays`], and the
//! overlay dispatch helpers moved over from `panels.rs` (which keeps the
//! dashboard panel dispatch).

use eframe::egui;

use super::OverTheTopApp;
use crate::widgets;

/// DD5: the last good Disk Deep-Dive frame — the inventory disk + the
/// SMART snapshot + the usage join sampled while the shell is open, kept
/// so a busy provider lock (live poller) never blanks the shell.
pub(super) struct DiskFrame {
    /// The physical disk the shell describes (DD1 inventory row).
    pub(super) disk: ott_core::PhysicalDisk,
    /// Its SMART snapshot (DD3; `Unavailable` degrades per-field).
    pub(super) smart: ott_core::SmartSnapshot,
    /// Its partition mount/usage join rows (E09 §6).
    pub(super) usage: Vec<ott_core::PartitionUsage>,
}

/// FU6: the open File Usage shell's owned state — the widget frame state
/// plus the live scan job handle. The shell close drops both together;
/// [`ott_core::ScanJob`]'s `Drop` cancels the walker thread (RAII,
/// E12 §5.4), so closing the modal can never leak a scanner worker.
pub(super) struct FileUsageOverlay {
    /// The widget frame state (arena + drill + mode + scan phase).
    pub(super) state: widgets::file_usage::FileUsageState,
    /// The running scan (drained per frame; `None` once the terminal
    /// event landed — or never started for a pre-seeded preview frame).
    pub(super) job: Option<ott_core::ScanJob>,
}

/// The overlay slot above the dashboard: the two detail shells (mutually
/// exclusive), the DD5 disk deep-dive shell, the FU6 File Usage shell
/// (stacks above the deep-dive sheet it was launched from) and the
/// topmost process-detail modal.
pub(super) struct Overlays {
    /// T35: open process-detail modal (group + PID selection + kill feedback);
    /// `None` when closed.
    pub(super) process_detail: Option<widgets::process_detail::ProcessDetailState>,
    /// S3: System Info detail shell open/closed (`i` toggles, `Esc`/✕ close).
    pub(super) sysinfo_open: bool,
    /// S3: last one-shot [`ott_core::SystemInfoSnapshot`] sampled while the
    /// shell is open (never-block `try_lock` on the provider mutex).
    pub(super) sysinfo_snapshot: Option<ott_core::SystemInfoSnapshot>,
    /// The title bar's hostname title: the host identity's hostname, sampled
    /// once through the never-block `try_lock` (`None` = not sampled yet;
    /// `Some("")` = the identity carries no hostname — the widget falls back
    /// to the brand wordmark).
    pub(super) host_hostname: Option<String>,
    /// S4: Settings detail shell open/closed (`,` toggles, `Esc`/✕ close).
    pub(super) settings_open: bool,
    /// S4: the editable Settings form (draft config, validation, save
    /// feedback); mutually exclusive with the System Info shell.
    pub(super) settings: widgets::settings::SettingsState,
    /// DD5: the open Disk Deep-Dive shell's disk name (`None` when closed;
    /// a blob/row click on the dashboard opens it, `Esc`/✕ closes).
    pub(super) disk_detail: Option<String>,
    /// DF4: the partition a dm-crypt/LUKS/LVM click pre-selects in the
    /// deep-dive surface — queued by `open_disk_detail`, consumed by the
    /// shell's first paint (`None` for normal disks).
    pub(super) disk_preselect: Option<String>,
    /// DD5: last good deep-dive frame for the open shell (re-sampled per
    /// frame under the never-block contract; `None` before the first
    /// successful sample).
    pub(super) disk_frame: Option<DiskFrame>,
    /// FU6: the open File Usage shell (launched from the Disk Deep-Dive
    /// `ANALYZE USAGE` trigger, E14 T1); `None` when closed. While open
    /// it stacks above the deep-dive sheet, which yields its draw slot.
    pub(super) file_usage: Option<FileUsageOverlay>,
    /// GN6: the Global Network pop-out shell open/closed — the embedded
    /// dashboard lens's sharp trigger opens it, `Esc`/✕ closes back to the
    /// preview; the shell renders the **same** [`GlobalNetworkState`]
    /// (`app.global_net`) the embedded lens paints from.
    pub(super) global_net_open: bool,
}

impl Overlays {
    /// S4: fresh form over defaults; the platform config path + any startup
    /// diagnostic are attached by the app constructors.
    pub(super) fn new() -> Self {
        Self {
            process_detail: None,
            sysinfo_open: false,
            sysinfo_snapshot: None,
            host_hostname: None,
            settings_open: false,
            settings: widgets::settings::SettingsState::new(
                ott_core::Config::default_config_path(),
                None,
            ),
            disk_detail: None,
            disk_preselect: None,
            disk_frame: None,
            file_usage: None,
            global_net_open: false,
        }
    }
}

impl OverTheTopApp {
    /// DD5/DF4: resolve a clicked partition label to the disk the Deep-Dive
    /// opens + the partition to pre-select (never-block `try_lock` — a busy
    /// provider means the click opens nothing this frame, T6 contract).
    /// DF3: a volume-name miss falls through to the macOS mount-table
    /// resolver; DF4: a `dm-*`/`mapper/*` encrypted or LVM row falls
    /// through to its backing physical disk.
    pub(super) fn resolve_disk_target(&mut self, label: &str) -> Option<(String, Option<String>)> {
        let mut provider = self.provider.try_lock().ok()?;
        let disks = provider.sample_disk_inventory();
        if let Some(disk) = super::panels::parent_disk_for(label, &disks) {
            return Some((disk, None));
        }
        if let Some(disk) = ott_core::disk_deep::volume_owner(label, &disks) {
            return Some((disk, None));
        }
        ott_core::disk_deep::dm_backing(label, &disks)
            .map(|backing| (backing.disk, backing.partition))
    }

    /// DD5: open the Disk Deep-Dive shell for a clicked partition label —
    /// resolved onto the parent physical disk; the key-toggled shells
    /// yield to the click. DF4: a dm-crypt/LUKS/LVM click also queues its
    /// backing partition for pre-selection (consumed by the shell's first
    /// paint); a label no path resolves opens nothing.
    pub(super) fn open_disk_detail(&mut self, label: &str) {
        if let Some((disk, partition)) = self.resolve_disk_target(label) {
            self.overlays.disk_detail = Some(disk);
            self.overlays.disk_preselect = partition;
            self.overlays.sysinfo_open = false;
            self.overlays.settings_open = false;
        }
    }

    /// GN6: open the Global Network pop-out shell from the embedded lens's
    /// trigger — the key-toggled shells yield to the click (slot contract);
    /// the shell renders the same shared [`widgets::global_network::GlobalNetworkState`]
    /// the embedded preview paints from.
    pub(super) fn open_global_net(&mut self) {
        self.overlays.global_net_open = true;
        self.overlays.sysinfo_open = false;
        self.overlays.settings_open = false;
    }
}

impl OverTheTopApp {
    /// S3: the System Info detail shell — `i` toggles it open/closed (never
    /// while the T35 process-detail modal owns the overlay slot, keeping the
    /// two detail surfaces mutually exclusive); the snapshot is re-sampled
    /// per frame through the never-block `try_lock` while open, and the
    /// shared [`widgets::detail_shell`] paints it per
    /// `config.detail_window_mode` (modal / full-viewport HUD).
    pub(super) fn paint_sysinfo_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        // FU6: the File Usage shell owns the screen while open — the
        // key-toggled shells stay shut (T35-style slot contract). GN6: the
        // Global Network pop-out owns the slot the same way.
        if ui.input(|i| i.key_pressed(egui::Key::I))
            && self.overlays.process_detail.is_none()
            && self.overlays.file_usage.is_none()
            && !self.overlays.global_net_open
        {
            self.overlays.sysinfo_open = !self.overlays.sysinfo_open;
            // S4: the two detail shells are mutually exclusive.
            if self.overlays.sysinfo_open {
                self.overlays.settings_open = false;
            }
        }
        if !self.overlays.sysinfo_open {
            return;
        }
        if self.overlays.process_detail.is_some() || self.overlays.file_usage.is_some() {
            self.overlays.sysinfo_open = false;
            return;
        }
        // One-shot identity snapshot; a busy provider lock (live poller)
        // keeps the last sample instead of blocking the UI thread.
        if let Ok(mut provider) = self.provider.try_lock() {
            self.overlays.sysinfo_snapshot = Some(provider.system_info());
        }
        let snapshot = self
            .overlays
            .sysinfo_snapshot
            .clone()
            .unwrap_or_else(ott_core::SystemInfoSnapshot::unavailable);
        let meta = "";
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            // SI-4: the window title steps off the first section header's
            // name (no `SYSTEM` over `SYSTEM` stutter); SI-3: the shell meta
            // drops the uptime read — the identity band and the SYSTEM
            // ledger row already carry it.
            title: "SYSTEM INFO",
            meta,
            // B6: content-fitted modal height (ledger columns + pinned
            // footer + shell chrome); the shell clamps it to screen − 100
            // and the ledger body scrolls beneath the pinned footer whenever
            // that clamp starves it. The full-viewport mode ignores it.
            panel_size: egui::Vec2::new(960.0, widgets::sysinfo::needed_panel_height(&snapshot)),
            id: "sysinfo",
        };
        let snap = snapshot;
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            widgets::sysinfo::render_sysinfo(ui, rect, &snap)
        });
        if close {
            self.overlays.sysinfo_open = false;
        }
    }

    /// S4: the Settings detail shell — `,` toggles it open/closed (ignored
    /// while the T35 process-detail modal owns the overlay slot, and
    /// mutually exclusive with the System Info shell); the shared
    /// [`widgets::detail_shell`] paints it per `config.detail_window_mode`.
    /// A successful SAVE publishes [`widgets::settings::SettingsState::applied`],
    /// applied live here for the display mode; cadences, probe targets and the
    /// sample ring flag restart-needed in the status line (the poller/probes
    /// are spawned once at startup). GPU strip visibility is probe-driven,
    /// never a settings toggle.
    pub(super) fn paint_settings_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        // FU6: the File Usage shell owns the screen while open (slot
        // contract — see [`paint_sysinfo_shell`]); GN6: the Global Network
        // pop-out owns the slot the same way.
        if ui.input(|i| i.key_pressed(egui::Key::Comma))
            && self.overlays.process_detail.is_none()
            && self.overlays.file_usage.is_none()
            && !self.overlays.global_net_open
        {
            self.overlays.settings_open = !self.overlays.settings_open;
            if self.overlays.settings_open {
                self.overlays.sysinfo_open = false;
            }
        }
        if !self.overlays.settings_open {
            return;
        }
        // DF10: Esc closes the open interface dropdown first — the shell stays put.
        if widgets::settings::popup_esc_priority(&mut self.overlays.settings, ui) {
            return;
        }
        if self.overlays.process_detail.is_some() || self.overlays.file_usage.is_some() {
            self.overlays.settings_open = false;
            return;
        }
        self.overlays.sysinfo_open = false;
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            title: "SETTINGS",
            meta: "",
            // QW8b/M2: content-fitted panel (shared const keeps the snapshot
            // test's click coordinates in lockstep with the paint).
            panel_size: egui::Vec2::from(widgets::settings::MODAL_PANEL),
            id: "settings",
        };
        // AL5: the rule editor needs the live rule views (an owned snapshot
        // — the engine borrow ends here) and reports its actions back
        // through `action` for the app to apply below. PA10: the geo row
        // reads the install view and reports its trigger through
        // `geo_action`.
        let views = self.alert_engine.rules_view();
        let geo_view = self.geoip_view();
        let state = &mut self.overlays.settings;
        let mut action: Option<widgets::settings::RuleAction> = None;
        let mut geo_action = None;
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            widgets::settings::render_settings_shell(
                ui,
                rect,
                state,
                &views,
                &mut action,
                &geo_view,
                &mut geo_action,
            );
        });
        if let Some(action) = action {
            self.apply_rule_action(action);
        }
        if let Some(widgets::geo_install::GeoAction::Download) = geo_action {
            self.request_geoip_download();
        }
        if let Some(applied) = self.overlays.settings.applied.take() {
            // Live apply: the display mode only — GPU strip visibility is
            // probe-driven (v1 `gpuPresent()`), not a settings toggle;
            // cadences, probe targets and the sample ring flag
            // restart-needed in the status line (the poller/probes are
            // spawned once at startup).
            self.config.detail_window_mode = applied.detail_window_mode;
        }
        if close {
            self.overlays.settings_open = false;
        }
    }

    /// DD5: the Disk Deep-Dive detail shell — a blob/row click on the
    /// dashboard opens it for the parent physical disk (`panels.rs`
    /// resolves the label); `Esc`/✕ closes. While open, the inventory +
    /// SMART + usage join re-sample per frame under the never-block
    /// `try_lock` contract (a busy provider keeps the last good frame),
    /// and the I/O band reads the app-owned 1 Hz [`ott_core::DiskIoTracker`]
    /// ring. Auto-closes when the disk leaves the inventory (unplug).
    pub(super) fn paint_disk_detail_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(name) = self.overlays.disk_detail.clone() else {
            return;
        };
        // T35: the process-detail modal owns the overlay slot.
        if self.overlays.process_detail.is_some() {
            return;
        }
        // FU6: the File Usage shell (launched from this sheet's `ANALYZE
        // USAGE` trigger) owns the screen while open — this shell keeps
        // its frame state frozen and yields the draw slot, resuming when
        // the child closes (Esc/✕).
        if self.overlays.file_usage.is_some() {
            return;
        }
        // Never-block re-sample while open: the guard drops before the
        // shell paints, so the frame write is a plain `&mut self` call.
        if let Ok(mut provider) = self.provider.try_lock() {
            match provider
                .sample_disk_inventory()
                .into_iter()
                .find(|d| d.name == name)
            {
                Some(disk) => {
                    let smart = provider.smart_snapshot(&disk.name).unwrap_or_else(|| {
                        ott_core::SmartSnapshot::unavailable(
                            &disk.name,
                            ott_core::SmartUnavailableReason::NoClient,
                        )
                    });
                    let usage = provider.sample_partition_usage();
                    self.overlays.disk_frame = Some(DiskFrame { disk, smart, usage });
                }
                // The disk left the inventory (unplug/teardown): close
                // cleanly instead of rendering a stale frame.
                None => {
                    self.overlays.disk_detail = None;
                    self.overlays.disk_frame = None;
                    return;
                }
            }
        }
        let Some(frame) = self.overlays.disk_frame.as_ref() else {
            // Provider busy on the very first frame: the shell simply
            // does not paint yet (never a blank flash).
            return;
        };
        // The 60 s window: the tracker ring, oldest → newest.
        let io: Vec<ott_core::DiskIoSample> = self
            .disk_io
            .history(&name)
            .map(|ring| ring.iter().copied().collect())
            .unwrap_or_default();
        let view = widgets::disk_detail::DiskDetailView {
            disk: &frame.disk,
            smart: &frame.smart,
            usage: &frame.usage,
            io: &io,
        };
        let title = widgets::disk_detail::shell_title(&name);
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            title: &title,
            meta: "",
            panel_size: egui::Vec2::new(1120.0, 720.0),
            id: "disk",
        };
        // DF4: a dm-crypt/LUKS/LVM click pre-selects its backing
        // partition — pin it into the surface's persisted UI state before
        // the first paint (one-shot: `take` clears the queue; a pin the
        // disk no longer claims degrades to the default selection).
        if let Some(part) = self.overlays.disk_preselect.take() {
            let mut state = widgets::disk_detail::load_ui_state(ui.ctx());
            state.selected_partition = Some(part);
            widgets::disk_detail::store_ui_state(ui.ctx(), &state);
        }
        // FU6: the sheet's `ANALYZE USAGE` trigger hands back the clicked
        // mount point (E14 T1); the closure captures it for the dispatch
        // below.
        let mut analyzed: Option<String> = None;
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            analyzed = widgets::disk_detail::render(ui, rect, &view);
        });
        if close {
            self.overlays.disk_detail = None;
            self.overlays.disk_frame = None;
        } else if let Some(mount) = analyzed {
            // The deep-dive sheet stays open underneath; the File Usage
            // shell stacks above it from the next paint pass.
            self.open_file_usage(&mount);
        }
    }

    /// GN6/UN4: the Global Network pop-out — now the tabbed hub
    /// (`[GLOBAL │ PORTS │ DIAG │ WI-FI]` + the persistent summary band;
    /// the `WI-FI` tab auto-hides without a confirmed 802.11 radio). The
    /// embedded dashboard lens's sharp trigger opens it, `Esc`/✕ closes
    /// back to the preview. It renders the **same** shared
    /// [`widgets::global_network::GlobalNetworkState`] the embedded lens
    /// paints from (rows, filters, lens mode, hub tab, identity — never
    /// copies; the 1 Hz sampler keeps feeding it while the shell is open)
    /// through the shared [`widgets::detail_shell`] at the r2 1280×760
    /// geometry per `config.detail_window_mode`. The topmost T35 modal
    /// owns the overlay slot (this shell yields).
    pub(super) fn paint_global_net_shell(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        if !self.overlays.global_net_open {
            return;
        }
        // T35: the process-detail modal owns the overlay slot.
        if self.overlays.process_detail.is_some() {
            self.overlays.global_net_open = false;
            return;
        }
        // QW4a: the shell's right meta slot stays empty — the widget paints
        // its own meta line beside the title and the annunciator chips in
        // the actions slot; a shell-side copy duplicated the run straight
        // into the chips / `ESC` cluster.
        let spec = widgets::detail_shell::ShellSpec {
            mode: self.config.detail_window_mode,
            title: widgets::global_network::TITLE,
            meta: "",
            panel_size: egui::Vec2::new(1280.0, 760.0),
            id: "global_net",
        };
        // PA10: the install view drives the GEO-OFFLINE empty state; the
        // clicked action starts the downloader (the app owns the thread).
        let geo = self.geoip_view();
        // UN4: the hub's inputs — the 802.11 radio sweep (the WI-FI tab's
        // auto-hide; the same per-painted-frame host-sample pattern as the
        // sysinfo/disk shells). NC6: the LINK / PING / LIS summary band is
        // retired — no band readings to assemble.
        let radio = ott_core::net_wifi::detect();
        // WF2: tick the Wi-Fi lane while the shell is open (the tab's only
        // consumer) and hand the hub the owned frame.
        self.wifi_run
            .tick(self.started.elapsed().as_millis() as u64);
        let wifi_data = self.wifi_run.view();
        let rows = self.global_net.rows();
        // UN5: the PORTS lens over the same rows (iface join in ott-core —
        // zero new collectors); DIAG drains + spawns its bounded sweep.
        let socket_rows: Vec<ott_core::SocketRow> = rows.iter().map(|r| r.row.clone()).collect();
        let ports = ott_core::net_ports::build_live_ports_view(&socket_rows);
        self.diag_run.drain();
        let diag_tab = self.global_net.hub_tab() == widgets::global_network::hub::HubTab::Diag;
        if diag_tab {
            self.diag_run.data.route_v4 = ott_core::net_diag::live_default_route_v4();
            self.diag_run.data.route_v6 = ott_core::net_diag::live_default_route_v6();
        }
        let want_run = self.diag_run.data.run_requested
            || (diag_tab && self.poller.is_some() && !self.diag_run.has_run());
        self.diag_run.data.run_requested = false;
        if want_run {
            let target = self.config.ping_target.clone();
            self.diag_run.spawn(ui.ctx(), &target);
        }
        let state = &mut self.global_net;
        let mut action = None;
        let mut hub_spec = widgets::global_network::hub::HubSpec {
            geo: &geo,
            radio: &radio,
            ports: &ports,
            diag: &mut self.diag_run.data,
            wifi: &wifi_data,
        };
        let close = widgets::detail_shell::show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
            action = widgets::global_network::hub::render_hub(ui, rect, state, &mut hub_spec);
        });
        if let Some(widgets::geo_install::GeoAction::Download) = action {
            self.request_geoip_download();
        }
        if close {
            self.overlays.global_net_open = false;
        }
    }

    /// T35: paints the open process-detail modal on top of everything and
    /// restores/drops the state. Auto-closes when the group leaves the
    /// process list (the mock table never does).
    pub(super) fn paint_process_detail_modal(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(mut detail) = self.overlays.process_detail.take() else {
            return;
        };
        let Some(group) = self
            .process_groups
            .iter()
            .find(|g| g.name == detail.group_name)
        else {
            return;
        };
        let close = widgets::process_detail::paint(ui, screen, &mut detail, group);
        if !close {
            self.overlays.process_detail = Some(detail);
        }
    }
}
