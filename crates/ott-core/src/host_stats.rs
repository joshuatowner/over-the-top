//! SA4: the cheap global host metrics — `/proc/stat` iowait %, load
//! average per core, PSI `some avg10`, and (in [`net_err`]) the
//! `/proc/net/dev` errors+drops rate — bundled behind one 1 Hz
//! [`HostStats`] feed.
//!
//! The Group B collectors of `ALERTS_V2_SPEC` §5: one small procfs/sysfs
//! read each, zero shell, zero new crates, in keeping with the existing
//! direct-syscall precedents (`disk_io/procfs.rs`, the T38 statvfs).
//! Every reading degrades honestly:
//!
//! - **iowait %**: the `/proc/stat` aggregate line's delta ticks
//!   (kernel field 5 ÷ total delta), the same shape as the diskstats
//!   tracker — counter resets contribute zero delta, never a wrap, and a
//!   frozen table (zero total delta) stays dormant instead of dividing
//!   by zero.
//! - **load per core**: `sysinfo::System::load_average()`'s 1-minute
//!   load over the logical core count (cgroup/affinity-aware
//!   `available_parallelism`) — the spec's normalized `load_per_core`,
//!   so one threshold works on every machine. `None` where the platform
//!   reports none (Windows).
//! - **PSI**: `/proc/pressure/{cpu,memory,io}` `some avg10` (kernel
//!   ≥ 4.20 + `CONFIG_PSI`); `None` per resource when the file is
//!   absent (no PSI) or off-Linux — the rules stay dormant.
//! - **net errors+drops**: see [`crate::net_err`].
//!
//! Off-Linux the readers stub to `None`/empty (the portable parsers stay
//! fixture-tested everywhere, same discipline as `disk_io/procfs.rs`);
//! the app feeds [`HostStats::tick`] at its 1 Hz proc-metrics cadence.

// Off-Linux the stub readers are the only production consumers, so the
// portable parsers have no production caller there — the scoped allow
// keeps `clippy -D warnings` green on Windows/macOS without gating the
// parsers out of the cross-platform test runs (PK4, same as `procfs`).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::Instant;

use sysinfo::System;

use crate::net_err::{read_net_dev, NetErrTracker};

/// The kernel's aggregate CPU statistics table (world-readable).
const PROC_STAT: &str = "/proc/stat";

/// Minimum observation window for a rate computation (the
/// [`NetworkRateTracker`](crate::NetworkRateTracker) contract): a
/// sub-millisecond window would amplify tick noise into spike garbage.
const MIN_WINDOW_SECS: f64 = 0.001;

/// The `/proc/stat` aggregate line's tick counts (kernel field names,
/// verbatim — the first eight numeric fields; the trailing `guest` /
/// `guest_nice` extras are already accounted for in `user` per the
/// kernel docs and stay unparsed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuStatTimes {
    /// Field 1: normal processes executing in user mode.
    pub user: u64,
    /// Field 2: niced processes executing in user mode.
    pub user_nice: u64,
    /// Field 3: processes executing in kernel mode.
    pub system: u64,
    /// Field 4: idle task (excludes I/O wait — that is field 5).
    pub idle: u64,
    /// Field 5: waiting for I/O to complete.
    pub iowait: u64,
    /// Field 6: servicing IRQs.
    pub irq: u64,
    /// Field 7: servicing softirqs.
    pub softirq: u64,
    /// Field 8: stolen time (hypervisor).
    pub steal: u64,
}

impl CpuStatTimes {
    /// The total of all eight fields — the denominator of every
    /// per-state percentage (busy + idle + wait + steal ticks).
    pub fn total(self) -> u64 {
        self.user
            + self.user_nice
            + self.system
            + self.idle
            + self.iowait
            + self.irq
            + self.softirq
            + self.steal
    }
}

/// Parse the `/proc/stat` **aggregate** line (`cpu  user nice system
/// idle iowait irq softirq steal [guest guest_nice]`). Per-CPU lines
/// (`cpu0 …`) and anything malformed yield `None` — never a panic.
pub fn parse_cpu_stat_line(line: &str) -> Option<CpuStatTimes> {
    let mut cols = line.split_whitespace();
    if cols.next()? != "cpu" {
        return None;
    }
    let mut fields = [0u64; 8];
    for field in fields.iter_mut() {
        *field = cols.next()?.parse().ok()?;
    }
    Some(CpuStatTimes {
        user: fields[0],
        user_nice: fields[1],
        system: fields[2],
        idle: fields[3],
        iowait: fields[4],
        irq: fields[5],
        softirq: fields[6],
        steal: fields[7],
    })
}

