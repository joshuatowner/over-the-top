use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

/// T22: the cadence gate fires on the first call, stays cached inside
/// the interval, and refreshes again once the interval elapses. O3: the
/// interval is injected (v1 default: 3s).
#[test]
fn process_refresh_gate_fires_first_then_on_interval() {
    let interval = Duration::from_millis(Config::default().process_poll_interval_ms);
    let now = Instant::now();
    assert!(
        process_refresh_due(None, now, interval),
        "first call must fire"
    );

    let recent = now
        .checked_sub(Duration::from_millis(500))
        .expect("instant arithmetic");
    assert!(
        !process_refresh_due(Some(recent), now, interval),
        "inside 3s: cached"
    );

    let elapsed = now.checked_sub(interval).expect("instant arithmetic");
    assert!(
        process_refresh_due(Some(elapsed), now, interval),
        "exactly at the interval: refresh"
    );
}

/// O3: `with_config` wires the v1 cadences/targets — the process gate uses
/// the configured interval (not a hardcoded 3s) and the interface preference
/// wins over default-route resolution when present.
#[test]
fn with_config_wires_intervals_and_interface_preference() {
    let config = Config {
        process_poll_interval_ms: 7_000,
        cpu_temp_interval_ms: 2_000,
        cpu_speed_interval_ms: 1_500,
        network_interface: "lo".to_string(),
        ..Config::default()
    };
    let provider = SysinfoProvider::with_config(&config);
    assert_eq!(provider.process_interval, Duration::from_millis(7_000));
    assert_eq!(provider.temp_interval, Duration::from_millis(2_000));
    // T1: the frequency cadence is wired from the config too.
    assert_eq!(provider.speed_interval, Duration::from_millis(1_500));
    assert_eq!(provider.interface, "lo");

    // A configured name that is actually present wins over auto-resolution.
    // The fixture must not assume `lo` — a Unix-only name (Windows
    // enumerates its loopback differently) — so it picks a genuinely
    // present interface from this host's table; an empty table (container /
    // wine) skips the live assertions (PK4).
    let Ok(networks) = Networks::new_with_refreshed_list() else {
        return; // No interface table on this host: nothing to assert.
    };
    let Some(present) = networks
        .keys()
        .next()
        .map(|key| key.to_string_lossy().into_owned())
    else {
        return; // Empty interface table: nothing to assert.
    };
    assert_eq!(
        resolve_interface(&present, &networks).as_deref(),
        Some(present.as_str()),
        "a configured, present interface wins"
    );
    // "default" (and a vanished name) fall back to auto-resolution.
    assert!(resolve_interface("definitely-not-an-iface", &networks).is_some());
    assert!(resolve_interface("default", &networks).is_some());
}

/// O3: the temp cadence caches between fires — two back-to-back reads inside
/// the interval share one sysfs read (identical stamp), and the first call
/// always reads (the dashboard must not start temp-less).
#[test]
fn temp_cadence_caches_between_fires() {
    let config = Config {
        cpu_temp_interval_ms: 60_000, // far beyond the test run
        ..Config::default()
    };
    let mut provider = SysinfoProvider::with_config(&config);
    let first = provider.sample_temp();
    assert!(provider.last_temp_read.is_some(), "first call must read");
    let second = provider.sample_temp();
    assert_eq!(first, second, "inside the interval: cached reading");
}

/// T1: the speed cadence caches between fires — two back-to-back samples
/// inside the interval share one frequency read (identical cached pair),
/// and the first call always reads (the dashboard must not start
/// freq-less; the snappy 256ms tick stays a cheap `/proc/stat` read).
#[test]
fn speed_cadence_caches_between_fires() {
    let config = Config {
        cpu_speed_interval_ms: 60_000, // far beyond the test run
        ..Config::default()
    };
    let mut provider = SysinfoProvider::with_config(&config);
    let first = provider.sample();
    assert!(provider.last_speed_read.is_some(), "first call must read");
    let second = provider.sample();
    assert_eq!(
        (first.cpu.avg_freq_ghz, first.cpu.max_freq_ghz),
        (second.cpu.avg_freq_ghz, second.cpu.max_freq_ghz),
        "inside the interval: cached frequency pair"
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
        // F6: every reading is on the normalized total-capacity scale —
        // never a raw per-core value above 100.
        for p in &g.processes {
            assert!(
                (0.0..=100.0).contains(&p.cpu),
                "process {} cpu {}% outside the 0–100 total-capacity band",
                p.name,
                p.cpu
            );
        }
    }

    // Immediate second call: inside the 3s window → cached, not refreshed.
    assert_eq!(provider.sample_processes(), groups);
}

