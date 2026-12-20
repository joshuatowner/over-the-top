use super::*;

/// Real smoke test: sysinfo sampling works without panicking and produces
/// plausible values. CPU usage may be 0 on the first diff window, but the
/// snapshot shape must be valid.
#[test]
fn sysinfo_provider_smoke() {
    let mut provider = SysinfoProvider::new();
    let snap = provider.sample();

    assert!(
        !snap.cpu.per_core.is_empty(),
        "per_core should have at least one entry"
    );
    assert!(snap.memory.total > 0, "total memory should be > 0");
    assert!(
        snap.cpu.overall >= 0.0 && snap.cpu.overall <= 1.0,
        "overall usage should be in 0.0..=1.0, got {}",
        snap.cpu.overall
    );
    for (i, core) in snap.cpu.per_core.iter().enumerate() {
        assert!(
            (0.0..=1.0).contains(core),
            "per_core[{i}] = {core} out of 0.0..=1.0"
        );
    }
    // Temperature is either a plausible Celsius reading or explicitly unavailable.
    if let TempReading::Celsius(t) = snap.cpu.temp {
        assert!(t > 0.0 && t < 150.0, "implausible CPU temp: {t}");
    }
}

/// T22: the 3s cadence gate fires on the first call, stays cached inside
/// the interval, and refreshes again once the interval elapses.
#[test]
fn process_refresh_gate_fires_first_then_on_interval() {
    let now = Instant::now();
    assert!(process_refresh_due(None, now), "first call must fire");

    let recent = now
        .checked_sub(Duration::from_millis(500))
        .expect("instant arithmetic");
    assert!(!process_refresh_due(Some(recent), now), "inside 3s: cached");

    let elapsed = now
        .checked_sub(PROCESS_REFRESH_INTERVAL)
        .expect("instant arithmetic");
    assert!(
        process_refresh_due(Some(elapsed), now),
        "exactly at the interval: refresh"
    );
}

/// T22 real smoke: the process engine enumerates, groups, and caches
/// without panicking; group sums match their members; an immediate second
/// call returns the cached list (no refresh inside the 3s window).
#[test]
fn sysinfo_process_smoke() {
    let mut provider = SysinfoProvider::new();
    let groups = provider.sample_processes();
    assert!(!groups.is_empty(), "the test host runs processes");

    for g in &groups {
        assert!(!g.name.is_empty());
        assert_ne!(g.name, "System Idle Process", "idle rows are filtered");
        assert!(!g.processes.is_empty());
        assert_eq!(
            g.processes.iter().map(|p| p.mem).sum::<u64>(),
            g.mem,
            "group {} mem sum",
            g.name
        );
        let cpu: f32 = g.processes.iter().map(|p| p.cpu).sum();
        assert!(
            (cpu - g.cpu).abs() < 1e-3,
            "group {} cpu sum: {} vs {}",
            g.name,
            cpu,
            g.cpu
        );
    }

    // Immediate second call: inside the 3s window → cached, not refreshed.
    assert_eq!(provider.sample_processes(), groups);
}

/// T26 smoke: the first sample only baselines the counters (`None`), the
/// second — over a real window — yields finite, non-negative rates on a
/// resolved, non-loopback interface.
#[test]
fn sysinfo_network_smoke() {
    let mut provider = SysinfoProvider::new();
    assert!(
        provider.sample_network().is_none(),
        "first call only baselines"
    );
    std::thread::sleep(Duration::from_millis(120));
    let snap = provider.sample_network().expect("second call yields rates");
    assert!(!snap.interface.is_empty());
    assert!(
        !snap.interface.to_ascii_lowercase().starts_with("lo"),
        "loopback must not be the egress interface"
    );
    assert!(
        snap.down_bytes_per_sec.is_finite() && snap.down_bytes_per_sec >= 0.0,
        "down rate: {}",
        snap.down_bytes_per_sec
    );
    assert!(
        snap.up_bytes_per_sec.is_finite() && snap.up_bytes_per_sec >= 0.0,
        "up rate: {}",
        snap.up_bytes_per_sec
    );
}

/// T29 smoke: real partition sampling never panics and every row is
/// internally consistent (usage ≤ capacity, percent in 0..=100, sorted by
/// capacity desc).
#[test]
fn sysinfo_disks_smoke() {
    let mut provider = SysinfoProvider::new();
    let rows = provider.sample_disks();
    let mut prev_capacity = u64::MAX;
    for row in &rows {
        assert!(row.usage <= row.capacity, "{} usage > capacity", row.label);
        assert!(
            (0.0..=100.0).contains(&row.usage_percent),
            "{} percent {}",
            row.label,
            row.usage_percent
        );
        assert!(row.capacity <= prev_capacity, "rows must be capacity-desc");
        prev_capacity = row.capacity;
    }
}

/// T34: without the `nvml` feature the provider reports no GPU at all
/// (capability-gated, off by default — the VRAM strip stays hidden).
#[cfg(not(feature = "nvml"))]
#[test]
fn sysinfo_gpu_unavailable_without_nvml_feature() {
    let mut provider = SysinfoProvider::new();
    assert!(!provider.gpu_available());
    assert!(provider.sample_gpu().is_none());
}

/// T34 `nvml` feature smoke: construction boot-probes NVML without panicking;
/// when a GPU is present the sample must be well-formed. Machine-dependent —
/// hosts without NVML exercise the graceful-unavailable path.
#[cfg(feature = "nvml")]
#[test]
fn sysinfo_gpu_feature_smoke() {
    let mut provider = SysinfoProvider::new();
    if provider.gpu_available() {
        let gpu = provider.sample_gpu().expect("present GPU samples cleanly");
        assert!(gpu.vram_total_bytes > 0);
        assert!(gpu.vram_used_bytes <= gpu.vram_total_bytes);
        assert!((0.0..=100.0).contains(&gpu.gpu_usage));
    }
}