/// Read the aggregate `/proc/stat` line (Linux). `None` when the table
/// is unreadable (container/chroot seam) or carries no aggregate row.
#[cfg(target_os = "linux")]
pub fn read_cpu_stat() -> Option<CpuStatTimes> {
    let table = std::fs::read_to_string(PROC_STAT).ok()?;
    table.lines().find_map(parse_cpu_stat_line)
}

/// Off-Linux seam: no procfs (the metric stays dormant).
#[cfg(not(target_os = "linux"))]
pub fn read_cpu_stat() -> Option<CpuStatTimes> {
    None
}

/// Delta-based iowait % over successive [`CpuStatTimes`] feeds — the
/// same tracker shape as the diskstats/net trackers: the first feed
/// baselines, counter resets contribute zero delta, sub-millisecond and
/// frozen (zero total delta) windows keep the old baseline instead of
/// dividing by zero.
#[derive(Debug, Default)]
pub struct CpuIowaitTracker {
    prev: Option<(CpuStatTimes, Instant)>,
    last: Option<f64>,
}

impl CpuIowaitTracker {
    /// Feed one aggregate reading; returns the iowait % for the window
    /// since the previous feed, or `None` when no valid window exists
    /// yet (the baseline is kept, so the next valid window measures from
    /// the original anchor).
    pub fn observe(&mut self, now: Instant, times: CpuStatTimes) -> Option<f64> {
        let (prev, prev_at) = match self.prev {
            Some(baseline) => baseline,
            None => {
                self.prev = Some((times, now));
                return None;
            }
        };
        let elapsed = now.saturating_duration_since(prev_at).as_secs_f64();
        if elapsed < MIN_WINDOW_SECS {
            return None;
        }
        let total_delta = times.total().saturating_sub(prev.total());
        if total_delta == 0 {
            // Frozen table (same ticks): no denominator — stay dormant
            // and keep the anchor.
            return None;
        }
        let iowait_delta = times.iowait.saturating_sub(prev.iowait);
        let pct = iowait_delta as f64 / total_delta as f64 * 100.0;
        self.prev = Some((times, now));
        self.last = Some(pct);
        Some(pct)
    }

    /// The most recent iowait % reading, if any.
    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

/// The 1-minute load average per logical core (the spec's normalized
/// `load_per_core` — one threshold works on every machine, Glances'
/// `0.7/1.0/5.0 × cores` ladder re-expressed). `None` when the platform
/// reports no load average (Windows) or no core count.
pub fn load_per_core() -> Option<f64> {
    let load = System::load_average().ok()?;
    // available_parallelism is the cgroup/affinity-aware logical core
    // count (a NonZeroUsize ≥ 1 — no divide-by-zero).
    let cores = std::thread::available_parallelism().ok()?.get() as f64;
    Some(load.one / cores)
}

/// One PSI resource (`/proc/pressure/<name>`, kernel ≥ 4.20 +
/// `CONFIG_PSI`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PsiResource {
    /// CPU pressure stall (`/proc/pressure/cpu`).
    Cpu,
    /// Memory pressure stall (`/proc/pressure/memory`).
    Memory,
    /// I/O pressure stall (`/proc/pressure/io`).
    Io,
}

impl PsiResource {
    /// The procfs file backing this resource.
    fn proc_path(self) -> &'static str {
        match self {
            PsiResource::Cpu => "/proc/pressure/cpu",
            PsiResource::Memory => "/proc/pressure/memory",
            PsiResource::Io => "/proc/pressure/io",
        }
    }
}

/// Parse the `some avg10=` value (a percentage) from a PSI file's text.
/// The `some` line (any task stalled at least once in the window) is
/// the alert-relevant row; `full`-only or malformed text yields `None`.
pub fn parse_psi_some_avg10(text: &str) -> Option<f64> {
    let line = text
        .lines()
        .find(|line| line.split_whitespace().next() == Some("some"))?;
    line.split_whitespace()
        .skip(1)
        .find_map(|field| field.strip_prefix("avg10="))
        .and_then(|value| value.parse().ok())
}

