//! P1 line-budget split: the process-list sampler (the `sample_processes`
//! inherent impl, formerly inline in `mod.rs`) — walking the provider's
//! dedicated `proc_system` so the fast 256ms CPU tick can never shrink the
//! process walk's denominator window (see the `proc_system` field doc).

use std::time::Instant;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};

use super::{logical_core_count, process_refresh_due, SysinfoProvider};
use crate::process::{normalize_process_cpu, reduce_by_name, ProcessGroup, ProcessInstance};

impl SysinfoProvider {
    /// T22: grouped, read-only process list, refreshed at most once per
    /// configured `process_poll_interval_ms` (v1's 3s process
    /// `updateInterval`); the cached list is returned between refreshes. CPU
    /// percentages need two refreshes to be accurate (sysinfo diff
    /// semantics), so the very first call may report 0% usage.
    ///
    /// F6: sysinfo's per-core readings are normalized by the logical core
    /// count ([`normalize_process_cpu`]), so every CPU value here — list
    /// rows, tints, sorts and the detail modal alike — is a % of **total**
    /// system CPU on the 0.0–100.0 scale.
    ///
    /// P1: the walk runs on the dedicated `proc_system`, whose global CPU
    /// baseline is refreshed on this exact cadence right below — sysinfo
    /// 0.40 divides each process's utime/stime delta (spanning the full
    /// process interval) by the global raw-time delta, so numerator and
    /// denominator must span the same window or the readings inflate.
    pub fn sample_processes(&mut self) -> Vec<ProcessGroup> {
        let now = Instant::now();
        if !process_refresh_due(self.last_process_sample, now, self.process_interval) {
            return self.process_groups.clone();
        }
        self.last_process_sample = Some(now);

        let Ok(proc_sys) = self.proc_system.as_mut() else {
            return Vec::new();
        };
        // P1: refresh the dedicated proc System's global CPU baseline on
        // the exact process cadence, right before the walk, so the
        // denominator spans the same window as the per-process time delta.
        // The fast `sample()` tick only touches `system` — sharing one
        // System used to make the tick's ~256ms window the denominator of
        // a 3s numerator (~11.7x inflation on Linux).
        proc_sys.refresh_cpu_usage();
        // Only cpu + memory + cmd: tasks/exe/disk-IO would be wasted work for
        // the read-only list (and `nothing()` still pulls tasks on Linux).
        proc_sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );

        let cores = logical_core_count(proc_sys);
        // SA4: count Z/D states while the table is hot — zero extra I/O
        // (sysinfo parses /proc/<pid>/stat for every refreshed process
        // anyway); Linux-only, off-Linux the cache stays None (the
        // honest degrade — the alert rules stay dormant).
        #[cfg(target_os = "linux")]
        {
            use crate::process::ProcStatusCounts;
            use sysinfo::ProcessStatus;
            let mut counts = ProcStatusCounts::default();
            for p in proc_sys.processes().values() {
                match p.status() {
                    ProcessStatus::Zombie => counts.zombie += 1,
                    ProcessStatus::UninterruptibleDiskSleep => counts.d_state += 1,
                    _ => {}
                }
            }
            self.proc_status = Some(counts);
        }
        let instances: Vec<ProcessInstance> = proc_sys
            .processes()
            .iter()
            .map(|(pid, p)| ProcessInstance {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                command: p
                    .cmd()
                    .iter()
                    .map(|arg| arg.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" "),
                cpu: normalize_process_cpu(p.cpu_usage(), cores),
                mem: p.memory(),
            })
            .collect();
        self.process_groups = reduce_by_name(&instances);
        self.process_groups.clone()
    }
}
