use super::*;
use crate::TelemetryProvider;

/// Samples the temp orbit retains: the newest 12 (SPEC §5.1 "12 dots, one
/// per sample; each new sample replaces the oldest dot").
const TEMP_ORBIT_SAMPLES: usize = 12;

#[test]
fn mock_starts_at_zero() {
    let m = MockTelemetryProvider::new();
    assert_eq!(m.frame(), 0);
}

#[test]
fn consecutive_snapshots_differ() {
    let mut m = MockTelemetryProvider::new();
    let a = m.next_snapshot();
    let b = m.next_snapshot();
    assert_ne!(a, b, "consecutive frames should produce distinct snapshots");
    assert_eq!(m.frame(), 2);
}

#[test]
fn snapshot_values_stay_in_range() {
    let mut m = MockTelemetryProvider::new();
    for _ in 0..120 {
        let s = m.sample();
        assert!((0.0..=1.0).contains(&s.cpu.overall));
        assert_eq!(s.cpu.per_core.len(), MOCK_CORES);
        for c in &s.cpu.per_core {
            assert!((0.0..=1.0).contains(c));
        }
        assert!(s.cpu.temp.is_available());
        assert!(s.cpu.avg_freq_ghz.is_some());
        assert_eq!(s.cpu.max_freq_ghz, Some(MOCK_MAX_FREQ_GHZ));
        assert!(s.memory.total > 0);
        assert!(s.memory.used <= s.memory.total);
        assert!(s.memory.swap_used <= s.memory.swap_total);
        assert_eq!(s.memory.swap_total, MOCK_SWAP_TOTAL_BYTES);
    }
}

/// SPEC §6.2: the pre-seed run must stay in realistic bounds — CPU
/// overall stays in the 20–70% band with a couple of ≥90% spikes.
#[test]
fn preseed_sequence_cpu_stays_in_band_with_spikes() {
    let seq = preseed_sequence();
    assert_eq!(seq.len(), PRESEED_SAMPLES);

    let mut spikes = 0;
    for (i, s) in seq.iter().enumerate() {
        assert!((0.0..=1.0).contains(&s.cpu.overall));
        assert_eq!(s.cpu.per_core.len(), MOCK_CORES);
        for c in &s.cpu.per_core {
            assert!((0.0..=1.0).contains(c));
        }
        if s.cpu.overall > 0.90 {
            spikes += 1;
        } else {
            assert!(s.cpu.overall <= 0.75, "sample {i} left the 20–70% band");
        }
    }
    assert!(spikes >= 2, "expected spikes above 90%, got {spikes}");
}

/// SPEC §6.2: mid-range speed against the rated max (≈61% of the sweep).
#[test]
fn preseed_sequence_speed_is_mid_range_against_the_rated_max() {
    for (i, s) in preseed_sequence().iter().enumerate() {
        let max = s.cpu.max_freq_ghz.expect("rated max");
        let cur = s.cpu.avg_freq_ghz.expect("avg freq");
        assert!((1.9..=2.5).contains(&cur), "sample {i} freq {cur}");
        assert!((cur / max - 0.61).abs() < 0.15);
        assert_eq!(max, MOCK_MAX_FREQ_GHZ);
    }
}

/// SPEC §6.2: 16 GiB total, ≈9.3 GiB active, ≈2 GiB buff/cache.
#[test]
fn preseed_sequence_memory_matches_the_spec_gib_budget() {
    for (i, s) in preseed_sequence().iter().enumerate() {
        assert_eq!(s.memory.total, MOCK_TOTAL_BYTES);
        let gib = |b: u64| b as f64 / GIB as f64;
        assert!(
            (gib(s.memory.active) - 9.3).abs() < 0.5,
            "sample {i} active {:.2}",
            gib(s.memory.active)
        );
        assert!(
            (gib(s.memory.buffcache) - 2.0).abs() < 0.3,
            "sample {i} buffcache {:.2}",
            gib(s.memory.buffcache)
        );
        assert!(s.memory.used <= s.memory.total);
    }
}

