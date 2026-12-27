//! Background telemetry poller (T6/F2): samples the provider on its own
//! thread and records **timestamped** samples into shared bounded logs, so
//! history keeps advancing even when the UI paints zero frames (unfocused /
//! minimized / occluded / another desktop). The UI drains the logs in order
//! on each frame — a clean catch-up on wake, never a lost or burst-stalled
//! backlog.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::calm::{
    self, new_slot, store_latest, take_latest, CalmCadences, CalmDrained, CalmSampler, CalmSlots,
};
use super::sample_log::{drain_shared, push_shared, SharedLog, Timed};
use super::ProviderHandle;

/// Bounded capacity of the shared network log — comfortably above the
/// dotflow column-ring cap (`floor(width/6)`, ~113 at 680px) so a frozen-UI
/// catch-up never drops columns the lane would have shown.
pub const NET_LOG_CAPACITY: usize = 256;

/// F7: shared latest-value slot for the grouped process list — the poller
/// thread stores each generation (the 3s `sample_processes` refresh, ~17ms,
/// never runs on the UI thread), the UI takes the whole `Vec` out on its
/// next frame: a move, never a deep clone (P7: the [`calm::LatestSlot`]
/// pattern this lane pioneered, now shared with the calm instruments).
pub type ProcessSlot = calm::LatestSlot<Vec<ott_core::ProcessGroup>>;

/// N2 (R2)/T1/P7: the poll thread's next sleep — the **earlier** of the
/// three independent deadline remainders (CPU grid vs network grid vs the
/// P7 calm grid). The old loop slept the full CPU tick and only then
/// re-checked the net deadline, quantizing a configured `net` cadence up
/// to `ceil(net/cpu)·cpu` (2000ms → 2400ms on a 600ms tick, with up to
/// `cpu` of jitter).
pub(super) fn poll_sleep(
    cpu_due_in: Duration,
    net_due_in: Duration,
    calm_due_in: Duration,
) -> Duration {
    cpu_due_in.min(net_due_in).min(calm_due_in)
}

/// T1: one scheduling step of the poll loop — pure over injected instants
/// so tests prove the independent `next_cpu`/`next_net` grids without
/// sleeping. A due deadline is consumed and advanced by its own interval
/// from its **scheduled** time (a free-running grid: the ~17ms
/// `sample_processes` work never drifts it); the other stream is left
/// untouched — a wake for one never samples the other (the old shared loop
/// sampled CPU on every wake, double-sampling CPU around each net
/// deadline: the uneven "every other" jump). Returns
/// `(sample_cpu, sample_net, next_cpu, next_net)`.
pub(super) fn schedule_step(
    now: Instant,
    next_cpu: Instant,
    next_net: Instant,
    cpu_interval: Duration,
    net_interval: Duration,
) -> (bool, bool, Instant, Instant) {
    let sample_cpu = now >= next_cpu;
    let sample_net = now >= next_net;
    let next_cpu = if sample_cpu {
        advance_deadline(next_cpu, now, cpu_interval)
    } else {
        next_cpu
    };
    let next_net = if sample_net {
        advance_deadline(next_net, now, net_interval)
    } else {
        next_net
    };
    (sample_cpu, sample_net, next_cpu, next_net)
}

/// Advance a consumed deadline by one interval from its scheduled time; a
/// deadline more than a full interval behind (suspend, overshot work)
/// resyncs onto `now + interval` instead of burst-sampling stale catch-up
/// diffs.
pub(super) fn advance_deadline(deadline: Instant, now: Instant, interval: Duration) -> Instant {
    let next = deadline + interval;
    if next <= now {
        now + interval
    } else {
        next
    }
}

/// P7: one scheduling step of the calm grid — the same free-running
/// deadline discipline as the CPU/net grids: a due deadline is consumed and
/// advanced from its **scheduled** time, a late one resyncs onto
/// `now + interval` ([`advance_deadline`]). Returns
/// `(sample_calm, next_calm)`.
pub(super) fn calm_step(now: Instant, next_calm: Instant, interval: Duration) -> (bool, Instant) {
    let sample_calm = now >= next_calm;
    let next_calm = if sample_calm {
        advance_deadline(next_calm, now, interval)
    } else {
        next_calm
    };
    (sample_calm, next_calm)
}

/// O3/P7: the config-driven poll cadences (bundled to stay under the
/// workspace `too_many_arguments` lint): the CPU telemetry interval, the
/// calmer network bandwidth interval (`network_bandwidth_interval_ms`),
/// and the P7 calm-instrument cadences + boot-probe gates.
pub struct PollCadences {
    /// CPU telemetry poll interval (config `poll_interval_ms`).
    pub cpu: Duration,
    /// Network throughput poll interval (config `network_bandwidth_interval_ms`).
    pub net: Duration,
    /// P7: the calm instruments' cadences + gates (disks/GPU/battery
    /// sub-cadences, the 1 Hz calm tick, the boot-probe enable flags).
    pub calm: CalmCadences,
}

