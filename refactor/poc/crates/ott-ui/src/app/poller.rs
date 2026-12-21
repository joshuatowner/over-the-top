//! Background telemetry poller (T6/F2): samples the provider on its own
//! thread and records **timestamped** samples into shared bounded logs, so
//! history keeps advancing even when the UI paints zero frames (unfocused /
//! minimized / occluded / another desktop). The UI drains the logs in order
//! on each frame — a clean catch-up on wake, never a lost or burst-stalled
//! backlog.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use super::sample_log::{drain_shared, push_shared, SharedLog, Timed};
use super::ProviderHandle;

/// Bounded capacity of the shared network log — comfortably above the
/// dotflow column-ring cap (`floor(width/6)`, ~113 at 680px) so a frozen-UI
/// catch-up never drops columns the lane would have shown.
pub const NET_LOG_CAPACITY: usize = 256;

/// F7: shared latest-value slot for the grouped process list — the poller
/// thread stores each generation (the 3s `sample_processes` refresh, ~17ms,
/// never runs on the UI thread), the UI takes the whole `Vec` out on its
/// next frame: a move, never a deep clone.
pub type ProcessSlot = Arc<Mutex<Option<Vec<ott_core::ProcessGroup>>>>;

fn new_slot() -> ProcessSlot {
    Arc::new(Mutex::new(None))
}

/// Producer side: store one process generation, recovering from a poisoned
/// lock (plain data) so the newest list always lands.
fn store_slot(slot: &ProcessSlot, groups: Vec<ott_core::ProcessGroup>) {
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(groups);
}

/// Consumer side: take the newest generation without ever blocking (T6
/// never-block contract) — `None` while the poller has nothing new.
fn take_slot(slot: &ProcessSlot) -> Option<Vec<ott_core::ProcessGroup>> {
    match slot.try_lock() {
        Ok(mut guard) => guard.take(),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
        // Would-block: the poller stores this instant; the generation waits
        // in the slot for the next frame.
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// O3: the two config-driven poll cadences (bundled to stay under the
/// workspace `too_many_arguments` lint): the CPU telemetry interval and the
/// calmer network bandwidth interval (`network_bandwidth_interval_ms`).
pub struct PollCadences {
    /// CPU telemetry poll interval (config `poll_interval_ms`).
    pub cpu: Duration,
    /// Network throughput poll interval (config `network_bandwidth_interval_ms`).
    pub net: Duration,
}

/// Background telemetry poller: records CPU + network samples into shared
/// timestamped logs, hands process generations to the UI thread through the
/// shared slot, and requests repaints. Dropping it stops the thread.
pub struct TelemetryPoller {
    cpu_log: SharedLog<ott_core::SystemSnapshot>,
    net_log: SharedLog<ott_core::NetworkSnapshot>,
    proc_slot: ProcessSlot,
    /// Drop this to stop the thread.
    stop: Option<Sender<()>>,
}

impl TelemetryPoller {
    /// Spawn the polling thread: every `cadences.cpu` it samples CPU (and
    /// network on `cadences.net`'s calmer cadence — O3: config
    /// `network_bandwidth_interval_ms`), records timestamped samples into the
    /// shared logs, hands the process list to the UI thread through the slot,
    /// and requests a repaint. `egui::Context` is `Arc`-backed, safe to move
    /// into the thread.
    pub fn spawn(
        provider: ProviderHandle,
        cadences: PollCadences,
        ctx: egui::Context,
        cpu_log: SharedLog<ott_core::SystemSnapshot>,
        net_log: SharedLog<ott_core::NetworkSnapshot>,
    ) -> Self {
        let (stop_tx, stop_rx) = mpsc::channel();
        let PollCadences {
            cpu: interval,
            net: net_interval,
        } = cadences;
        // The thread keeps its own `Arc` clones; the struct keeps the originals.
        let cpu_log_thread = cpu_log.clone();
        let net_log_thread = net_log.clone();
        let proc_slot = new_slot();
        let proc_slot_thread = proc_slot.clone();

        std::thread::Builder::new()
            .name("ott-telemetry".into())
            .spawn(move || {
                let started = Instant::now();
                // Sample network on the first iteration, then every 2s.
                let mut next_net = started;
                loop {
                    let now = Instant::now();
                    let sample_net = now >= next_net;
                    // One lock per tick: snapshot + (due) network rate +
                    // process list (F7: the 3s refresh-all runs HERE, off the
                    // UI thread; the provider caches between fires, so cached
                    // ticks stay ~0.04ms).
                    let (snapshot, net, procs) = {
                        // Poison-safe: samples are plain data.
                        let mut p = provider.lock().unwrap_or_else(|e| e.into_inner());
                        let snapshot = p.sample();
                        let net = if sample_net { p.sample_network() } else { None };
                        let procs = p.sample_processes();
                        (snapshot, net, procs)
                    };
                    let at_ms = started.elapsed().as_millis() as u64;
                    // F2: record every sample, timestamped — the UI may paint
                    // zero frames, and the log preserves the elapsed history.
                    push_shared(
                        &cpu_log_thread,
                        Timed {
                            at_ms,
                            value: snapshot,
                        },
                    );
                    if sample_net {
                        if let Some(net) = net {
                            push_shared(&net_log_thread, Timed { at_ms, value: net });
                        }
                        next_net = now + net_interval;
                    }
                    store_slot(&proc_slot_thread, procs);
                    ctx.request_repaint();
                    // Sleep the poll interval, waking early if asked to stop.
                    if stop_rx.recv_timeout(interval).is_ok() {
                        break;
                    }
                }
            })
            .expect("spawn telemetry thread");

        Self {
            cpu_log,
            net_log,
            proc_slot,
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
        take_slot(&self.proc_slot)
    }

    /// F7 test seam: store one process generation the way the polling thread
    /// does, so tests verify the UI-thread swap without a live thread.
    pub fn store_processes(&self, groups: Vec<ott_core::ProcessGroup>) {
        store_slot(&self.proc_slot, groups);
    }
}

impl Drop for TelemetryPoller {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