/// SPEC §6.2: per-core usages must be non-uniform (wedge scales differ).
#[test]
fn preseed_sequence_per_core_usages_are_non_uniform() {
    let non_uniform = preseed_sequence().iter().any(|s| {
        let max = s
            .cpu
            .per_core
            .iter()
            .fold(f32::NEG_INFINITY, |acc, &v| acc.max(v));
        let min = s
            .cpu
            .per_core
            .iter()
            .fold(f32::INFINITY, |acc, &v| acc.min(v));
        max - min > 0.2
    });
    assert!(non_uniform, "per-core usages must differ within a sample");
}

/// SPEC §6.2: the last 12 samples (the temp orbit's dots) must mix white
/// dots with at least one dot in the 80–100°C gradient band.
#[test]
fn preseed_sequence_temp_orbit_mixes_the_gradient_band() {
    let seq = preseed_sequence();
    let tail = &seq[PRESEED_SAMPLES - TEMP_ORBIT_SAMPLES..];
    assert!(
        tail.iter()
            .any(|s| s.cpu.temp.celsius().is_some_and(|t| t >= 80.0)),
        "temp orbit needs at least one dot in the 80–100°C band"
    );
    assert!(
        tail.iter()
            .any(|s| s.cpu.temp.celsius().is_some_and(|t| t < 80.0)),
        "temp orbit needs white dots below the 80°C gradient floor"
    );
    // And the early samples stay below the gradient band (white dots).
    assert!(seq[..PRESEED_SAMPLES - TEMP_ORBIT_SAMPLES].iter().all(|s| s
        .cpu
        .temp
        .celsius()
        .is_some_and(|t| t < 80.0)));
}

/// The pre-seed run is deterministic and then falls back to the wave
/// generator with in-range values.
#[test]
fn preseeded_is_deterministic_and_continues() {
    let mut a = MockTelemetryProvider::preseeded();
    let mut b = MockTelemetryProvider::preseeded();
    for _ in 0..PRESEED_SAMPLES + 10 {
        assert_eq!(a.sample(), b.sample());
    }
    // Past the pre-seed the wave generator keeps producing valid data.
    for _ in 0..60 {
        let s = a.sample();
        assert!((0.0..=1.0).contains(&s.cpu.overall));
        assert!(s.cpu.temp.is_available());
    }
}

#[test]
fn same_frame_replays_identically() {
    // Determinism: two fresh providers produce identical sequences.
    let mut a = MockTelemetryProvider::new();
    let mut b = MockTelemetryProvider::new();
    for _ in 0..10 {
        assert_eq!(a.sample(), b.sample());
    }
}

/// T22: the mock process table groups deterministically — idle row
/// filtered, multi-instance sums exact, name-sorted output.
#[test]
fn mock_process_rows_group_deterministically() {
    let rows = mock_process_rows();
    assert_eq!(rows.len(), 10);

    let groups = crate::reduce_by_name(&rows);
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        ["cargo", "chrome", "node", "ott-ui", "rust-analyzer"]
    );

    let chrome = groups.iter().find(|g| g.name == "chrome").unwrap();
    assert!(
        (chrome.cpu - 28.5).abs() < 1e-6,
        "chrome cpu: {}",
        chrome.cpu
    );
    assert_eq!(chrome.mem, 1031 * MIB);
    assert_eq!(chrome.processes.len(), 4);

    let node = groups.iter().find(|g| g.name == "node").unwrap();
    assert!((node.cpu - 15.5).abs() < 1e-6);
    assert_eq!(node.mem, 275 * MIB);

    // The System Idle Process row must never survive grouping.
    assert!(!groups.iter().any(|g| g.name == "System Idle Process"));

    // Byte-stable: repeated calls produce identical tables.
    assert_eq!(mock_process_rows(), rows);
}