/// F6: the normalization denominator is sysinfo's detected CPU list (the
/// same count its `cores × 100` per-process cap uses), never zero.
#[test]
fn logical_core_count_matches_the_hosts_cpu_list() {
    let provider = SysinfoProvider::new();
    let Ok(system) = provider.system.as_ref() else {
        return; // sysinfo unavailable on this host — nothing to compare.
    };
    let cores = logical_core_count(system);
    assert!(cores >= 1, "core count must never be zero");
    if !system.cpus().is_empty() {
        assert_eq!(cores, system.cpus().len());
    }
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

/// T34/CG2: without the `nvml` feature the NVML path stays inert (pinned by
/// `gpu::tests::stub_is_unavailable_without_the_nvml_feature`), but on Linux
/// the amdgpu sysfs fallback (CG2) may still answer — the provider must stay
/// consistent: available ⟹ a well-formed sample, never a fabricated one.
#[cfg(not(feature = "nvml"))]
#[test]
fn sysinfo_gpu_without_nvml_feature_stays_consistent() {
    let mut provider = SysinfoProvider::new();
    if provider.gpu_available() {
        let gpu = provider
            .sample_gpu()
            .expect("available GPU samples cleanly");
        assert!(gpu.vram_total_bytes > 0);
        assert!(gpu.vram_used_bytes <= gpu.vram_total_bytes);
        assert!((0.0..=100.0).contains(&gpu.gpu_usage));
    }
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

/// Busy-thread ramp for [`sample_updates_overall_and_per_core_every_tick_under_load`]:
/// each `add_spinner` spawns one more pure-CPU thread; `Drop` stops and
/// joins them all, so a panicking assertion never leaks spinners into the
/// rest of the suite.
#[derive(Default)]
struct SpinnerGuard {
    stop: Arc<AtomicBool>,
    handles: Vec<std::thread::JoinHandle<()>>,
}

impl SpinnerGuard {
    fn add_spinner(&mut self) {
        let stop = Arc::clone(&self.stop);
        self.handles.push(std::thread::spawn(move || {
            let mut sink = 0u64;
            while !stop.load(Ordering::Relaxed) {
                sink = sink.wrapping_mul(1_000_003).wrapping_add(7);
            }
            std::hint::black_box(sink);
        }));
    }
}

impl Drop for SpinnerGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

/// Q0 regression: the T1 `cpu_speed_interval_ms` split must not starve the
/// CPU-usage refresh. sysinfo 0.40's Linux CPU wrapper gates *every* CPU
/// refresh behind one shared 200ms `MINIMUM_CPU_UPDATE_INTERVAL` stamp: a
/// frequency-only refresh that passes the gate consumes the stamp *without*
/// updating CPU times, so a `refresh_cpu_usage()` issued right behind it is
/// silently skipped and the snapshot repeats the previous tick (the live
/// "CPU usage stuck / per-core bars blank" bug). `sample()` therefore
/// refreshes usage **before** the gated speed read — under a ramping load
/// every tick must produce a fresh, distinct diff.
#[test]
fn sample_updates_overall_and_per_core_every_tick_under_load() {
    let mut guard = SpinnerGuard::default();
    let mut provider = SysinfoProvider::new();
    let ncores = provider
        .system
        .as_ref()
        .map(|s| s.cpus().len())
        .unwrap_or(1)
        .max(1);
    let mut prev: Option<(f32, Vec<f32>)> = None;
    let mut busiest = 0.0f32;
    for tick in 0..8 {
        // Ramping load: one more busy thread per tick, so a fresh diff
        // always differs from the previous one (a starved refresh would
        // repeat the previous snapshot exactly).
        guard.add_spinner();
        // B5: ride the production default cadence (256ms) — comfortably
        // above sysinfo's 200ms `MINIMUM_CPU_UPDATE_INTERVAL` gate, so
        // every sample() below lands a fresh usage diff.
        std::thread::sleep(Duration::from_millis(
            crate::config::DEFAULT_POLL_INTERVAL_MS,
        ));
        let snap = provider.sample();

        assert!(
            !snap.cpu.per_core.is_empty(),
            "tick {tick}: per_core must never be empty"
        );
        for (i, &usage) in snap.cpu.per_core.iter().enumerate() {
            assert!(
                (0.0..=1.0).contains(&usage),
                "tick {tick}: per_core[{i}] = {usage} out of 0.0..=1.0"
            );
        }
        busiest = busiest.max(snap.cpu.per_core.iter().copied().fold(0.0f32, f32::max));

        if tick >= 1 {
            // The spinners keep ≥1 core busy: the fresh diff must show it
            // (host-independent floor: half a spinner's share of the total).
            let floor = 0.25 / ncores as f32;
            assert!(
                snap.cpu.overall >= floor,
                "tick {tick}: load invisible, overall = {} (floor {floor})",
                snap.cpu.overall
            );
            // Anti-freeze: below saturation the ramp guarantees a moving
            // reading — an exact repeat means the usage refresh was starved
            // by the speed cadence. (Above 90% the usage saturates at 100
            // and repeats are expected even when healthy.)
            if snap.cpu.overall < 0.90 {
                if let Some((prev_overall, prev_core)) = &prev {
                    assert!(
                        (snap.cpu.overall - prev_overall).abs() > 1e-6
                            || snap.cpu.per_core != *prev_core,
                        "tick {tick}: snapshot repeated the previous tick — the \
                         usage refresh was starved by the speed cadence"
                    );
                }
            }
        }
        prev = Some((snap.cpu.overall, snap.cpu.per_core.clone()));
    }
    assert!(
        busiest > 0.25,
        "the spinners must saturate at least one core, got {busiest}"
    );
}

/// P1 regression: rapid `sample()` ticks between two process walks must not
/// inflate the process CPU readings. sysinfo 0.40 divides each process's
/// utime/stime delta (spanning the full process interval) by the global
/// raw-time delta — with one `System` shared between the 256ms tick and the
/// 3s walk the denominator collapsed to the tick's window (~11.7x
/// inflation on Linux). The dedicated `proc_system` refreshes its own CPU
/// baseline on the exact process cadence. The ticked walk is compared
/// against a tick-free control provider over the SAME window — parallel
/// test load rides both sides and cancels in the ratio.
#[test]
fn process_cpu_not_inflated_by_fast_system_ticks() {
    let config = Config {
        process_poll_interval_ms: 1_500,
        ..Config::default()
    };
    let mut ticked_provider = SysinfoProvider::with_config(&config);
    let mut control = SysinfoProvider::with_config(&config);
    let mut guard = SpinnerGuard::default();
    guard.add_spinner();

    // Both walks start on the same window (back-to-back).
    ticked_provider.sample_processes();
    control.sample_processes();
    let proc_usage = |p: &SysinfoProvider| -> Option<f32> {
        p.proc_system.as_ref().ok().map(|s| s.global_cpu_usage())
    };
    let baseline = proc_usage(&ticked_provider);

    // The rapid system ticks in between — the production 256ms CPU cadence:
    // each `sample()` refreshes the fast `system`'s CPU baseline, and (pre-
    // fix) the shared System made that tick window the walk's denominator.
    // Seven ticks (~1.8s) clear the 1.5s walk gate.
    for _ in 0..7 {
        std::thread::sleep(Duration::from_millis(
            crate::config::DEFAULT_POLL_INTERVAL_MS,
        ));
        ticked_provider.sample();
    }
    // Structural pin: the fast tick must never touch the proc baseline.
    let after = proc_usage(&ticked_provider);
    assert!(
        match (baseline, after) {
            (Some(a), Some(b)) => (a - b).abs() < f32::EPSILON,
            (None, None) => true,
            _ => false,
        },
        "the fast tick moved the proc System's CPU baseline ({baseline:?} -> {after:?})"
    );

    // Second walks (past the 1.5s gate): the ticked window vs the
    // tick-free control window — same span, same process.
    let ticked = own_group_cpu(&ticked_provider.sample_processes());
    let quiet = own_group_cpu(&control.sample_processes());
    drop(guard);

    // Non-vacuity: the cached first-walk baseline is exactly 0% — a live
    // walk must see the spinner's load.
    assert!(quiet > 0.0, "the control walk must see load, got {quiet}");
    // Plausible bound: the ticked walk may not read far above the
    // tick-free control over the same window — the 11.7x-class bug lands
    // at ~7x here; scheduling noise keeps the honest ratio near 1.
    assert!(
        ticked <= quiet * 2.5 + 0.5,
        "process CPU inflated by the fast ticks: {ticked}% ticked vs {quiet}% tick-free control"
    );
}

/// P1 helper: this test binary's own group CPU% — the process every
/// parallel test thread rides (the ratio test cancels that load out).
fn own_group_cpu(groups: &[ProcessGroup]) -> f32 {
    let me = std::process::id();
    groups
        .iter()
        .find(|g| g.processes.iter().any(|p| p.pid == me))
        .map(|g| g.cpu)
        .unwrap_or(0.0)
}