/// Read one resource's PSI `some avg10` (Linux). `None` when the kernel
/// has no PSI for the resource (file absent) or off-Linux — the honest
/// degrade that keeps the rules dormant.
#[cfg(target_os = "linux")]
pub fn psi_some_avg10(resource: PsiResource) -> Option<f64> {
    let text = std::fs::read_to_string(resource.proc_path()).ok()?;
    parse_psi_some_avg10(&text)
}

/// Off-Linux seam: no PSI (the metrics stay dormant).
#[cfg(not(target_os = "linux"))]
pub fn psi_some_avg10(_resource: PsiResource) -> Option<f64> {
    None
}

/// The three PSI `some avg10` readings (percent); `None` per resource
/// when the kernel reports none (or off-Linux).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PsiSample {
    /// CPU pressure stall, % (or `None`).
    pub cpu: Option<f64>,
    /// Memory pressure stall, % (or `None`).
    pub memory: Option<f64>,
    /// I/O pressure stall, % (or `None`).
    pub io: Option<f64>,
}

/// P7: the immutable readings bundle — the [`HostStats`] getters' latest
/// values in one plain-data snapshot. The app's poller thread owns the
/// [`HostStats`] tracker state (its `/proc` reads never run on the UI
/// thread) and delivers this bundle across the latest-value slot seam;
/// every field degrades to `None` until its first valid window lands,
/// exactly like the getter it mirrors (the engine stays dormant instead
/// of firing on stale or fabricated readings).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HostReadings {
    /// The latest iowait % (or `None` until the first valid window).
    pub iowait_pct: Option<f64>,
    /// The latest 1-minute load per logical core.
    pub load_per_core: Option<f64>,
    /// The latest PSI `some avg10` triple.
    pub psi: PsiSample,
    /// The latest `/proc/net/dev` errors+drops rate, per second.
    pub net_err_per_sec: Option<f64>,
}

/// The SA4 bundle: the cheap global host metrics behind one 1 Hz feed.
/// App-owned state (the same discipline as `DiskIoTracker` — plain
/// world-readable proc reads, no provider lock); every getter degrades
/// to `None` until its first valid window lands, so the engine stays
/// dormant instead of firing on stale or fabricated readings.
#[derive(Debug, Default)]
pub struct HostStats {
    iowait: CpuIowaitTracker,
    net_err: NetErrTracker,
    load: Option<f64>,
    psi: PsiSample,
}

impl HostStats {
    /// New bundle (every reading dormant until the first ticks).
    pub fn new() -> Self {
        Self::default()
    }

    /// One feed: every cheap procfs read + delta update. Call at the
    /// app's 1 Hz proc-metrics cadence — the readers stub to
    /// `None`/empty off-Linux, so the bundle simply goes dormant there.
    pub fn tick(&mut self, now: Instant) {
        if let Some(times) = read_cpu_stat() {
            self.iowait.observe(now, times);
        }
        self.load = load_per_core();
        self.psi = PsiSample {
            cpu: psi_some_avg10(PsiResource::Cpu),
            memory: psi_some_avg10(PsiResource::Memory),
            io: psi_some_avg10(PsiResource::Io),
        };
        if let Some(rows) = read_net_dev() {
            self.net_err.observe(now, &rows);
        }
    }

    /// The latest iowait % (`None` until the first valid window).
    pub fn iowait_pct(&self) -> Option<f64> {
        self.iowait.last()
    }

    /// The latest 1-minute load per logical core.
    pub fn load_per_core(&self) -> Option<f64> {
        self.load
    }

    /// The latest PSI `some avg10` triple.
    pub fn psi(&self) -> PsiSample {
        self.psi
    }

    /// The latest `/proc/net/dev` errors+drops rate, per second, summed
    /// across interfaces (see [`crate::net_err`]).
    pub fn net_err_per_sec(&self) -> Option<f64> {
        self.net_err.last()
    }

    /// P7: one immutable [`HostReadings`] bundle — the getters' latest
    /// values in one plain-data snapshot for the poller-seam delivery.
    pub fn readings(&self) -> HostReadings {
        HostReadings {
            iowait_pct: self.iowait.last(),
            load_per_core: self.load,
            psi: self.psi,
            net_err_per_sec: self.net_err.last(),
        }
    }
}

#[cfg(test)]
mod tests;
