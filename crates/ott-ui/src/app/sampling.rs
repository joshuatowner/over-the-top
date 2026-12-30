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
/// determinism contract. P7: the calm lane stamps its diskstats deliveries
/// with it too (the rate-window anchor travels with the counters).
pub(super) fn unix_now_s() -> u64 {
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
        // NC5: poll the dynamic home locator (the cached answer; the probe
        // thread started once in live mode).
        self.poll_home_ip();
        self.refresh_memory_if_due(&snapshot);
        // DD5: direct mode reads `/proc/diskstats` here; live mode's
        // counters ride the poller's calm slot (P7 — zero `/proc` on the
        // UI thread; the Group B host rows arrive the same way).
        self.sample_disk_io();
        // AL4: one engine tick per frame (after the probes tick, so the
        // ping badge is fresh) — the bar + drawer read the engine's live
        // state. SA4/P7: the host readings were committed by the calm
        // drain inside `drain_live_snapshot`, before this tick.
        self.tick_alerts(&snapshot);
        snapshot
    }

    /// DD5: feed the 60 s I/O ring at ~1 Hz — the DD2 ring's design
    /// cadence (the r2's `T−60S > NOW` window). Direct mode reads
    /// `/proc/diskstats` here (no provider lock — the tracker is
    /// app-owned state); live mode (P7) receives the counters through the
    /// calm slot instead — the poller thread does the read — and applies
    /// them with the sample-time stamp in
    /// [`refresh_calm_instruments_live`](Self::refresh_calm_instruments_live).
    /// Either way the deep-dive opens onto a warm window instead of a cold
    /// `NO DATA` band. Devices that leave the table are dropped (unplug
    /// hygiene — a reappearing device simply re-baselines).
    fn sample_disk_io(&mut self) {
        if self.poller.is_some() {
            // P7: the live counters ride the calm slot, not this thread.
            return;
        }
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

    /// P7: the calm-cadence instruments (T29 disks 5s + Z/D, T34 GPU 4s,
    /// BA5 battery 30s, GN6 socket table 1s, SA4 host bundle 1 Hz, DD5
    /// diskstats 1 Hz) — all sampled on the poller thread's calm grid and
    /// delivered through the latest-value slots. The UI frame only drains
    /// the slots (takes, never blocks — the T6 contract): zero `/proc`
    /// reads and zero provider-mutex waits on the UI thread. A generation
    /// stored this instant waits in its slot for the next frame.
    fn refresh_calm_instruments_live(&mut self) {
        let Some(poller) = self.poller.as_ref() else {
            return;
        };
        let drained = poller.drain_calm();
        // T29: the partition table + the SA4 Z/D counts (the provider's
        // cached process-walk read) land together on the calm 5s cadence.
        if let Some(disks) = drained.disks {
            self.disk_partitions = disks.partitions;
            self.proc_status = disks.proc_status;
        }
        // T34: the GPU sample — the inner `None` still clears the strip,
        // exactly like the old UI-thread assignment.
        if let Some(gpu) = drained.gpu {
            self.gpu_snapshot = gpu;
        }
        // BA5: a battery sample commits into the BA2 ring (the poller only
        // stores `Some` samples — the commit-on-`Some` semantics).
        if let Some(sample) = drained.battery {
            self.commit_battery_sample(sample);
        }
        // GN6: the socket table at the E15 §2.5 cadence.
        if let Some(table) = drained.socket {
            self.commit_socket_table(table);
        }
        // SA4/P7: the immutable host-readings bundle (the tracker ticks on
        // the poller thread now — the Group B rows read these fields).
        if let Some(readings) = drained.host {
            self.host_readings = readings;
        }
        // DD5: the diskstats counters with their SAMPLE-time stamp — the
        // 60s rate ring's windows anchor exactly as they did when the UI
        // thread did the reading.
        if let Some(io) = drained.diskio {
            for counters in &io.counters {
                self.disk_io.observe(counters, io.ts_s);
            }
            self.disk_io
                .retain(|name| io.counters.iter().any(|c| c.name == *name));
        }
    }

    /// GN6: commit one fresh socket-table sample into the shared surface
    /// state — the churn tracker diffs consecutive samples (the `60s churn`
    /// note), the geo hits map to the r2 geo labels (T6b: city/coords ride
    /// along), and the user-owned state (filters, lens mode, globe view,
    /// identity) survives the swap.
    /// `pub(super)`: the PA10 geo hot-reload re-samples through it.
    pub(super) fn commit_socket_table(&mut self, table: ott_core::SocketTable) {
        let diff = self.socket_churn.observe(&table.rows);
        let labels = widgets::global_network::geo_labels(&table.hits);
        self.global_net
            .refresh_sample(table.rows, table.geo, labels);
        self.global_net
            .set_churn(diff.added.len(), diff.closed.len());
    }

    /// NC5: push the home locator's cached answer into the shared surface
    /// state (non-blocking; the settled answer is cached in memory, so the
    /// ipify GET runs at most once per run). `None` (pending/unresolved —
    /// offline, no DB, country-only DB) keeps the design-default home; the
    /// write is idempotent, so a re-poll never churns the lenses.
    fn poll_home_ip(&mut self) {
        if let Some(home) = self.home_ip.cached() {
            self.global_net.set_home(Some(home));
        }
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
                let labels = widgets::global_network::geo_labels(&table.hits);
                self.global_net
                    .refresh_sample(table.rows, table.geo, labels);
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

    /// The memory snapshot the widget renders for this frame (T19). Test
    /// seam. NC5: moved here from `mod.rs` (the line-budget split — the WF2
    /// precedent; the snapshot/history lane lives in this file).
    pub fn memory_snapshot(&self) -> Option<&ott_core::MemorySnapshot> {
        self.memory_snapshot.as_ref()
    }

    /// Samples buffered in the CPU history ring. Test seam: SPEC §6.2
    /// snapshot tests step the app until the ring holds the full
    /// `history_samples`-sample pre-seed run (O3 default: 100). NC5: moved
    /// here from `mod.rs` with the same line-budget split.
    pub fn cpu_history_len(&self) -> usize {
        self.cpu_history.sample_count()
    }
}
