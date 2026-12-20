//! Deterministic, step-able mock telemetry for tests and `--demo` mode.
//!
//! Each call to [`next_snapshot`](MockTelemetryProvider::next_snapshot)
//! (aliased as [`TelemetryProvider::sample`](crate::TelemetryProvider::sample))
//! advances an internal frame counter and produces a distinct but plausible
//! snapshot, so consecutive samples look like a live history.

use crate::process::ProcessInstance;
use crate::telemetry::{CpuSnapshot, MemorySnapshot, SystemSnapshot, TempReading};

/// 16 GiB of fake RAM, 4 GiB of fake swap.
const MOCK_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MOCK_SWAP_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Number of fake cores.
const MOCK_CORES: usize = 8;
/// Rated (max) frequency of the fake CPU, GHz — the speed arc's 100% mark.
const MOCK_MAX_FREQ_GHZ: f32 = 3.6;
/// Number of pre-seeded history samples (SPEC §6.2: never render a near-empty ring).
pub const PRESEED_SAMPLES: usize = 60;
/// Fixed PRNG seed for the pre-seeded sequence (`SPEC.md` §6.2 determinism rule).
const PRESEED_SEED: u64 = 0x0DEAD;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

/// Deterministic pseudo-random wave in `0.0..=1.0` driven purely by inputs.
fn wave(a: u64, b: u64) -> f32 {
    // Superposition of two sine-like hashes produces smooth but non-repeating
    // (within a session) motion. Pure integer math keeps it deterministic
    // across platforms and runs.
    let v = ((a.wrapping_mul(2654435761) >> 8) as f32 / 16_777_216.0).sin()
        + ((b.wrapping_mul(40503) >> 4) as f32 / 268_435_456.0).cos();
    ((v + 2.0) / 4.0).clamp(0.0, 1.0)
}

/// Small deterministic xorshift PRNG for the pre-seeded snapshot sequence.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    /// Uniform `0.0..1.0`.
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / 16_777_216.0
    }
}

/// The deterministic SPEC §6.2 pre-seed sequence (60 snapshots, fixed seed).
///
/// Shape of the run:
/// * overall load: smooth-ish wave inside the 20–70% band with two spikes
///   above 90% (samples 17 and 41) so fade/alert states appear;
/// * per-core usages: non-uniform random values blended toward the overall;
/// * speed: ~2.2 GHz average against the 3.6 GHz rated max (≈61% of sweep);
/// * temps: 45–75°C except the final [`TEMP_HOT_TAIL`] samples, which climb
///   into 80–95°C so the 12-dot temp orbit mixes white dots with the
///   white→red gradient band (SPEC §6.2);
/// * memory: 16 GiB total with ≈9.3 GiB active and ≈2 GiB buff/cache.
fn preseed_sequence() -> Vec<SystemSnapshot> {
    let mut rng = Rng(PRESEED_SEED);
    (0..PRESEED_SAMPLES)
        .map(|i| {
            let i = i as f32;
            let smooth = 0.5 + 0.5 * ((i * 0.31 + 1.3).sin() * 0.6 + (i * 0.11).cos() * 0.4);
            let mut overall =
                (0.20 + 0.50 * smooth + 0.06 * (rng.next_f32() - 0.5)).clamp(0.20, 0.70);
            if i as usize == 17 || i as usize == 41 {
                overall = 0.90 + 0.09 * rng.next_f32();
            }

            let per_core: Vec<f32> = (0..MOCK_CORES)
                .map(|_| {
                    let base = 0.10 + 0.90 * rng.next_f32();
                    (0.55 * base + 0.45 * overall).clamp(0.0, 1.0)
                })
                .collect();

            // Mid-range speed: 1.9–2.5 GHz against the 3.6 GHz rated max.
            let avg_freq_ghz = 2.2 + 0.6 * (rng.next_f32() - 0.5);
            // The trailing hot band climbs into the 80–100°C gradient; with a
            // 6-sample tail inside the 12-sample orbit window the orbit gets
            // both white dots (<80°C) and gradient dots (80–100°C).
            let temp = if i as usize + TEMP_HOT_TAIL >= PRESEED_SAMPLES {
                80.0 + 15.0 * rng.next_f32()
            } else {
                45.0 + 30.0 * rng.next_f32()
            };

            // 16 GiB total: ≈9.3 GiB active + ≈2 GiB buff/cache, rest free.
            let active =
                (9.3 * GIB as f64 + (rng.next_f32() as f64 - 0.5) * 0.6 * GIB as f64) as u64;
            let buffcache =
                (2.0 * GIB as f64 + (rng.next_f32() as f64 - 0.5) * 0.4 * GIB as f64) as u64;
            let used = active + buffcache;
            let swap_used = (0.6 * GIB as f64 + 0.3 * GIB as f64 * rng.next_f32() as f64) as u64;

            SystemSnapshot {
                cpu: CpuSnapshot {
                    overall: overall.clamp(0.0, 1.0),
                    per_core,
                    avg_freq_ghz: Some(avg_freq_ghz),
                    max_freq_ghz: Some(MOCK_MAX_FREQ_GHZ),
                    temp: TempReading::Celsius(temp),
                },
                memory: MemorySnapshot {
                    total: MOCK_TOTAL_BYTES,
                    used,
                    available: MOCK_TOTAL_BYTES - used,
                    active,
                    buffcache,
                    swap_total: MOCK_SWAP_TOTAL_BYTES,
                    swap_used,
                },
            }
        })
        .collect()
}

