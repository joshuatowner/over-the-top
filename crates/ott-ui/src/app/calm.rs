//! P7: the calm-instrument lane. The periodic `/proc` readers that used
//! to run on the UI thread under the never-block `try_lock` contract —
//! the disks 5s / proc-status / GPU 4s / battery 30s / socket-table 1s
//! calm instruments, the 1 Hz `/proc/diskstats` counters and the 1 Hz
//! host-stats bundle — now ride the background poller thread's calm grid
//! ([`CalmSampler`]) and deliver immutable snapshots to the UI thread
//! through latest-value slots ([`CalmSlots`]): zero synchronous `/proc`
//! reads on the UI thread during `update()` (the live frame path only
//! drains the slots — [`OverTheTopApp::apply_calm_deliveries`]).
//!
//! The delivery shape is the F7 process-slot pattern generalized: the
//! poller thread stores each generation, the UI takes the whole value
//! out on its next frame (a move, never a deep clone; never blocks).
//! Direct/`--demo` mode keeps its synchronous UI-thread sampling
//! untouched — the byte-pinned snapshot suite never sees this lane.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ott_core::DiskIoProvider as _;

use super::sampling::unix_now_s;
use super::UpdateCadence;

/// P7: the calm grid tick — 1 Hz, the fastest calm cadence (the socket
/// table / diskstats / host-stats feeds ride it; the direct-mode
/// cadences use the same values).
pub(super) const CALM_TICK: Duration = Duration::from_secs(1);
/// BA5/P7: the battery presence re-scan cadence (E06 §4: ~30s) — the
/// same value the direct-mode `battery_cadence` uses.
pub(super) const BATTERY_INTERVAL: Duration = Duration::from_secs(30);

/// F7/P7: a latest-value delivery slot — the background thread stores
/// each generation, the UI thread takes the whole value out on its next
/// frame: a move, never a deep clone (the F7 process-slot pattern,
/// generalized to the calm instruments).
pub type LatestSlot<T> = Arc<Mutex<Option<T>>>;

/// A fresh empty slot.
pub(super) fn new_slot<T>() -> LatestSlot<T> {
    Arc::new(Mutex::new(None))
}

/// Producer side: store one generation, recovering from a poisoned lock
/// (plain data) so the newest value always lands.
pub(super) fn store_latest<T>(slot: &LatestSlot<T>, value: T) {
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(value);
}

