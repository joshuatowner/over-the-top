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

/// N2 (R2)/T1: the poll thread's next sleep — the **earlier** of the two
/// independent deadline remainders (CPU grid vs network grid). The old loop
/// slept the full CPU tick and only then re-checked the net deadline,
/// quantizing a configured `net` cadence up to `ceil(net/cpu)·cpu` (2000ms
/// → 2400ms on a 600ms tick, with up to `cpu` of jitter).
fn poll_sleep(cpu_due_in: Duration, net_due_in: Duration) -> Duration {
    cpu_due_in.min(net_due_in)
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
fn schedule_step(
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
fn advance_deadline(deadline: Instant, now: Instant, interval: Duration) -> Instant {
    let next = deadline + interval;
    if next <= now {
        now + interval
    } else {
        next
    }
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
    /// Spawn the polling thread: CPU rides its own `cadences.cpu` deadline
    /// grid, network its own `cadences.net` grid (O3: config
    /// `network_bandwidth_interval_ms`) — a wake for one never samples the
    /// other. Due samples are recorded into the shared timestamped logs, the
    /// process list is handed to the UI thread through the slot, and a
    /// repaint is requested. `egui::Context` is `Arc`-backed, safe to move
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
                // T1: two independent deadline grids — CPU rides `next_cpu`
                // (`poll_interval_ms`), network its own `next_net`
                // (`network_bandwidth_interval_ms`); both fire on the first
                // iteration. A wake for one never samples the other.
                let mut next_cpu = started;
                let mut next_net = started;
                loop {
                    let now = Instant::now();
                    let (sample_cpu, sample_net, next_cpu_due, next_net_due) =
                        schedule_step(now, next_cpu, next_net, interval, net_interval);
                    next_cpu = next_cpu_due;
                    next_net = next_net_due;
                    if sample_cpu || sample_net {
                        // One lock per due tick: CPU snapshot + (due) network
                        // rate + process list (F7: the 3s refresh-all runs
                        // HERE, off the UI thread; the provider caches between
                        // fires, so cached ticks stay ~0.04ms).
                        let (snapshot, net, procs) = {
                            // Poison-safe: samples are plain data.
                            let mut p = provider.lock().unwrap_or_else(|e| e.into_inner());
                            let snapshot = if sample_cpu { Some(p.sample()) } else { None };
                            let net = if sample_net { p.sample_network() } else { None };
                            let procs = if sample_cpu {
                                Some(p.sample_processes())
                            } else {
                                None
                            };
                            (snapshot, net, procs)
                        };
                        let at_ms = started.elapsed().as_millis() as u64;
                        // F2: record every due sample, timestamped — the UI
                        // may paint zero frames, and the log preserves the
                        // elapsed history.
                        if let Some(snapshot) = snapshot {
                            push_shared(
                                &cpu_log_thread,
                                Timed {
                                    at_ms,
                                    value: snapshot,
                                },
                            );
                        }
                        if let Some(net) = net {
                            push_shared(&net_log_thread, Timed { at_ms, value: net });
                        }
                        if let Some(procs) = procs {
                            store_slot(&proc_slot_thread, procs);
                        }
                        ctx.request_repaint();
                    }
                    // N2 (R2)/T1: sleep to the SOONER of the two (re)armed
                    // deadlines, measured after the sample work so a ~17ms
                    // process refresh never shortens the sleep; wake early if
                    // asked to stop.
                    let now = Instant::now();
                    let wake = poll_sleep(
                        next_cpu.saturating_duration_since(now),
                        next_net.saturating_duration_since(now),
                    );
                    if stop_rx.recv_timeout(wake).is_ok() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SampleLog;

    /// Drive [`schedule_step`] at the loop's exact wake times for `horizon`,
    /// returning the (ms-since-start) instants CPU and network were due —
    /// the pure stand-in for the live thread, deterministic without sleeping.
    fn drive_grids(cpu: Duration, net: Duration, horizon: Duration) -> (Vec<u64>, Vec<u64>) {
        let t0 = Instant::now();
        let mut next_cpu = t0;
        let mut next_net = t0;
        let mut now = t0;
        let mut cpu_hits = Vec::new();
        let mut net_hits = Vec::new();
        while now.duration_since(t0) <= horizon {
            let (sample_cpu, sample_net, next_cpu_due, next_net_due) =
                schedule_step(now, next_cpu, next_net, cpu, net);
            next_cpu = next_cpu_due;
            next_net = next_net_due;
            if sample_cpu {
                cpu_hits.push(now.duration_since(t0).as_millis() as u64);
            }
            if sample_net {
                net_hits.push(now.duration_since(t0).as_millis() as u64);
            }
            now += poll_sleep(
                next_cpu.saturating_duration_since(now),
                next_net.saturating_duration_since(now),
            );
        }
        (cpu_hits, net_hits)
    }

    /// N2 (R2)/T1: the poll thread wakes at the **earlier** of the two
    /// independent deadline remainders — a net deadline sooner than the CPU
    /// tick wakes early (no tick quantization); a missed deadline saturates
    /// to wake-now / sample / re-arm.
    #[test]
    fn poll_sleep_wakes_at_the_earlier_deadline() {
        // CPU grid sooner: sleep the CPU remainder.
        assert_eq!(
            poll_sleep(Duration::from_millis(256), Duration::from_millis(1_400)),
            Duration::from_millis(256)
        );
        // Net deadline sooner: wake early — no tick quantization.
        assert_eq!(
            poll_sleep(Duration::from_millis(600), Duration::from_millis(200)),
            Duration::from_millis(200)
        );
        // Deadline missed (saturating): wake now, sample, re-arm.
        assert_eq!(
            poll_sleep(Duration::ZERO, Duration::from_millis(200)),
            Duration::ZERO
        );
    }

    /// T1: on the 256ms/2000ms pair both grids stay exact and a net wake
    /// that is not a CPU grid point never samples CPU (zero cross-jitter:
    /// 2000 % 256 = 208, so every net deadline but t=0 is CPU-free).
    #[test]
    fn cpu_256_net_2000_grids_stay_independent() {
        let (cpu_hits, net_hits) = drive_grids(
            Duration::from_millis(256),
            Duration::from_millis(2_000),
            Duration::from_secs(10),
        );
        assert!(
            cpu_hits.iter().all(|ms| ms % 256 == 0),
            "CPU off the 256ms grid: {cpu_hits:?}"
        );
        assert!(
            net_hits.iter().all(|ms| ms % 2_000 == 0),
            "net off the 2000ms grid: {net_hits:?}"
        );
        for ms in &net_hits {
            if ms % 256 != 0 {
                assert!(
                    !cpu_hits.contains(ms),
                    "CPU sampled on the net-only wake at {ms}ms"
                );
            }
        }
        // Exact counts over the 10s horizon: CPU k·256 ≤ 10000 → 40 ticks;
        // net k·2000 ≤ 10000 → 6 ticks.
        assert_eq!(cpu_hits.len(), 40, "cpu hits: {cpu_hits:?}");
        assert_eq!(net_hits.len(), 6, "net hits: {net_hits:?}");
    }

    /// T1: the same independence on the 600ms/2000ms pair — the O3
    /// quantization case. The CPU grid stays 600ms-exact; net wakes at
    /// 2000ms multiples (2000 % 600 = 200 — the old cross-jitter) never
    /// ride a CPU sample.
    #[test]
    fn cpu_600_net_2000_grids_stay_independent() {
        let (cpu_hits, net_hits) = drive_grids(
            Duration::from_millis(600),
            Duration::from_millis(2_000),
            Duration::from_secs(10),
        );
        assert!(
            cpu_hits.iter().all(|ms| ms % 600 == 0),
            "CPU off the 600ms grid: {cpu_hits:?}"
        );
        assert!(
            net_hits.iter().all(|ms| ms % 2_000 == 0),
            "net off the 2000ms grid: {net_hits:?}"
        );
        for ms in &net_hits {
            if ms % 600 != 0 {
                assert!(
                    !cpu_hits.contains(ms),
                    "CPU sampled on the net-only wake at {ms}ms"
                );
            }
        }
        // Exact counts: CPU k·600 ≤ 10000 → 17 ticks; net → 6 ticks.
        assert_eq!(cpu_hits.len(), 17, "cpu hits: {cpu_hits:?}");
        assert_eq!(net_hits.len(), 6, "net hits: {net_hits:?}");
    }

    /// T1: a consumed deadline advances from its **scheduled** time, so the
    /// ~17ms `sample_processes` work never drifts the grid; a deadline more
    /// than a full interval behind (suspend / overshot work) resyncs onto
    /// `now + interval` instead of burst-sampling stale catch-up diffs.
    #[test]
    fn deadline_advance_is_drift_free_and_resyncs_when_late() {
        let interval = Duration::from_millis(256);
        let t0 = Instant::now();
        // On time: 17ms of work leaves the grid untouched (next = t0 + 256).
        let scheduled = t0;
        let now = scheduled + Duration::from_millis(17);
        assert_eq!(
            advance_deadline(scheduled, now, interval),
            scheduled + interval
        );
        // A full interval+ behind: resync onto now + interval.
        let late = t0;
        let now = late + Duration::from_millis(5_000);
        assert_eq!(advance_deadline(late, now, interval), now + interval);
    }

    /// The loop feeds [`poll_sleep`] the remaining time to the (re)armed
    /// deadlines; the saturating subtraction never underflows on a missed
    /// deadline.
    #[test]
    fn net_deadline_subtraction_is_saturating() {
        let now = Instant::now();
        let future = now + Duration::from_millis(200);
        let due_in = future.saturating_duration_since(now);
        assert!(
            due_in > Duration::from_millis(150) && due_in <= Duration::from_millis(200),
            "got {due_in:?}"
        );
        // A "now" past the deadline saturates to zero instead of underflowing.
        let later = now + Duration::from_millis(500);
        assert_eq!(future.saturating_duration_since(later), Duration::ZERO);
    }

    /// N2 (R2) end-to-end: a spawned poller thread wakes at the network's own
    /// deadline. With a 600ms CPU tick + 800ms net cadence the old quantized
    /// grid was `ceil(800/600)·600 = 1200ms` (3 samples in 2.6s); the fixed
    /// wake lands ≥4 samples on the 800ms grid, each gap near the deadline.
    #[test]
    fn poller_thread_wakes_net_at_its_own_deadline() {
        let cpu_log: SharedLog<ott_core::SystemSnapshot> = Arc::new(Mutex::new(SampleLog::new(
            ott_core::DEFAULT_HISTORY_SAMPLES,
        )));
        let net_log: SharedLog<ott_core::NetworkSnapshot> =
            Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
        let provider: ProviderHandle =
            Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
        let poller = TelemetryPoller::spawn(
            provider,
            PollCadences {
                cpu: Duration::from_millis(600),
                net: Duration::from_millis(800),
            },
            egui::Context::default(),
            cpu_log,
            net_log,
        );
        std::thread::sleep(Duration::from_millis(2_600));
        let samples = poller.drain_net();
        drop(poller);
        assert!(
            samples.len() >= 4,
            "expected the 800ms grid (≥4 samples in 2.6s), got {}",
            samples.len()
        );
        for pair in samples.windows(2) {
            let gap = pair[1].at_ms.saturating_sub(pair[0].at_ms);
            assert!(
                (550..=1_100).contains(&gap),
                "net gap {gap}ms off the 800ms deadline grid"
            );
        }
    }
}
