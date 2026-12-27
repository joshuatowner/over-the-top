//! SA4 line-budget split: the Group B rows of the per-frame
//! [`MetricSnapshot`] — the cheap global host metrics from the
//! app-owned [`HostStats`](ott_core::HostStats) bundle, the Z/D process
//! counts from the provider's cached process walk, and the per-mount
//! inode rows. The rest of the snapshot builder stays in `alerts.rs`.

use super::OverTheTopApp;
use ott_core::alerts::{Metric, MetricSnapshot, MetricValue};

impl OverTheTopApp {
    /// SA4: the Group B rows — the cheap global host metrics (iowait %,
    /// load/core, PSI, net err/drop rate) from the P7-delivered
    /// [`HostReadings`](ott_core::HostReadings) bundle (the poller thread
    /// owns the [`HostStats`](ott_core::HostStats) tracker now), and the
    /// zombie/D-state counts from the provider's cached process walk.
    /// Every reading degrades to `Unavailable` until its first valid
    /// window lands (off-Linux, pre-baseline, or a dormant collector: the
    /// rule never fires on a fabricated reading).
    pub(super) fn set_group_b_metrics(&self, out: &mut MetricSnapshot) {
        out.set(
            Metric::CpuIowaitPct,
            self.host_readings
                .iowait_pct
                .map_or(MetricValue::Unavailable, MetricValue::F),
        );
        out.set(
            Metric::LoadPerCore,
            self.host_readings
                .load_per_core
                .map_or(MetricValue::Unavailable, MetricValue::F),
        );
        let psi = self.host_readings.psi;
        out.set(
            Metric::CpuPressurePct,
            psi.cpu.map_or(MetricValue::Unavailable, MetricValue::F),
        );
        out.set(
            Metric::MemPressurePct,
            psi.memory.map_or(MetricValue::Unavailable, MetricValue::F),
        );
        out.set(
            Metric::IoPressurePct,
            psi.io.map_or(MetricValue::Unavailable, MetricValue::F),
        );
        out.set(
            Metric::NetErrRate,
            self.host_readings
                .net_err_per_sec
                .map_or(MetricValue::Unavailable, MetricValue::F),
        );
        // The Z/D counts: `None` before the first walk or off-Linux
        // (dormant — never a fabricated zero).
        match self.proc_status {
            Some(counts) => {
                out.set(
                    Metric::ZombieProcCount,
                    MetricValue::F(counts.zombie as f64),
                );
                out.set(
                    Metric::DStateProcCount,
                    MetricValue::F(counts.d_state as f64),
                );
            }
            None => {
                out.set(Metric::ZombieProcCount, MetricValue::Unavailable);
                out.set(Metric::DStateProcCount, MetricValue::Unavailable);
            }
        }
        // SA4: the inode rows ride the partition set (the same scope key
        // space as the usage rows); a filesystem without inodes simply
        // contributes no row (dormant).
        for part in &self.disk_partitions {
            if let Some(pct) = part.inodes_pct {
                out.set_scoped(
                    Metric::DiskInodesPct,
                    &part.label,
                    MetricValue::F(f64::from(pct)),
                );
            }
        }
    }
}
