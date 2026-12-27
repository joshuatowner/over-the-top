//! DD2: per-device disk I/O throughput from `/proc/diskstats`.
//!
//! Contract per `04_disk_deep_dive/FEASIBILITY.md` §3.1(b) (E09):
//!
//! - **Zero shell, zero new crates:** one defensive read of
//!   `/proc/diskstats` per tick — no `iostat`/`iotop` subprocess, no
//!   `procfs` crate (E09 §4: the crate's diskstats support is thinner
//!   than rolling it; ~60 LOC here).
//! - **Defensive parse:** a row needs `major minor name` + **14
//!   numeric fields**; trailing extras (discards, kernel ≥ 4.18;
//!   flushes, kernel ≥ 5.5) are ignored — old kernels have exactly 14.
//!   Malformed or short rows are dropped, never a panic.
//! - **Sectors are 512-B units** regardless of physical sector size
//!   (4Kn drives still report 512-B units — E09 §7 risk note), so
//!   `read_bps`/`write_bps` scale the sector counters by 512.
//! - **Whole-disk rows already aggregate their partitions** (E09
//!   §3.1(b)); DD4/DD5 join rows to the DD1 inventory by name — the
//!   scanner itself stays unfiltered so partition rows stay available
//!   for the partition map.
//! - **Rates over deltas:** `sample → delta ÷ interval = B/s & IOPS`;
//!   `busy_pct` = `ms_doing_io` delta ÷ interval, clamped to
//!   0–100 %. Counter resets (a total below the previous reading, e.g.
//!   after a controller re-init) contribute **zero delta, never a
//!   wrap**; zero/backwards timestamps keep the old baseline instead of
//!   dividing by zero (the [`NetworkRateTracker`](crate::NetworkRateTracker)
//!   contract).
//! - **60-sample per-device ring:** each device keeps a
//!   [`RingBuffer`] of [`DiskIoSample`]s at the default capacity (60 =
//!   [`DEFAULT_RING_CAPACITY`](crate::DEFAULT_RING_CAPACITY)) — the
//!   DD5 60 s R/W sparkline window at the 1 Hz cadence.
//! - **Non-Linux (CG5):** macOS reads the IOKit `IOBlockStorageDriver`
//!   "Statistics" registry counters ([`macos::MacOsDiskIo`], the
//!   `iostat -d` source, rows named by whole-disk BSD name); Windows
//!   reads `IOCTL_DISK_PERFORMANCE` per `\\.\PhysicalDrive<N>`
//!   ([`win32::Win32DiskIo`], per-drive graceful skip — the elevation
//!   caveat is documented in the module). [`ProcDiskIo`] itself stays
//!   an empty-list stub on those platforms.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`.

use std::collections::HashMap;

use crate::telemetry::RingBuffer;

mod macos;
mod procfs;
mod win32;

pub use procfs::ProcDiskIo;

// CG5: the platform's disk-I/O counter source. macOS runs the
// `IOBlockStorageDriver` registry walk, Windows the disk-performance
// IOCTL; every other platform keeps the procfs stub's empty list (the
// deep-dive I/O rows stay `UNAVAILABLE`). `pub` — the app layer owns
// the provider instance (same alias shape as CG4's inventory/battery).
#[cfg(target_os = "macos")]
pub use macos::MacOsDiskIo as SystemDiskIo;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use procfs::ProcDiskIo as SystemDiskIo;
#[cfg(target_os = "windows")]
pub use win32::Win32DiskIo as SystemDiskIo;

/// Sectors-per-unit for `/proc/diskstats` byte counters (E09 §7.3:
/// always 512 B, even on 4Kn drives).
const SECTOR_BYTES: u64 = 512;

/// Cumulative per-device counters from one `/proc/diskstats` row
/// (DD2): the five fields the rate math consumes — reads/writes
/// completed (IOPS), sectors read/written (B/s) and `ms_doing_io`
/// (busy %). Kernel field names, verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskIoCounters {
    /// Device name (`nvme0n1`, `sda`, `sda1`, …) — the join key onto
    /// the DD1 inventory and the ring key.
    pub name: String,
    /// Field 1: reads completed.
    pub reads_completed: u64,
    /// Field 3: sectors read (×512 B).
    pub sectors_read: u64,
    /// Field 6: ms spent doing I/Os.
    pub ms_doing_io: u64,
    /// Field 8: writes completed.
    pub writes_completed: u64,
    /// Field 10: sectors written (×512 B).
    pub sectors_written: u64,
}

/// One per-refresh I/O rate sample for a device (DD2, E09 §2 `DiskIo`
/// sketch — rates only; the cumulative totals live in
/// [`DiskIoCounters`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiskIoSample {
    /// Unix timestamp (s) of the *newer* observation the delta ends at.
    pub ts_s: u64,
    /// Read throughput in bytes/sec.
    pub read_bps: f64,
    /// Write throughput in bytes/sec.
    pub write_bps: f64,
    /// Read completions per second.
    pub read_iops: f64,
    /// Write completions per second.
    pub write_iops: f64,
    /// Device busy percentage (`ms_doing_io` delta ÷ interval),
    /// clamped to 0–100.
    pub busy_pct: f64,
}

