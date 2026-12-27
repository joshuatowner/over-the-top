//! Per-frame telemetry sampling & history pipeline for [`OverTheTopApp`].
//! P0.0 line-budget split: `take_frame_snapshot` and its history/animation
//! helpers moved out of `mod.rs` unchanged — live mode drains the background
//! poller's timestamped logs (F2 catch-up, history advances at the *sample*
//! rate); direct mode (`--demo`, headless tests) samples synchronously.
//! BA5: the calm-cadence instruments (disk / GPU / battery) live in
//! `refresh_calm_instruments_live` + `sample_direct_snapshot` so the frame
//! dispatcher stays a pure two-branch pipeline.

use super::{OverTheTopApp, TelemetryPoller};
use crate::{anim::HEADLESS_TICK_MS, widgets};
use ott_core::DiskIoProvider;

/// BA5: unix seconds for the BA2 history ring — the horizon's 2h window is
/// real-time. The battery never enters the byte-pinned snapshot suite (the
/// default mock stays battery-free), so the wall clock stays out of the
/// determinism contract.
fn unix_now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl OverTheTopApp {
    /// Pull the snapshot for the frame being drawn, advancing the rolling
    /// histories **only when a genuinely new snapshot arrives** — never on
    /// plain repaints. Live mode drains the background poller's timestamped
    /// logs (F2 catch-up) and never blocks on the provider mutex (T6
    /// never-block contract); direct mode (tests, `--demo`) samples
    /// synchronously.
    pub(super) fn take_frame_snapshot(&mut self) -> ott_core::SystemSnapshot {
        let snapshot = if self.poller.is_some() {
            self.drain_live_snapshot()
        } else {
            self.sample_direct_snapshot()
        };
        let now = self.anim_now_ms();
        self.probes.tick(&mut self.net_status, now);
        // PA10: poll the GeoIP downloader; the Ready edge hot-reloads the
        // geo resolver + re-samples the socket table (zero restart).
        self.poll_geoip_download();
        self.refresh_memory_if_due(&snapshot);
        self.sample_disk_io();
        // SA4: the cheap host metrics feed before the engine tick — the
        // Group B rows read this frame's window.
        self.sample_host_stats();
        // AL4: one engine tick per frame (after the probes tick, so the
        // ping badge is fresh) — the bar + drawer read the engine's live
        // state.
        self.tick_alerts(&snapshot);
        snapshot
    }

    /// SA4: feed the cheap global host metrics (iowait %, load/core, PSI,
    /// net err/drop rate) at ~1 Hz — the same app-owned procfs discipline
    /// as [`sample_disk_io`] (world-readable reads on the UI thread, no
    /// provider lock). Live mode only: headless/`--demo` runs keep the
    /// bundle dormant so the byte-pinned snapshot suite stays
    /// deterministic (every Group B row reads `Unavailable` there).
    fn sample_host_stats(&mut self) {
        if self.poller.is_none() {
            return;
        }
        if !self
            .host_stats_cadence
            .due(self.started.elapsed().as_millis() as u64)
        {
            return;
        }
        self.host_stats.tick(std::time::Instant::now());
    }

    /// DD5: feed the 60 s I/O ring at ~1 Hz — the DD2 ring's design
    /// cadence (the r2's `T−60S > NOW` window). A plain `/proc/diskstats`
    /// read on the UI thread, no provider lock (the tracker is app-owned
    /// state, not provider state), so the deep-dive opens onto a warm
    /// window instead of a cold `NO DATA` band. Devices that leave the
    /// table are dropped (unplug hygiene — a reappearing device simply
    /// re-baselines).
    fn sample_disk_io(&mut self) {
        if !self
            .disk_io_cadence
            .due(self.started.elapsed().as_millis() as u64)
        {
            return;
        }
        let ts_s = unix_now_s();
        let counters = self.disk_io_provider.sample_counters();
        for counters in &counters {
            self.disk_io.observe(counters, ts_s);
        }
        self.disk_io
            .retain(|name| counters.iter().any(|c| c.name == *name));
    }

    /// Live mode: drain every timestamped sample the poller recorded since
    /// the previous frame — history advances at the *sample* rate, not the
    /// frame rate. A throttled/frozen UI (unfocused, minimized, another
    /// desktop) catches up in order on wake: nothing is lost and the bounded
    /// logs guarantee no unbounded catch-up burst.
    fn drain_live_snapshot(&mut self) -> ott_core::SystemSnapshot {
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
        // N2: v1 `interval/3` — walked columns advance between raw samples.
        self.network.tick(self.anim_now_ms());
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
        self.refresh_calm_instruments_live();
        snapshot
    }

    /// T29/T34/BA5: the calm-cadence instruments (disk 5s, GPU 4s, battery
    /// 30s) under the live never-block `try_lock` contract — a busy provider
    /// reads as "not due this frame", never as a UI stall.
    fn refresh_calm_instruments_live(&mut self) {
        // T29: partitions on the same calm cadence + never-block contract.
        if self
            .disk_cadence
            .due(self.started.elapsed().as_millis() as u64)
        {
            if let Ok(mut provider) = self.provider.try_lock() {
                self.disk_partitions = provider.sample_disks();
                // SA4: the Z/D counts ride the same calm cadence — a
                // plain cache read of the provider's last process walk
                // (no walk, no I/O; never blocks).
                self.proc_status = provider.sample_proc_status();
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
        // BA5: battery at the calm E06 §4 cadence; the guard drops before
        // the commit so the ring write stays a plain `&mut self` call.
        if self.battery_enabled
            && self
                .battery_cadence
                .due(self.started.elapsed().as_millis() as u64)
        {
            let sample = match self.provider.try_lock() {
                Ok(mut provider) => provider.sample_battery(),
                Err(_) => None,
            };
            if let Some(sample) = sample {
                self.commit_battery_sample(sample);
            }
        }
        // GN6: the socket table at the E15 §2.5 cadence — same never-block
        // contract; the guard drops before the commit (plain `&mut self`).
        if self.global_net_enabled
            && self
                .global_net_cadence
                .due(self.started.elapsed().as_millis() as u64)
        {
            let table = match self.provider.try_lock() {
                Ok(mut provider) => Some(provider.sample_socket_table()),
                Err(_) => None,
            };
            if let Some(table) = table {
                self.commit_socket_table(table);
            }
        }
    }

    /// GN6: commit one fresh socket-table sample into the shared surface
    /// state — the churn tracker diffs consecutive samples (the `60s churn`
    /// note), the geo hits map to the r2 CC labels, and the user-owned state
    /// (filters, lens mode, globe view, identity) survives the swap.
    /// `pub(super)`: the PA10 geo hot-reload re-samples through it.
    pub(super) fn commit_socket_table(&mut self, table: ott_core::SocketTable) {
        let diff = self.socket_churn.observe(&table.rows);
        let cc = widgets::global_network::cc_labels(&table.hits);
        self.global_net.refresh_sample(table.rows, table.geo, cc);
        self.global_net
            .set_churn(diff.added.len(), diff.closed.len());
    }

    /// BA5: commit one fresh battery sample into the BA2 ring + the visible
    /// snapshot (the horizon's 2h window and the smoothed readouts feed off
    /// the ring).
    fn commit_battery_sample(&mut self, snapshot: ott_core::BatterySnapshot) {
        self.battery_history
            .push(ott_core::BatteryHistorySample::from_snapshot(
                &snapshot,
                unix_now_s(),
            ));
        self.battery_snapshot = Some(snapshot);
    }

    /// Direct mode: synchronous sample; each frame is a new snapshot.
    fn sample_direct_snapshot(&mut self) -> ott_core::SystemSnapshot {
        // Poison-safe: telemetry snapshots are plain data.
        let snapshot = {
            let mut provider = self.provider.lock().unwrap_or_else(|e| e.into_inner());
            let snapshot = provider.sample();
            self.process_groups = provider.sample_processes();
            // SA4: the Z/D counts from the walk that just ran (a plain
            // cache read; `None` on providers without the walk).
            self.proc_status = provider.sample_proc_status();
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
            // BA5: battery at the calm E06 §4 cadence (disjoint-field writes
            // keep the provider guard borrow legal).
            if self.battery_enabled
                && self
                    .battery_cadence
                    .due(self.started.elapsed().as_millis() as u64)
            {
                if let Some(b) = provider.sample_battery() {
                    self.battery_history
                        .push(ott_core::BatteryHistorySample::from_snapshot(
                            &b,
                            unix_now_s(),
                        ));
                    self.battery_snapshot = Some(b);
                }
            }
            // GN6: the socket table at the E15 §2.5 cadence (disjoint-field
            // writes keep the provider guard borrow legal).
            if self.global_net_enabled
                && self
                    .global_net_cadence
                    .due(self.started.elapsed().as_millis() as u64)
            {
                let table = provider.sample_socket_table();
                let diff = self.socket_churn.observe(&table.rows);
                let cc = widgets::global_network::cc_labels(&table.hits);
                self.global_net.refresh_sample(table.rows, table.geo, cc);
                self.global_net
                    .set_churn(diff.added.len(), diff.closed.len());
            }
            snapshot
        };
        self.push_history(&snapshot);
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
    pub(super) fn anim_now_ms(&self) -> u64 {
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
}

impl OverTheTopApp {
    /// BA5: deterministic battery seam for the v3 preview harness and layout
    /// tests — installs a snapshot + pre-filled history and forces the band
    /// visible (real runs probe the provider instead). WF2: moved here from
    /// `mod.rs` to keep that file under the 500-line gate.
    pub fn seed_battery_preview(
        &mut self,
        snapshot: ott_core::BatterySnapshot,
        history: ott_core::BatteryHistory,
    ) {
        self.battery_enabled = true;
        self.battery_snapshot = Some(snapshot);
        self.battery_history = history;
    }
}
