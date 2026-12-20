//! Read-only process telemetry: instance list, name grouping, and sorting.
//!
//! Ports v1's `src/ts/backend/process/process.ts` (`reduceByName`) and the
//! `ProcessUsageInfo` / `ProcessDetailInfo` model from `src/ts/data/process.ts`.
//! Kill actions are out of Phase 1 scope (T35 wires safe no-op buttons).

use std::collections::HashMap;

/// v1 `SYSTEM_IDLE`: the Windows idle pseudo-process, skipped when grouping.
const SYSTEM_IDLE: &str = "System Idle Process";

/// One OS process instance (read-only — no kill in Phase 1).
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInstance {
    /// OS process ID.
    pub pid: u32,
    /// Process name (the grouping key).
    pub name: String,
    /// Full command line (v1 joins `command` + `params` with a space).
    pub command: String,
    /// CPU usage in percent of one core; may exceed 100 on multi-core hosts.
    pub cpu: f32,
    /// Resident memory in bytes. (v1 multiplied systeminformation's KiB
    /// `memRss` by 1024; sysinfo reports bytes directly.)
    pub mem: u64,
}

/// Processes sharing one name, with summed usage (v1 `ProcessUsageInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessGroup {
    /// Grouping key (process name).
    pub name: String,
    /// Summed CPU usage of all member instances (percent of one core).
    pub cpu: f32,
    /// Summed resident memory of all member instances (bytes).
    pub mem: u64,
    /// Member instances.
    pub processes: Vec<ProcessInstance>,
}

/// Process-list sort attribute (v1 `UsageAttribute`; default CPU).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessSort {
    /// Sort by CPU usage, descending.
    #[default]
    Cpu,
    /// Sort by memory usage, descending.
    Mem,
}

/// Group instances by name, summing CPU and memory — the v1 `reduceByName`.
///
/// Skips the system idle pseudo-process. Output is sorted by name so results
/// are deterministic (v1 relied on JS Map insertion order; a Rust HashMap
/// would iterate randomly).
pub fn reduce_by_name(instances: &[ProcessInstance]) -> Vec<ProcessGroup> {
    let mut map: HashMap<&str, ProcessGroup> = HashMap::new();
    for inst in instances {
        if inst.name == SYSTEM_IDLE {
            continue;
        }
        let group = map
            .entry(inst.name.as_str())
            .or_insert_with(|| ProcessGroup {
                name: inst.name.clone(),
                cpu: 0.0,
                mem: 0,
                processes: Vec::new(),
            });
        group.cpu += inst.cpu;
        group.mem += inst.mem;
        group.processes.push(inst.clone());
    }
    let mut groups: Vec<ProcessGroup> = map.into_values().collect();
    groups.sort_by(|a, b| a.name.cmp(&b.name));
    groups
}

/// Sort groups by the selected attribute, descending (v1 `sortEntries`),
/// with name as tie-break so equal-usage rows keep a stable order.
pub fn sort_groups(groups: &mut [ProcessGroup], sort: ProcessSort) {
    groups.sort_by(|a, b| {
        let primary = match sort {
            ProcessSort::Cpu => b.cpu.total_cmp(&a.cpu),
            ProcessSort::Mem => b.mem.cmp(&a.mem),
        };
        primary.then_with(|| a.name.cmp(&b.name))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: memory given in KiB, converted to bytes — mirroring v1's
    /// `memRss * (ONE_KIBIBYTE / ONE_BYTE)` unit handling.
    fn inst(pid: u32, name: &str, cpu: f32, mem_kib: u64) -> ProcessInstance {
        ProcessInstance {
            pid,
            name: name.to_string(),
            command: format!("{name} --flag"),
            cpu,
            mem: mem_kib * 1024,
        }
    }

    #[test]
    fn groups_sum_cpu_and_mem() {
        let rows = vec![
            inst(10, "chrome", 2.5, 220),
            inst(11, "firefox", 8.0, 300),
            inst(12, "chrome", 17.5, 410),
        ];
        let groups = reduce_by_name(&rows);
        assert_eq!(groups.len(), 2);

        let chrome = groups.iter().find(|g| g.name == "chrome").unwrap();
        assert!((chrome.cpu - 20.0).abs() < 1e-6, "cpu sum: {}", chrome.cpu);
        assert_eq!(chrome.mem, (220 + 410) * 1024, "KiB→bytes mem sum");
        assert_eq!(chrome.processes.len(), 2);
        assert_eq!(chrome.processes[0].pid, 10);
        assert_eq!(chrome.processes[1].pid, 12);

        let firefox = groups.iter().find(|g| g.name == "firefox").unwrap();
        assert_eq!(firefox.processes.len(), 1);
        assert_eq!(firefox.mem, 300 * 1024);
    }

    #[test]
    fn skips_system_idle_process() {
        let rows = vec![
            inst(0, "System Idle Process", 0.0, 0),
            inst(42, "ott-ui", 31.25, 148),
            inst(0, "System Idle Process", 0.0, 0),
        ];
        let groups = reduce_by_name(&rows);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "ott-ui");

        // An all-idle list groups to nothing.
        let idle_only = vec![inst(0, "System Idle Process", 0.0, 0)];
        assert!(reduce_by_name(&idle_only).is_empty());
    }

    #[test]
    fn empty_list_yields_no_groups() {
        assert!(reduce_by_name(&[]).is_empty());
    }

    #[test]
    fn output_is_sorted_by_name_regardless_of_input_order() {
        let rows = vec![
            inst(3, "zeta", 1.0, 10),
            inst(1, "alpha", 2.0, 20),
            inst(2, "mid", 3.0, 30),
        ];
        let groups = reduce_by_name(&rows);
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["alpha", "mid", "zeta"]);
    }

    #[test]
    fn sort_cpu_descending_with_name_tiebreak() {
        let mut groups = vec![
            ProcessGroup {
                name: "beta".into(),
                cpu: 5.0,
                mem: 100,
                processes: vec![],
            },
            ProcessGroup {
                name: "alpha".into(),
                cpu: 9.5,
                mem: 50,
                processes: vec![],
            },
            ProcessGroup {
                name: "gamma".into(),
                cpu: 5.0,
                mem: 200,
                processes: vec![],
            },
        ];
        sort_groups(&mut groups, ProcessSort::Cpu);
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            ["alpha", "beta", "gamma"],
            "desc by cpu, ties by name"
        );
    }

    #[test]
    fn sort_mem_descending_with_name_tiebreak() {
        let mut groups = vec![
            ProcessGroup {
                name: "small".into(),
                cpu: 1.0,
                mem: 10,
                processes: vec![],
            },
            ProcessGroup {
                name: "big".into(),
                cpu: 2.0,
                mem: 900,
                processes: vec![],
            },
            ProcessGroup {
                name: "also-big".into(),
                cpu: 3.0,
                mem: 900,
                processes: vec![],
            },
        ];
        sort_groups(&mut groups, ProcessSort::Mem);
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            ["also-big", "big", "small"],
            "desc by mem, ties by name"
        );
    }

    #[test]
    fn default_sort_is_cpu() {
        assert_eq!(ProcessSort::default(), ProcessSort::Cpu);
    }
}