/// Background telemetry poller: records CPU + network samples into shared
/// timestamped logs, hands process generations to the UI thread through the
/// shared slot, samples the P7 calm instruments on its own calm grid
/// ([`CalmSampler`]) into the shared calm slots, and requests repaints.
/// Dropping it stops the thread.
pub struct TelemetryPoller {
    cpu_log: SharedLog<ott_core::SystemSnapshot>,
    net_log: SharedLog<ott_core::NetworkSnapshot>,
    proc_slot: ProcessSlot,
    /// P7: the calm-instrument delivery slots (this struct keeps the
    /// originals; the poller thread holds a clone).
    calm: CalmSlots,
    /// P7/PA10: the geo Ready-edge request flag — the UI sets it, the
    /// poller thread consumes it on its next calm tick (the resolver
    /// reload's drop-dir scan + MMDB open and the `/proc/net` walk never
    /// run on the UI thread).
    geo_request: Arc<AtomicBool>,
    /// Drop this to stop the thread.
    stop: Option<Sender<()>>,
}

impl TelemetryPoller {
    /// Spawn the polling thread: CPU rides its own `cadences.cpu` deadline
    /// grid, network its own `cadences.net` grid (O3: config
    /// `network_bandwidth_interval_ms`), and the P7 calm instruments its
    /// own `cadences.calm.tick` grid — a wake for one never samples the
    /// others. Due samples are recorded into the shared timestamped logs,
    /// the process list and the calm-instrument generations are handed to
    /// the UI thread through the slots, and a repaint is requested.
    /// `egui::Context` is `Arc`-backed, safe to move into the thread.
    pub fn spawn(
        provider: ProviderHandle,
        cadences: PollCadences,
        ctx: egui::Context,
        cpu_log: SharedLog<ott_core::SystemSnapshot>,
        net_log: SharedLog<ott_core::NetworkSnapshot>,
    ) -> Self {
        let (stop_tx, stop_rx) = mpsc::channel();
        // The thread keeps its own `Arc` clones; the struct keeps the
        // originals.
        let cpu_log_thread = cpu_log.clone();
        let net_log_thread = net_log.clone();
        let proc_slot = new_slot();
        let proc_slot_thread = proc_slot.clone();
        let calm_slots = CalmSlots::new();
        let calm_slots_thread = calm_slots.clone();
        let geo_request = Arc::new(AtomicBool::new(false));
        let geo_request_thread = geo_request.clone();
        std::thread::Builder::new()
            .name("ott-telemetry".into())
            .spawn(move || {
                run_poll_loop(
                    PollThread {
                        provider,
                        ctx,
                        cpu_log: cpu_log_thread,
                        net_log: net_log_thread,
                        proc_slot: proc_slot_thread,
                    },
                    calm_slots_thread,
                    geo_request_thread,
                    cadences,
                    stop_rx,
                )
            })
            .expect("spawn telemetry thread");

        Self {
            cpu_log,
            net_log,
            proc_slot,
            calm: calm_slots,
            geo_request,
            stop: Some(stop_tx),
        }
    }

    /// Test seam: a poller around pre-built logs with **no** thread, so tests
    /// inject samples and verify the in-order catch-up drain deterministically.
    pub fn detached(
        cpu_log: SharedLog<ott_core::SystemSnapshot>,
        net_log: SharedLog<ott_core::NetworkSnapshot>,
    ) -> Self {
        Self {
            cpu_log,
            net_log,
            proc_slot: new_slot(),
            calm: CalmSlots::new(),
            geo_request: Arc::new(AtomicBool::new(false)),
            stop: None,
        }
    }

    /// Drain every buffered CPU sample (oldest → newest) since the last call.
    pub fn drain_cpu(&self) -> Vec<Timed<ott_core::SystemSnapshot>> {
        drain_shared(&self.cpu_log)
    }

    /// Drain every buffered network sample (oldest → newest) since the last call.
    pub fn drain_net(&self) -> Vec<Timed<ott_core::NetworkSnapshot>> {
        drain_shared(&self.net_log)
    }

    /// F7: take the newest process generation the polling thread stored
    /// (never blocks; `None` while nothing new has landed).
    pub fn drain_processes(&self) -> Option<Vec<ott_core::ProcessGroup>> {
        take_latest(&self.proc_slot)
    }

    /// F7 test seam: store one process generation the way the polling thread
    /// does, so tests verify the UI-thread swap without a live thread.
    pub fn store_processes(&self, groups: Vec<ott_core::ProcessGroup>) {
        store_latest(&self.proc_slot, groups);
    }

    /// P7: drain every calm-instrument generation the polling thread stored
    /// since the last call (never blocks; each part `None` while that
    /// instrument has nothing new).
    pub(super) fn drain_calm(&self) -> CalmDrained {
        self.calm.drain()
    }

    /// P7/PA10: request a geo-resolver reload + socket resample on the
    /// poller thread's next calm tick — the live Ready-edge route (the
    /// reload's drop-dir scan + MMDB open and the `/proc/net` walk never
    /// run on the UI thread). A no-op on a detached poller (tests).
    pub fn request_geo_reload(&self) {
        self.geo_request.store(true, Ordering::Relaxed);
    }