/// T26: mock throughput is deterministic across providers, strictly
/// positive, and evolves frame-to-frame.
#[test]
fn mock_network_rates_are_deterministic_and_positive() {
    let mut a = MockTelemetryProvider::new();
    let mut b = MockTelemetryProvider::new();
    let mut prev = None;
    for _ in 0..5 {
        let snap = a.sample_network().expect("mock network sample");
        assert_eq!(snap, b.sample_network().expect("mock network sample"));
        assert_eq!(snap.interface, "eth0");
        assert!(
            snap.down_bytes_per_sec.is_finite() && snap.down_bytes_per_sec > 0.0,
            "down: {}",
            snap.down_bytes_per_sec
        );
        assert!(
            snap.up_bytes_per_sec.is_finite() && snap.up_bytes_per_sec > 0.0,
            "up: {}",
            snap.up_bytes_per_sec
        );
        if let Some(p) = prev {
            assert_ne!(snap, p, "consecutive mock frames differ");
        }
        prev = Some(snap);
    }
}

/// T29: the mock partition table is deterministic, sorted capacity-desc
/// (sdb2 before nvme), mirrors the v1 reference values, and drops the
/// no-fs-type zero-usage row.
#[test]
fn mock_disk_partitions_match_reference() {
    let rows = mock_disk_partitions();
    let labels: Vec<&str> = rows.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["sdb2", "nvme0n1p6"]);
    assert_eq!(rows[0].fs_type, "fuseblk");
    assert_eq!(rows[1].fs_type, "ext4");
    assert!((rows[0].usage_percent - 93.9).abs() < 0.05);
    assert!((rows[1].usage_percent - 64.1).abs() < 0.05);
    assert_eq!(rows[0].capacity, 2_000_000_000_000);
    // Deterministic across calls (fixed table, no frame state).
    assert_eq!(rows, mock_disk_partitions());
}

/// T34: the mock GPU source is deterministic per frame, stays inside the
/// fake 8 GiB card, and advances with each call (the wave generator).
#[test]
fn mock_gpu_samples_are_deterministic_and_in_bounds() {
    let mut a = MockTelemetryProvider::new();
    let mut b = MockTelemetryProvider::new();
    let first = a.sample_gpu().expect("mock GPU always samples");
    assert_eq!(first, b.sample_gpu().expect("mock GPU always samples"));
    assert_eq!(first.vram_total_bytes, MOCK_VRAM_TOTAL_BYTES);
    assert!(first.vram_used_bytes <= first.vram_total_bytes);
    assert!((0.0..=100.0).contains(&first.gpu_usage));

    let second = a.sample_gpu().expect("mock GPU always samples");
    assert_ne!(second, first, "the wave must advance per frame");
    // Frame 0 pins the snapshot band: 64.5% of 8 GiB (white/gray bar mix).
    assert!((first.vram_used_bytes as f64 / first.vram_total_bytes as f64 - 0.645).abs() < 0.01);

    // Bounds hold across a long run.
    for _ in 0..120 {
        let g = a.sample_gpu().expect("mock GPU always samples");
        assert!(g.vram_used_bytes <= g.vram_total_bytes);
        assert!((0.0..=100.0).contains(&g.gpu_usage));
    }
}

/// T34 GPU-off seam: `without_gpu` reports no GPU (the app collapses the VRAM
/// strip), while the default mock reports one (auto-on).
#[test]
fn mock_gpu_availability_seam() {
    assert!(MockTelemetryProvider::new().gpu_available());
    assert!(MockTelemetryProvider::preseeded().gpu_available());
    assert!(!MockTelemetryProvider::without_gpu().gpu_available());
}

/// BA5 battery seam: the default mock stays battery-free (the desktop
/// auto-hide contract — existing dashboard snapshots never change) and
/// `with_battery` installs one of the deterministic E06 §6 states.
#[test]
fn mock_battery_seam() {
    assert!(!MockTelemetryProvider::new().battery_available());
    assert!(MockTelemetryProvider::preseeded()
        .sample_battery()
        .is_none());
    let mut on = MockTelemetryProvider::new().with_battery(MockBatteryProvider::discharging());
    assert!(on.battery_available());
    let snap = on.sample_battery().expect("battery seam samples");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.power_w, Some(-14.2));
}