/// Consumer side: take the newest generation without ever blocking (T6
/// never-block contract) — `None` while the producer has nothing new.
pub(super) fn take_latest<T>(slot: &LatestSlot<T>) -> Option<T> {
    match slot.try_lock() {
        Ok(mut guard) => guard.take(),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
        // Would-block: the producer stores this instant; the generation
        // waits in the slot for the next frame.
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// O3/P7: the calm instruments' cadences + boot-probe gates (bundled to
/// stay under the workspace `too_many_arguments` lint, the same discipline
/// as [`super::poller::PollCadences`], whose `calm` field carries it).
/// Every interval mirrors the direct-mode cadence it replaces, so the two
/// modes refresh at the same rates.
#[derive(Debug, Clone, Copy)]
pub struct CalmCadences {
    /// The calm grid tick (1 Hz — [`CALM_TICK`]).
    pub tick: Duration,
    /// T29: the disk-partition + proc-status cadence (calm 5s).
    pub disks: Duration,
    /// T34: the GPU cadence (config `gpu_poll_interval_ms`, v1 4s).
    pub gpu: Duration,
    /// BA5: the battery cadence (E06 §4 calm 30s).
    pub battery: Duration,
    /// T34: the GPU sampling gate (boot probe — v1 `gpuPresent()`).
    pub gpu_enabled: bool,
    /// BA5: the battery sampling gate (boot probe — E06 §4).
    pub battery_enabled: bool,
}

impl CalmCadences {
    /// P7: the production cadences — the direct-mode gates each calm
    /// instrument replaces (T29 5s partitions, T34 the config GPU
    /// interval, BA5 30s battery) + the two boot-probe flags.
    pub fn production(config: &ott_core::Config, gpu_enabled: bool, battery_enabled: bool) -> Self {
        Self {
            tick: CALM_TICK,
            disks: Duration::from_millis(crate::widgets::disk::POLL_INTERVAL_MS),
            gpu: super::intervals::gpu_poll_interval(config),
            battery: BATTERY_INTERVAL,
            gpu_enabled,
            battery_enabled,
        }
    }
}

/// P7: one disk-partition delivery — the T29 partition table + the SA4
/// Z/D counts (a plain cache read of the provider's last process walk:
/// no walk, no I/O — it rides the disk cadence under the same lock).
#[derive(Debug, Clone)]
pub(super) struct CalmDisks {
    /// T29: the filtered + sorted partition list.
    pub(super) partitions: Vec<ott_core::PartitionInfo>,
    /// SA4: the zombie / D-state counts (`None` off-Linux / pre-walk).
    pub(super) proc_status: Option<ott_core::ProcStatusCounts>,
}

/// P7: one `/proc/diskstats` delivery — the raw cumulative counters +
/// the SAMPLE-time unix stamp. The app keeps its own [`DiskIoTracker`]
/// (pure delta math, no syscalls) and applies the counters with this
/// timestamp, so the 60s rate ring's windows anchor exactly as they did
/// when the UI thread did the reading.
#[derive(Debug, Clone)]
pub(super) struct CalmDiskIo {
    /// One counters row per well-formed block device.
    pub(super) counters: Vec<ott_core::DiskIoCounters>,
    /// Unix seconds at sample time (the tracker's rate-window anchor).
    pub(super) ts_s: u64,
}

/// P7: everything one UI frame drains from the poller thread — each part
/// `None` while that instrument has nothing new. The double `Option` on
/// `gpu` is deliberate: the outer one says "a due GPU tick landed", the
/// inner one carries the provider's answer (a `None` answer still clears
/// the strip, exactly like the old UI-thread assignment).
#[derive(Debug, Default)]
pub(super) struct CalmDrained {
    /// T29 partitions + SA4 proc-status (calm 5s).
    pub(super) disks: Option<CalmDisks>,
    /// T34 GPU sample (calm 4s; inner `None` = the provider reported none).
    pub(super) gpu: Option<Option<ott_core::GpuSnapshot>>,
    /// BA5 battery sample (calm 30s — only `Some` values are stored).
    pub(super) battery: Option<ott_core::BatterySnapshot>,
    /// GN6 socket table (every calm tick — the E15 §2.5 1 Hz cadence).
    pub(super) socket: Option<ott_core::SocketTable>,
    /// SA4 host-metrics readings bundle (every calm tick).
    pub(super) host: Option<ott_core::HostReadings>,
    /// DD5 `/proc/diskstats` counters (every calm tick).
    pub(super) diskio: Option<CalmDiskIo>,
}

/// P7: the six latest-value delivery slots (poller thread → UI thread).
/// The poller struct keeps the originals; its thread holds a clone.
#[derive(Clone)]
pub(super) struct CalmSlots {
    disks: LatestSlot<CalmDisks>,
    gpu: LatestSlot<Option<ott_core::GpuSnapshot>>,
    battery: LatestSlot<ott_core::BatterySnapshot>,
    socket: LatestSlot<ott_core::SocketTable>,
    host: LatestSlot<ott_core::HostReadings>,
    diskio: LatestSlot<CalmDiskIo>,
}

impl CalmSlots {
    /// Six fresh empty slots.
    pub(super) fn new() -> Self {
        Self {
            disks: new_slot(),
            gpu: new_slot(),
            battery: new_slot(),
            socket: new_slot(),
            host: new_slot(),
            diskio: new_slot(),
        }
    }

    /// Store one disk-partition generation.
    pub(super) fn store_disks(&self, disks: CalmDisks) {
        store_latest(&self.disks, disks);
    }

    /// Store one GPU generation (the provider's `Option` rides inside).
    pub(super) fn store_gpu(&self, gpu: Option<ott_core::GpuSnapshot>) {
        store_latest(&self.gpu, gpu);
    }

    /// Store one battery generation (only `Some` samples are stored —
    /// the commit-on-`Some` semantics of the old UI-thread path).
    pub(super) fn store_battery(&self, battery: ott_core::BatterySnapshot) {
        store_latest(&self.battery, battery);
    }

    /// Store one socket-table generation.
    pub(super) fn store_socket(&self, socket: ott_core::SocketTable) {
        store_latest(&self.socket, socket);
    }

    /// Store one host-readings generation.
    pub(super) fn store_host(&self, host: ott_core::HostReadings) {
        store_latest(&self.host, host);
    }

    /// Store one diskstats generation.
    pub(super) fn store_diskio(&self, diskio: CalmDiskIo) {
        store_latest(&self.diskio, diskio);
    }

    /// Drain every landed generation (never blocks — the T6 contract;
    /// a generation stored this instant waits in its slot for the next
    /// frame).
    pub(super) fn drain(&self) -> CalmDrained {
        CalmDrained {
            disks: take_latest(&self.disks),
            gpu: take_latest(&self.gpu),
            battery: take_latest(&self.battery),
            socket: take_latest(&self.socket),
            host: take_latest(&self.host),
            diskio: take_latest(&self.diskio),
        }
    }
}

/// P7: the poller thread's calm sampler — the tracker state that used to
/// live on the UI thread (`HostStats`, the diskstats provider) plus the
/// calm sub-cadences. One calm tick samples the provider-locked
/// instruments ([`tick_provider`](Self::tick_provider), called under the
/// poller's provider lock) and the lock-free ones
/// ([`tick_standalone`](Self::tick_standalone)), storing every landed
/// generation into the shared slots.
pub(super) struct CalmSampler {
    /// The poller thread's start instant — the sub-cadence clock's anchor
    /// (the same `started` the poller grid rides).
    started: Instant,
    cadences: CalmCadences,
    /// T29: the disk-partition sub-cadence (first tick always fires —
    /// [`UpdateCadence`] semantics, matching the old first-frame boot).
    disks: UpdateCadence,
    /// T34: the GPU sub-cadence.
    gpu: UpdateCadence,
    /// BA5: the battery sub-cadence.
    battery: UpdateCadence,
    /// SA4: the host-metrics tracker — its state lives HERE now (the
    /// `/proc` reads never run on the UI thread); the UI drains the
    /// immutable [`ott_core::HostReadings`] bundles.
    host_stats: ott_core::HostStats,
    /// DD5: the platform I/O counter source (CG5) — moved off the app
    /// struct for the live lane (the app keeps its own for direct mode).
    disk_io_provider: ott_core::SystemDiskIo,
    /// P7: the delivery slots (the poller struct keeps the originals for
    /// `drain_calm`; the sampler's thread clone stores each generation).
    slots: CalmSlots,
    /// P7/PA10: the geo Ready-edge request flag — the UI sets it, the
    /// next provider-locked calm tick consumes it exactly once.
    geo_request: Arc<AtomicBool>,
}

impl CalmSampler {
    /// Fresh sampler over the calm cadences, anchored at the poller's
    /// start instant, delivering through the shared slots.
    pub(super) fn new(
        started: Instant,
        cadences: CalmCadences,
        slots: CalmSlots,
        geo_request: Arc<AtomicBool>,
    ) -> Self {
        Self {
            started,
            disks: UpdateCadence::new(cadences.disks),
            gpu: UpdateCadence::new(cadences.gpu),
            battery: UpdateCadence::new(cadences.battery),
            cadences,
            host_stats: ott_core::HostStats::new(),
            disk_io_provider: ott_core::SystemDiskIo,
            slots,
            geo_request,
        }
    }

    /// The cadence clock for one tick: elapsed ms since the poller's
    /// start (the [`UpdateCadence`] input shape — injected time, no
    /// wall-clock dependency inside the gate).
    fn now_ms(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.started).as_millis() as u64
    }

    /// One calm tick's provider-locked samples — the caller holds the
    /// poller's provider lock (the calm instruments ride the same lock
    /// acquisition as the CPU/net/process samples). The PA10 geo request
    /// is consumed HERE first (the resolver reload — drop-dir scan +
    /// MMDB open — and the socket resample below run on the poller
    /// thread, at most one calm tick after the UI set the flag: zero
    /// `/proc` on the UI thread during `update()`). The sub-cadences
    /// gate disks/GPU/battery exactly like the old UI-thread gates; the
    /// socket table rides every tick (the app-side `global_net_enabled`
    /// gate is always true — the slot fit checks are the only hide
    /// mechanisms).
    pub(super) fn tick_provider(
        &mut self,
        provider: &mut dyn ott_core::TelemetryProvider,
        now: Instant,
    ) {
        if self.geo_request.swap(false, Ordering::Relaxed) {
            provider.reload_geo();
        }
        let now_ms = self.now_ms(now);
        // T29: partitions on the calm cadence + the SA4 Z/D counts (a
        // plain cache read of the provider's last process walk).
        if self.disks.due(now_ms) {
            self.slots.store_disks(CalmDisks {
                partitions: provider.sample_disks(),
                proc_status: provider.sample_proc_status(),
            });
        }
        // T34: GPU/VRAM at v1's calm cadence behind the boot-probe gate.
        if self.cadences.gpu_enabled && self.gpu.due(now_ms) {
            self.slots.store_gpu(provider.sample_gpu());
        }
        // BA5: battery at the calm E06 §4 cadence behind the boot-probe
        // gate; a `None` sample stores nothing (the commit-on-`Some`
        // semantics of the old path).
        if self.cadences.battery_enabled && self.battery.due(now_ms) {
            if let Some(sample) = provider.sample_battery() {
                self.slots.store_battery(sample);
            }
        }
        // GN6: the socket table at the E15 §2.5 cadence.
        self.slots.store_socket(provider.sample_socket_table());
    }

    /// One calm tick's lock-free samples — the SA4 host-metrics bundle
    /// (the tracker ticks HERE, on the poller thread) and the DD5
    /// `/proc/diskstats` counters (sample-time stamped for the app's
    /// tracker). Both ride every calm tick (the 1 Hz design cadences).
    pub(super) fn tick_standalone(&mut self, now: Instant) {
        self.host_stats.tick(now);
        self.slots.store_host(self.host_stats.readings());
        let ts_s = unix_now_s();
        let counters = self.disk_io_provider.sample_counters();
        self.slots.store_diskio(CalmDiskIo { counters, ts_s });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The calm cadences under test: the production sub-cadences (disks
    /// 5s / GPU 4s / battery 30s) with the given boot-probe gates.
    fn test_cadences(gpu_enabled: bool, battery_enabled: bool) -> CalmCadences {
        CalmCadences {
            tick: CALM_TICK,
            disks: Duration::from_secs(5),
            gpu: Duration::from_secs(4),
            battery: BATTERY_INTERVAL,
            gpu_enabled,
            battery_enabled,
        }
    }

    /// P7: the slot seam is a latest-value MOVE — a fresh lane drains
    /// empty, one stored generation lands exactly once, and a slot locked
    /// by the producer this instant reads as "nothing new" (the T6
    /// never-block contract: `WouldBlock` never stalls the UI).
    #[test]
    fn calm_slots_move_generations_and_never_block() {
        let slots = CalmSlots::new();
        let drained = slots.drain();
        assert!(
            drained.disks.is_none()
                && drained.gpu.is_none()
                && drained.battery.is_none()
                && drained.socket.is_none()
                && drained.host.is_none()
                && drained.diskio.is_none(),
            "a fresh lane drains empty"
        );

        slots.store_host(ott_core::HostReadings {
            iowait_pct: Some(1.5),
            ..Default::default()
        });
        slots.store_socket(ott_core::SocketTable::empty());
        let drained = slots.drain();
        assert_eq!(drained.host.map(|h| h.iowait_pct), Some(Some(1.5)));
        assert!(drained.socket.is_some());
        assert!(drained.disks.is_none(), "untouched instruments stay empty");
        assert!(
            slots.drain().host.is_none(),
            "the take is a move — one generation per store"
        );

        // Never-block: a slot locked this instant yields `None`, and the
        // generation waits in it for the next drain.
        let slot: LatestSlot<u32> = new_slot();
        store_latest(&slot, 7);
        let guard = slot.lock().expect("lock slot");
        assert_eq!(take_latest(&slot), None, "WouldBlock reads as empty");
        drop(guard);
        assert_eq!(
            take_latest(&slot),
            Some(7),
            "the generation waits, then lands"
        );
    }

    /// P7: the calm sampler fires every instrument on its own grid over
    /// injected instants (no sleeping): the first tick lands everything
    /// (the [`UpdateCadence`] first-call semantics match the old
    /// first-frame boot), the 1 Hz instruments ride every tick, and the
    /// disks/GPU/battery sub-cadences re-fire on their own deadlines.
    #[test]
    fn calm_sampler_fires_every_instrument_on_its_cadence() {
        let started = Instant::now();
        let slots = CalmSlots::new();
        let mut sampler = CalmSampler::new(
            started,
            test_cadences(true, true),
            slots.clone(),
            Arc::new(AtomicBool::new(false)),
        );
        let mut provider = ott_core::MockTelemetryProvider::new()
            .with_battery(ott_core::MockBatteryProvider::charging());

        // First tick: every instrument lands.
        sampler.tick_provider(&mut provider, started);
        sampler.tick_standalone(started);
        let drained = slots.drain();
        let disks = drained.disks.expect("disks fire on the first tick");
        assert!(!disks.partitions.is_empty(), "the mock table lands");
        assert!(drained.gpu.is_some(), "GPU fires on the first tick");
        assert!(drained.battery.is_some(), "battery fires on the first tick");
        assert_eq!(
            drained.socket.map(|table| table.rows.len()),
            Some(18),
            "the 18-row mock socket table"
        );
        assert!(drained.host.is_some(), "the host bundle rides every tick");
        assert!(drained.diskio.is_some(), "diskstats rides every tick");

        // +1s: only the 1 Hz instruments fire again.
        let at_1s = started + Duration::from_secs(1);
        sampler.tick_provider(&mut provider, at_1s);
        sampler.tick_standalone(at_1s);
        let drained = slots.drain();
        assert!(drained.disks.is_none(), "disks hold their 5s cadence");
        assert!(drained.gpu.is_none(), "GPU holds its 4s cadence");
        assert!(drained.battery.is_none(), "battery holds its 30s cadence");
        assert!(
            drained.socket.is_some() && drained.host.is_some() && drained.diskio.is_some(),
            "the 1 Hz instruments ride every tick"
        );

        // +4s / +5s / +30s: each sub-cadence re-fires on its own grid.
        sampler.tick_provider(&mut provider, started + Duration::from_secs(4));
        assert!(slots.drain().gpu.is_some(), "GPU re-fires at 4s");
        sampler.tick_provider(&mut provider, started + Duration::from_secs(5));
        assert!(slots.drain().disks.is_some(), "disks re-fire at 5s");
        sampler.tick_provider(&mut provider, started + Duration::from_secs(30));
        assert!(slots.drain().battery.is_some(), "battery re-fires at 30s");
    }

    /// P7: the boot-probe gates hold — with GPU + battery disabled the
    /// strip/band never receive a generation, no matter how many calm
    /// ticks pass (the v1 `gpuPresent()` / E06 §4 semantics). Disks are
    /// ungated, exactly like the old UI-thread path.
    #[test]
    fn calm_sampler_boot_gates_hold_gpu_and_battery() {
        let started = Instant::now();
        let slots = CalmSlots::new();
        let mut sampler = CalmSampler::new(
            started,
            test_cadences(false, false),
            slots.clone(),
            Arc::new(AtomicBool::new(false)),
        );
        let mut provider = ott_core::MockTelemetryProvider::new()
            .with_battery(ott_core::MockBatteryProvider::charging());

        sampler.tick_provider(&mut provider, started);
        sampler.tick_provider(&mut provider, started + Duration::from_secs(30));
        let drained = slots.drain();
        assert!(drained.gpu.is_none(), "the GPU gate holds the strip");
        assert!(drained.battery.is_none(), "the battery gate holds the band");
        assert!(drained.disks.is_some(), "disks are ungated (as before)");
        assert!(drained.socket.is_some(), "the socket table is ungated");
    }
}