    /// P7 test seam: the calm delivery slots, so tests store generations
    /// the way the polling thread does without a live thread.
    #[cfg(test)]
    pub(super) fn calm_slots(&self) -> &CalmSlots {
        &self.calm
    }
}

impl Drop for TelemetryPoller {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// P7: which grids fire on this wake — a wake for one never samples the
/// others (T1/P7).
struct Due {
    cpu: bool,
    net: bool,
    calm: bool,
}

/// P7: one due tick's published payloads (F2: every due sample is
/// timestamped; `None` = that grid did not fire).
struct DueSamples {
    snapshot: Option<ott_core::SystemSnapshot>,
    net: Option<ott_core::NetworkSnapshot>,
    procs: Option<Vec<ott_core::ProcessGroup>>,
}

/// P7: the poller thread's shared handles — the `Arc` clones the poller
/// struct keeps originals of (bundled to keep the helpers under the
/// `too_many_arguments` gate).
struct PollThread {
    provider: ProviderHandle,
    ctx: egui::Context,
    cpu_log: SharedLog<ott_core::SystemSnapshot>,
    net_log: SharedLog<ott_core::NetworkSnapshot>,
    proc_slot: ProcessSlot,
}

impl PollThread {
    /// P7: one due tick's samples under a single provider lock
    /// acquisition — CPU snapshot, network rate, process list (F7) and
    /// the (due) calm instruments + PA10 geo reload (P7: the `/proc`
    /// walks run HERE, off the UI thread). Poison-safe: samples are
    /// plain data.
    fn sample_due(&self, sampler: &mut CalmSampler, due: Due, now: Instant) -> DueSamples {
        let mut p = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = if due.cpu { Some(p.sample()) } else { None };
        let net = if due.net { p.sample_network() } else { None };
        let procs = if due.cpu {
            Some(p.sample_processes())
        } else {
            None
        };
        if due.calm {
            sampler.tick_provider(&mut **p, now);
        }
        DueSamples {
            snapshot,
            net,
            procs,
        }
    }

    /// F2/P7: publish one due tick's payloads — timestamped pushes into
    /// the shared logs (the UI may paint zero frames, and the log
    /// preserves the elapsed history), the process generation into its
    /// slot, and the repaint request.
    fn publish(&self, samples: DueSamples, at_ms: u64) {
        if let Some(snapshot) = samples.snapshot {
            push_shared(
                &self.cpu_log,
                Timed {
                    at_ms,
                    value: snapshot,
                },
            );
        }
        if let Some(net) = samples.net {
            push_shared(&self.net_log, Timed { at_ms, value: net });
        }
        if let Some(procs) = samples.procs {
            store_latest(&self.proc_slot, procs);
        }
        self.ctx.request_repaint();
    }
}

/// P7: the poller thread body — three independent deadline grids (CPU
/// `poll_interval_ms`, net `network_bandwidth_interval_ms`, calm
/// `cadences.calm.tick`; all fire on the first iteration), the due
/// samples under one lock acquisition, the timestamped publishes and the
/// sleep to the soonest (re)armed deadline. Split out of
/// [`TelemetryPoller::spawn`] per the line-budget convention.
fn run_poll_loop(
    thread: PollThread,
    calm_slots: CalmSlots,
    geo_request: Arc<AtomicBool>,
    cadences: PollCadences,
    stop_rx: Receiver<()>,
) {
    let started = Instant::now();
    let PollCadences {
        cpu: interval,
        net: net_interval,
        calm,
    } = cadences;
    let mut next_cpu = started;
    let mut next_net = started;
    let mut next_calm = started;
    let mut sampler = CalmSampler::new(started, calm, calm_slots, geo_request);
    loop {
        let now = Instant::now();
        let (sample_cpu, sample_net, next_cpu_due, next_net_due) =
            schedule_step(now, next_cpu, next_net, interval, net_interval);
        next_cpu = next_cpu_due;
        next_net = next_net_due;
        let (sample_calm, next_calm_due) = calm_step(now, next_calm, calm.tick);
        next_calm = next_calm_due;
        if sample_cpu || sample_net || sample_calm {
            // P7: the lock-free calm reads (host stats, `/proc/diskstats`)
            // ride the same wake but never hold the provider lock.
            if sample_calm {
                sampler.tick_standalone(now);
            }
            let samples = thread.sample_due(
                &mut sampler,
                Due {
                    cpu: sample_cpu,
                    net: sample_net,
                    calm: sample_calm,
                },
                now,
            );
            thread.publish(samples, started.elapsed().as_millis() as u64);
        }
        // N2 (R2)/T1/P7: sleep to the SOONER of the three (re)armed
        // deadlines, measured after the sample work so a ~17ms process
        // refresh never shortens the sleep; wake early if asked to stop.
        let now = Instant::now();
        let wake = poll_sleep(
            next_cpu.saturating_duration_since(now),
            next_net.saturating_duration_since(now),
            next_calm.saturating_duration_since(now),
        );
        if stop_rx.recv_timeout(wake).is_ok() {
            break;
        }
    }
}

#[cfg(test)]
#[path = "poller_tests.rs"]
mod poller_tests;
