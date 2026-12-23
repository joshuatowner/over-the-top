//! T38 audit harness: prints live `SysinfoProvider` readings, one section per
//! telemetry family, for side-by-side comparison with authoritative Linux
//! tools (`/proc/stat`, `free -b`, `ps`, `/proc/net/dev`, `df -B1 -T`,
//! `sensors`, `nvidia-smi`, `ping`, `curl`). See `METRICS_AUDIT.md`.
//!
//! Run: `cargo run -p ott-core --example metrics_audit` (add `--features nvml`
//! for the GPU section). Elapsed seconds are printed per section so tool
//! windows can be aligned by hand.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ott_core::probes::{HttpProbe, PingProbe, ReqwestHttpProbe, SurgePingProbe};
use ott_core::{sort_groups, ProcessSort, SysinfoProvider};

fn epoch_s(start: Instant) -> u64 {
    start.elapsed().as_secs()
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn print_cpu_mem(snap: &ott_core::SystemSnapshot, t: Instant) {
    let cpu = &snap.cpu;
    println!("[cpu] t={}", epoch_s(t));
    println!("overall_pct={:.2}", cpu.overall * 100.0);
    let mut per_core_pct: Vec<i32> = cpu
        .per_core
        .iter()
        .map(|u| (u * 100.0).round() as i32)
        .collect();
    per_core_pct.sort_unstable();
    println!("per_core_sorted_pct={per_core_pct:?}");
    println!("per_core_count={}", cpu.per_core.len());
    println!(
        "avg_ghz={:.3} max_ghz={:.3}",
        cpu.avg_freq_ghz.unwrap_or(0.0),
        cpu.max_freq_ghz.unwrap_or(0.0)
    );
    println!("temp_c={:?}", cpu.temp.celsius());

    let mem = &snap.memory;
    println!("[memory] t={}", epoch_s(t));
    println!(
        "total={} used={} available={} active={} buffcache={} swap_total={} swap_used={}",
        mem.total,
        mem.used,
        mem.available,
        mem.active,
        mem.buffcache,
        mem.swap_total,
        mem.swap_used
    );
    println!(
        "total_gib={:.2} used_gib={:.2} available_gib={:.2} active_gib={:.2} buffcache_gib={:.2}",
        gib(mem.total),
        gib(mem.used),
        gib(mem.available),
        gib(mem.active),
        gib(mem.buffcache)
    );
}

fn print_processes(provider: &mut SysinfoProvider, t: Instant) {
    // First call baselines the per-process CPU deltas; the 3s cadence gate
    // forces a second, windowed refresh.
    let _ = provider.sample_processes();
    std::thread::sleep(Duration::from_millis(3_200));
    let groups = provider.sample_processes();
    println!("[processes] t={}", epoch_s(t));
    // F6: `cpu_pct` is the normalized % of TOTAL system CPU (0–100) —
    // `ps`'s per-core %CPU diverges from it by the logical core count.
    let mut by_cpu = groups.clone();
    sort_groups(&mut by_cpu, ProcessSort::Cpu);
    for g in by_cpu.iter().take(10) {
        println!(
            "cpu_group name={} cpu_pct={:.2} mem_bytes={} mem_mib={:.1} instances={}",
            g.name,
            g.cpu,
            g.mem,
            mib(g.mem),
            g.processes.len()
        );
    }
    let mut by_mem = groups;
    sort_groups(&mut by_mem, ProcessSort::Mem);
    for g in by_mem.iter().take(5) {
        println!(
            "mem_group name={} mem_bytes={} mem_mib={:.1} instances={}",
            g.name,
            g.mem,
            mib(g.mem),
            g.processes.len()
        );
    }
}

fn print_network(provider: &mut SysinfoProvider, t: Instant) {
    // Baseline, then a 2s window (the app's bandwidth cadence).
    let _ = provider.sample_network();
    std::thread::sleep(Duration::from_secs(2));
    match provider.sample_network() {
        Some(net) => println!(
            "[network] t={} iface={} up_bytes_per_sec={:.1} down_bytes_per_sec={:.1}",
            epoch_s(t),
            net.interface,
            net.up_bytes_per_sec,
            net.down_bytes_per_sec
        ),
        None => println!("[network] t={} unavailable", epoch_s(t)),
    }
}

fn print_disks_gpu(provider: &mut SysinfoProvider, t: Instant) {
    println!("[disks] t={}", epoch_s(t));
    for p in provider.sample_disks() {
        println!(
            "disk label={} fs={} capacity={} usage={} usage_percent={:.2}",
            p.label, p.fs_type, p.capacity, p.usage, p.usage_percent
        );
    }
    match provider.sample_gpu() {
        Some(gpu) => println!(
            "[gpu] t={} vram_used_bytes={} vram_total_bytes={} usage_pct={:.1}",
            epoch_s(t),
            gpu.vram_used_bytes,
            gpu.vram_total_bytes,
            gpu.gpu_usage
        ),
        None => println!("[gpu] t={} unavailable", epoch_s(t)),
    }
}

fn print_probes(t: Instant) {
    // Widget targets: 8.8.8.8 (ICMP) and https://google.com/ (reqwest,
    // redirect-following like the app).
    match SurgePingProbe::new() {
        Ok(mut ping) => match ping.ping("8.8.8.8") {
            ott_core::PingResult::Ok { latency_ms } => {
                println!(
                    "[ping] t={} target=8.8.8.8 latency_ms={latency_ms:.2}",
                    epoch_s(t)
                )
            }
            ott_core::PingResult::Err(err) => println!("[ping] t={} err={err}", epoch_s(t)),
            ott_core::PingResult::Unavailable { reason } => {
                println!("[ping] t={} unavailable={reason}", epoch_s(t))
            }
        },
        Err(err) => println!("[ping] t={} probe_unavailable={err}", epoch_s(t)),
    }
    let mut web = ReqwestHttpProbe::new(Duration::from_secs(8));
    match web.check("https://google.com/") {
        ott_core::WebResult::Ok { latency_ms, status } => println!(
            "[web] t={} status={status} latency_ms={latency_ms:.2}",
            epoch_s(t)
        ),
        ott_core::WebResult::Err(err) => println!("[web] t={} err={err}", epoch_s(t)),
    }
}

fn main() {
    let t_start = Instant::now();
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("[meta] start_unix={unix}");

    let mut provider = SysinfoProvider::new();

    // CPU: prime the counter baseline, then take the windowed sample the
    // authoritative tools are compared against (1s window, like the app).
    let _ = provider.sample();
    std::thread::sleep(Duration::from_secs(1));
    let snap = provider.sample();
    print_cpu_mem(&snap, t_start);
    print_processes(&mut provider, t_start);
    print_network(&mut provider, t_start);
    print_disks_gpu(&mut provider, t_start);
    print_probes(t_start);
}