/// Stateful delta engine: previous cumulative counters + the 60-sample
/// history ring per device (DD2).
///
/// Feed one [`DiskIoCounters`] per device per tick with a monotonically
/// advancing `ts_s`; [`observe`](Self::observe) returns the
/// [`DiskIoSample`] for the window and records it in the device's ring.
/// Devices that vanish (USB unplug, partition teardown) are dropped
/// with [`retain`](Self::retain) so the maps cannot grow unbounded.
#[derive(Debug, Default)]
pub struct DiskIoTracker {
    /// Device → (previous counters, previous timestamp).
    prev: HashMap<String, (DiskIoCounters, u64)>,
    /// Device → chronological 60-sample rate ring (DD5 sparklines).
    history: HashMap<String, RingBuffer<DiskIoSample>>,
}

impl DiskIoTracker {
    /// New empty tracker (rings at the default 60-sample capacity).
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe one device's cumulative counters at `ts_s`.
    ///
    /// Returns the rate sample for the window since the previous
    /// observation, or `None` when no valid window exists yet (first
    /// feed, or a zero/backwards timestamp — the baseline is kept in
    /// that case, so the next valid window measures from the original
    /// anchor). Counter resets contribute zero deltas, never a wrap.
    /// Valid samples are pushed into the device's 60-sample ring.
    pub fn observe(&mut self, counters: &DiskIoCounters, ts_s: u64) -> Option<DiskIoSample> {
        let baseline = self
            .prev
            .entry(counters.name.clone())
            .or_insert_with(|| (counters.clone(), ts_s));
        if baseline.1 >= ts_s {
            return None;
        }
        let dt_s = (ts_s - baseline.1) as f64;
        let sample = rates(counters, &baseline.0, ts_s, dt_s);
        baseline.0 = counters.clone();
        baseline.1 = ts_s;
        self.history
            .entry(counters.name.clone())
            .or_default()
            .push(sample);
        Some(sample)
    }

    /// The device's chronological rate ring (oldest → newest), if it
    /// has produced at least one sample yet.
    pub fn history(&self, name: &str) -> Option<&RingBuffer<DiskIoSample>> {
        self.history.get(name)
    }

    /// The device's most recent sample, if any.
    pub fn latest(&self, name: &str) -> Option<&DiskIoSample> {
        self.history.get(name).and_then(RingBuffer::last)
    }

    /// Every device with at least one recorded sample, sorted by name —
    /// the deterministic enumeration for consumers walking the whole
    /// tracker (the alerts bus's per-device busy rows, SA3); HashMap
    /// order would flap row order per tick. Devices that only baselined
    /// (no valid window yet) stay out.
    pub fn devices(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.history.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// Drop all state for devices the closure rejects (unplug/teardown
    /// hygiene — a reappearing device simply re-baselines).
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.prev.retain(|name, _| keep(name));
        self.history.retain(|name, _| keep(name));
    }
}

/// Delta → rate math over two observations (pure; `dt_s` is already
/// known positive — the tracker gates zero/backwards windows).
fn rates(next: &DiskIoCounters, prev: &DiskIoCounters, ts_s: u64, dt_s: f64) -> DiskIoSample {
    let read_sectors = next.sectors_read.saturating_sub(prev.sectors_read) as f64;
    let write_sectors = next.sectors_written.saturating_sub(prev.sectors_written) as f64;
    let busy_ms = next.ms_doing_io.saturating_sub(prev.ms_doing_io) as f64;
    DiskIoSample {
        ts_s,
        read_bps: read_sectors * SECTOR_BYTES as f64 / dt_s,
        write_bps: write_sectors * SECTOR_BYTES as f64 / dt_s,
        read_iops: next.reads_completed.saturating_sub(prev.reads_completed) as f64 / dt_s,
        write_iops: next.writes_completed.saturating_sub(prev.writes_completed) as f64 / dt_s,
        busy_pct: (busy_ms / (dt_s * 1000.0) * 100.0).clamp(0.0, 100.0),
    }
}

/// Source of per-device cumulative I/O counters (DD2 seam; DD4–DD6
/// wire the detail modal + sparklines to it).
///
/// Implementations must be cheap enough for a poll tick (one
/// `/proc/diskstats` read + parse); blocking work belongs on the
/// caller's thread. Default: no counters (non-Linux / container seam —
/// the deep-dive renders its `UNAVAILABLE` I/O rows).
pub trait DiskIoProvider: Send {
    /// One [`DiskIoCounters`] per well-formed block-device row,
    /// sorted by device name; empty when the table is unreadable.
    fn sample_counters(&mut self) -> Vec<DiskIoCounters> {
        Vec::new()
    }
}

#[cfg(test)]
mod macos_tests;
#[cfg(test)]
mod procfs_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod win32_tests;