/// Number of trailing pre-seed samples whose temps sit in the 80–100°C
/// gradient band. Half the temp orbit's 12-dot window, so the orbit renders
/// both white dots (<80°C) and white→red gradient dots, per SPEC §6.2.
const TEMP_HOT_TAIL: usize = 6;

/// A [`crate::TelemetryProvider`] producing deterministic synthetic data.
///
/// Frames advance on every [`sample`](MockTelemetryProvider::sample) call, so
/// each snapshot differs from the previous one — ideal for exercising history
/// rings and repaint logic without waiting on real hardware.
///
/// [`preseeded_60`](Self::preseeded_60) hands out a leading run of
/// SPEC §6.2-compliant "realistic" snapshots before falling back to the wave
/// generator below.
#[derive(Debug, Clone)]
pub struct MockTelemetryProvider {
    frame: u64,
    /// Leading deterministic sequence handed out before wave generation
    /// (see [`preseeded_60`](Self::preseeded_60)); empty for [`new`](Self::new).
    preseed: Vec<SystemSnapshot>,
    preseed_idx: usize,
}

impl MockTelemetryProvider {
    /// Create a provider starting at frame 0.
    pub fn new() -> Self {
        Self {
            frame: 0,
            preseed: Vec::new(),
            preseed_idx: 0,
        }
    }

    /// Create a provider whose first [`PRESEED_SAMPLES`] snapshots follow the
    /// deterministic SPEC §6.2 pre-seed rules (fixed seed, 20–70% load band
    /// with spikes above 90%, non-uniform per-core values, mid-range GHz
    /// against the rated max, temps climbing into the 80–100°C gradient band,
    /// realistic active + buff/cache RAM). Later samples fall back to the
    /// wave generator, so history keeps evolving.
    pub fn preseeded_60() -> Self {
        Self {
            frame: 0,
            preseed: preseed_sequence(),
            preseed_idx: 0,
        }
    }

    /// Current frame counter (number of snapshots produced so far).
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// Advance one frame and return the corresponding snapshot.
    pub fn next_snapshot(&mut self) -> SystemSnapshot {
        if self.preseed_idx < self.preseed.len() {
            let snapshot = self.preseed[self.preseed_idx].clone();
            self.preseed_idx += 1;
            self.frame += 1;
            return snapshot;
        }
        let f = self.frame;
        self.frame += 1;

        let overall = 0.10 + 0.55 * wave(f, 1);
        let per_core: Vec<f32> = (0..MOCK_CORES)
            .map(|c| {
                let core = 0.08 + 0.70 * wave(f, c as u64 + 7);
                // Blend each core toward the overall value so the annulus
                // looks coherent rather than uniformly random.
                (core * 0.7 + overall * 0.3).clamp(0.0, 1.0)
            })
            .collect();

        let used = (MOCK_TOTAL_BYTES as f64 * (0.35 + 0.20 * wave(f, 99) as f64)) as u64;
        let buffcache = (MOCK_TOTAL_BYTES as f64 * 0.12) as u64;
        let active = (used as f64 * 0.8) as u64;
        let swap_used = (MOCK_SWAP_TOTAL_BYTES as f64 * (0.05 + 0.10 * wave(f, 123) as f64))
            .min(MOCK_SWAP_TOTAL_BYTES as f64) as u64;

        SystemSnapshot {
            cpu: CpuSnapshot {
                overall: overall.clamp(0.0, 1.0),
                per_core,
                avg_freq_ghz: Some(3.6 + 0.4 * wave(f, 55)),
                max_freq_ghz: Some(MOCK_MAX_FREQ_GHZ),
                temp: TempReading::Celsius(48.0 + 20.0 * wave(f, 77)),
            },
            memory: MemorySnapshot {
                total: MOCK_TOTAL_BYTES,
                used,
                available: MOCK_TOTAL_BYTES - used,
                active,
                buffcache,
                swap_total: MOCK_SWAP_TOTAL_BYTES,
                swap_used,
            },
        }
    }
}

impl Default for MockTelemetryProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// T22: deterministic mock process rows (fixed table — byte-stable output).
///
/// Includes a `System Idle Process` row so [`reduce_by_name`](crate::reduce_by_name)'s
/// idle filter is exercised end-to-end, plus multi-instance groups (`chrome`,
/// `node`) whose summed CPU/mem the grouping tests assert.
pub fn mock_process_rows() -> Vec<ProcessInstance> {
    let row = |pid: u32, name: &str, command: &str, cpu: f32, mem_mib: u64| ProcessInstance {
        pid,
        name: name.to_string(),
        command: command.to_string(),
        cpu,
        mem: mem_mib * MIB,
    };
    vec![
        row(0, "System Idle Process", "System Idle Process", 0.0, 0),
        row(1001, "chrome", "chrome --type=renderer", 2.5, 220),
        row(1002, "chrome", "chrome --type=gpu-process", 18.25, 410),
        row(1003, "chrome", "chrome --type=utility", 0.0, 96),
        row(1004, "chrome", "chrome --type=renderer", 7.75, 305),
        row(2001, "node", "node /usr/lib/ott/dev-server.js", 12.0, 180),
        row(2002, "node", "node /usr/lib/ott/watcher.js", 3.5, 95),
        row(3001, "cargo", "cargo build --workspace", 88.0, 320),
        row(3002, "rust-analyzer", "rust-analyzer", 24.5, 512),
        row(4001, "ott-ui", "ott-ui --demo", 31.25, 148),
    ]
}

#[cfg(test)]
mod tests {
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
    fn preseeded_60_is_deterministic_and_continues() {
        let mut a = MockTelemetryProvider::preseeded_60();
        let mut b = MockTelemetryProvider::preseeded_60();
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
}
