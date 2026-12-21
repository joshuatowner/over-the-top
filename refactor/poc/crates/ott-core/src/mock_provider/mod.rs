//! Deterministic, step-able mock telemetry for tests and `--demo` mode.
//!
//! Each call to [`next_snapshot`](MockTelemetryProvider::next_snapshot)
//! (aliased as [`TelemetryProvider::sample`](crate::TelemetryProvider::sample))
//! advances an internal frame counter and produces a distinct but plausible
//! snapshot, so consecutive samples look like a live history.

use crate::gpu::GpuSnapshot;
use crate::network::NetworkSnapshot;
use crate::process::ProcessInstance;
use crate::telemetry::{CpuSnapshot, MemorySnapshot, SystemSnapshot, TempReading};

/// 16 GiB of fake RAM, 4 GiB of fake swap.
const MOCK_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MOCK_SWAP_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// T34: fake 8 GiB VRAM card (v1 `GpuUsageUpdate` shape).
const MOCK_VRAM_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Number of fake cores.
const MOCK_CORES: usize = 8;
/// Rated (max) frequency of the fake CPU, GHz — the speed arc's 100% mark.
const MOCK_MAX_FREQ_GHZ: f32 = 3.6;
/// Number of pre-seeded history samples (SPEC §6.2: never render a near-empty
/// ring). O3: matches the 100-segment dial history ring (v1
/// `historyNumSegments: 100`), so a pre-seeded render fills it exactly.
pub const PRESEED_SAMPLES: usize = 100;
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

/// The deterministic SPEC §6.2 pre-seed sequence (100 snapshots, fixed
/// seed).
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
/// [`preseeded`](Self::preseeded) hands out a leading run of
/// SPEC §6.2-compliant "realistic" snapshots before falling back to the wave
/// generator below.
#[derive(Debug, Clone)]
pub struct MockTelemetryProvider {
    frame: u64,
    /// Leading deterministic sequence handed out before wave generation
    /// (see [`preseeded`](Self::preseeded)); empty for [`new`](Self::new).
    preseed: Vec<SystemSnapshot>,
    preseed_idx: usize,
    /// T26: independent frame counter driving [`sample_network`](Self::sample_network).
    net_frame: u64,
    /// T34: independent frame counter driving [`sample_gpu`](Self::sample_gpu).
    gpu_frame: u64,
}

impl MockTelemetryProvider {
    /// Create a provider starting at frame 0.
    pub fn new() -> Self {
        Self {
            frame: 0,
            preseed: Vec::new(),
            preseed_idx: 0,
            net_frame: 0,
            gpu_frame: 0,
        }
    }

    /// Create a provider whose first [`PRESEED_SAMPLES`] snapshots follow the
    /// deterministic SPEC §6.2 pre-seed rules (fixed seed, 20–70% load band
    /// with spikes above 90%, non-uniform per-core values, mid-range GHz
    /// against the rated max, temps climbing into the 80–100°C gradient band,
    /// realistic active + buff/cache RAM). Later samples fall back to the
    /// wave generator, so history keeps evolving.
    pub fn preseeded() -> Self {
        Self {
            frame: 0,
            preseed: preseed_sequence(),
            preseed_idx: 0,
            net_frame: 0,
            gpu_frame: 0,
        }
    }

    /// T26: deterministic mock throughput — plausible down 0.1–6.1 MiB/s and
    /// up 0.02–1.52 MiB/s on a fixed `eth0`, advancing one frame per call.
    pub fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        let f = self.net_frame;
        self.net_frame += 1;
        let mib = 1024.0 * 1024.0;
        Some(NetworkSnapshot {
            interface: "eth0".to_string(),
            up_bytes_per_sec: (0.02 + 1.5 * wave(f, 211) as f64) * mib,
            down_bytes_per_sec: (0.1 + 6.0 * wave(f, 212) as f64) * mib,
        })
    }

    /// T34: deterministic mock VRAM on a fake 8 GiB card — usage waves
    /// between ≈1.4 and ≈6.4 GiB (frame 0 sits at 64.5%, a visible
    /// white/gray bar mix in snapshots), advancing one frame per call.
    pub fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        let f = self.gpu_frame;
        self.gpu_frame += 1;
        // `wave` is clamped to 0.0..=1.0, so usage stays inside 18–80%.
        Some(GpuSnapshot {
            vram_used_bytes: (MOCK_VRAM_TOTAL_BYTES as f32 * (0.18 + 0.62 * wave(f, 301))) as u64,
            vram_total_bytes: MOCK_VRAM_TOTAL_BYTES,
            gpu_usage: 10.0 + 80.0 * wave(f, 302),
        })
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
/// `node`) whose summed CPU/mem the grouping tests assert. CPU values are
/// already on F6's normalized scale — % of **total** system CPU, 0.0–100.0.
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

/// T29: deterministic mock partition table (fixed — byte-stable output).
///
/// Mirrors the v1 reference dashboard (`reference/disk_list.png`): `sdb2`
/// fuseblk at 93.9% / 1.8 TB and `nvme0n1p6` ext4 at 64.1% / 745.6 GB, plus a
/// no-fs-type zero-usage row that the v1 `fsType || usage` filter drops.
/// Listed nvme-first so [`build_partitions`](crate::build_partitions)'
/// capacity-desc sort is exercised end-to-end.
pub fn mock_disk_partitions() -> Vec<crate::PartitionInfo> {
    crate::disk::build_partitions(vec![
        crate::RawPartition {
            name: "/dev/nvme0n1p6".to_string(),
            fs_type: "ext4".to_string(),
            capacity: 800_581_903_974,
            available: 287_408_903_527,
            free: None,
        },
        crate::RawPartition {
            name: "/dev/sdb2".to_string(),
            fs_type: "fuseblk".to_string(),
            capacity: 2_000_000_000_000,
            available: 122_000_000_000,
            free: None,
        },
        crate::RawPartition {
            name: "/dev/sr0".to_string(),
            fs_type: String::new(),
            capacity: 0,
            available: 0,
            free: None,
        },
    ])
}

#[cfg(test)]
mod tests;
