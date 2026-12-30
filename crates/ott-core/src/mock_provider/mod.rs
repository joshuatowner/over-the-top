//! Deterministic, step-able mock telemetry for tests and `--demo` mode.
//!
//! Each call to [`next_snapshot`](MockTelemetryProvider::next_snapshot)
//! (aliased as [`TelemetryProvider::sample`](crate::TelemetryProvider::sample))
//! advances an internal frame counter and produces a distinct but plausible
//! snapshot, so consecutive samples look like a live history.

use crate::battery::{BatteryProvider, BatterySnapshot, MockBatteryProvider};
use crate::gpu::GpuSnapshot;
use crate::network::NetworkSnapshot;
use crate::process::ProcessInstance;
use crate::sysinfo_snapshot::{DiskSummary, SystemInfoSnapshot};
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
/// S2: mock physical core count — the 8 logical cores imply 2 threads/core.
const MOCK_PHYSICAL_CORES: usize = 4;
/// S2: mock uptime — 3d 4h 5m in seconds (fixed, never re-read).
const MOCK_UPTIME_SECS: u64 = 273_900;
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
    /// T2: deterministic cumulative session totals grown one 2s poll at a
    /// time (mirrors what the real tracker accumulates).
    net_rx_total: u64,
    net_tx_total: u64,
    /// T34: independent frame counter driving [`sample_gpu`](Self::sample_gpu).
    gpu_frame: u64,
    /// T34: whether the provider reports a GPU (v1 `gpuPresent()` equivalent
    /// — [`TelemetryProvider::gpu_available`](crate::TelemetryProvider::gpu_available)
    /// drives the VRAM strip's auto-visibility). `true` for [`new`](Self::new)
    /// and [`preseeded`](Self::preseeded); [`without_gpu`](Self::without_gpu)
    /// is the GPU-off test seam.
    gpu: bool,
    /// BA5: optional deterministic battery seam (E06 §6 mock states) —
    /// `None` for [`new`](Self::new)/[`preseeded`](Self::preseeded) (the
    /// desktop auto-hide default, so existing dashboard snapshots stay
    /// untouched); [`with_battery`](Self::with_battery) is the battery-on
    /// seam for the v3 preview + layout tests.
    battery: Option<MockBatteryProvider>,
}

impl MockTelemetryProvider {
    /// Create a provider starting at frame 0 (GPU present, v1 `gpuPresent()`
    /// semantics — the VRAM strip auto-shows).
    pub fn new() -> Self {
        Self {
            frame: 0,
            preseed: Vec::new(),
            preseed_idx: 0,
            net_frame: 0,
            net_rx_total: 0,
            net_tx_total: 0,
            gpu_frame: 0,
            gpu: true,
            battery: None,
        }
    }

    /// BA5: battery-on seam — installs one of the deterministic E06 §6 mock
    /// states so the provider reports battery telemetry (the v3 preview
    /// dashboard and the layout tests drive this; the default mock stays
    /// battery-free so desktop snapshots never change).
    pub fn with_battery(mut self, battery: MockBatteryProvider) -> Self {
        self.battery = Some(battery);
        self
    }

    /// BA5: whether this provider reports a battery (the E06 §4 boot probe).
    pub fn battery_available(&self) -> bool {
        self.battery.is_some()
    }

    /// BA5: the deterministic mock battery sample (fixed per E06 §6).
    pub fn sample_battery(&mut self) -> Option<BatterySnapshot> {
        self.battery.as_mut().and_then(|b| b.sample_battery())
    }

    /// GPU-off test seam: identical to [`new`](Self::new) but the provider
    /// reports no GPU, so the app collapses the VRAM strip cleanly.
    pub fn without_gpu() -> Self {
        Self {
            gpu: false,
            ..Self::new()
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
            net_rx_total: 0,
            net_tx_total: 0,
            gpu_frame: 0,
            gpu: true,
            battery: None,
        }
    }

    /// T34: v1 `gpuPresent()` boot-probe result — the VRAM strip's visibility
    /// gate (auto-on when present, collapsed when absent).
    pub fn gpu_available(&self) -> bool {
        self.gpu
    }

    /// T26: deterministic mock throughput — plausible down 0.1–6.1 MiB/s and
    /// up 0.02–1.52 MiB/s on a fixed `eth0`, advancing one frame per call.
    pub fn sample_network(&mut self) -> Option<NetworkSnapshot> {
        let f = self.net_frame;
        self.net_frame += 1;
        let mib = 1024.0 * 1024.0;
        let up = (0.02 + 1.5 * wave(f, 211) as f64) * mib;
        let down = (0.1 + 6.0 * wave(f, 212) as f64) * mib;
        // Grow the session totals like a real 2s poll cadence would.
        self.net_rx_total += (down * 2.0) as u64;
        self.net_tx_total += (up * 2.0) as u64;
        Some(NetworkSnapshot {
            interface: "eth0".to_string(),
            up_bytes_per_sec: up,
            down_bytes_per_sec: down,
            link_speed_mbps: Some(1_000),
            oper_state: Some("UP".to_string()),
            session_rx_bytes: self.net_rx_total,
            session_tx_bytes: self.net_tx_total,
        })
    }

    /// T34: deterministic mock VRAM on a fake 8 GiB card — usage waves
    /// between ≈1.4 and ≈6.4 GiB (frame 0 sits at 64.5%, a visible
    /// white/gray bar mix in snapshots), advancing one frame per call.
    ///
    /// GS1: the four strip-v1 telemetry cells ride the same deterministic
    /// waves — temperature 45–75 °C, power 60–240 W, core clock
    /// 1500–2500 MHz, fan 30–75% — so mock previews render a fully
    /// populated rail. (The mock is the fake-data source by contract; the
    /// real NVML/AMD sources never fabricate.)
    pub fn sample_gpu(&mut self) -> Option<GpuSnapshot> {
        let f = self.gpu_frame;
        self.gpu_frame += 1;
        // `wave` is clamped to 0.0..=1.0, so usage stays inside 18–80%.
        Some(GpuSnapshot {
            vram_used_bytes: (MOCK_VRAM_TOTAL_BYTES as f32 * (0.18 + 0.62 * wave(f, 301))) as u64,
            vram_total_bytes: MOCK_VRAM_TOTAL_BYTES,
            gpu_usage: 10.0 + 80.0 * wave(f, 302),
            temperature_c: Some(45.0 + 30.0 * wave(f, 303)),
            power_watts: Some(60.0 + 180.0 * wave(f, 304)),
            core_clock_mhz: Some(1500 + (1000.0 * wave(f, 305)) as u32),
            fan_percent: Some((30.0 + 45.0 * wave(f, 306)) as u8),
        })
    }

    /// S2: deterministic, realistic one-shot system identity snapshot for
    /// tests and `--demo`. Static — reading it does not advance frames —
    /// and mirrors the fake machine implied by the other mock constants:
    /// an 8-core `OTT Mock Processor` at the rated 3.6 GHz, 16 GiB RAM +
    /// 4 GiB swap, an 8 GiB mock GPU, and the same two-disk inventory as
    /// [`mock_disk_partitions`]. SI1 adds the content-spec §7 Tier B
    /// identity rows (DESKTOP/BOOT/BOARD/BIOS/GPU DRIVER/DISPLAY/LOCAL IP)
    /// matching the Alt 3 reference panel; M6 adds the `ott` user name the
    /// hero badge pairs into its Fastfetch-style `ott@ott-demo` banner.
    pub fn system_info(&self) -> SystemInfoSnapshot {
        SystemInfoSnapshot {
            os_name: Some("Ott Linux".to_string()),
            os_version: Some("rolling (mock)".to_string()),
            kernel_version: Some("6.9.0-ott-mock".to_string()),
            hostname: Some("ott-demo".to_string()),
            username: Some("ott".to_string()),
            uptime_secs: Some(MOCK_UPTIME_SECS),
            desktop_session: Some("GNOME · WAYLAND".to_string()),
            boot_mode: Some("UEFI".to_string()),
            board_vendor_model: Some("ASUS PRIME X670E-P WIFI".to_string()),
            bios_version: Some("N3A06APS · 2024-03-12".to_string()),
            cpu_brand: Some("OTT Mock Processor @ 3.60GHz".to_string()),
            cpu_arch: Some("x86_64".to_string()),
            physical_cores: Some(MOCK_PHYSICAL_CORES),
            logical_cores: Some(MOCK_CORES),
            max_freq_ghz: Some(MOCK_MAX_FREQ_GHZ),
            total_ram_bytes: MOCK_TOTAL_BYTES,
            total_swap_bytes: MOCK_SWAP_TOTAL_BYTES,
            gpu_model: Some("OTT Mock GPU 8G".to_string()),
            gpu_driver: Some("NVIDIA 550.54".to_string()),
            display_res: Some("2560 × 1440".to_string()),
            local_ip: Some("192.168.1.42".to_string()),
            disks: vec![
                DiskSummary {
                    name: "sdb2".to_string(),
                    total_bytes: 2_000_000_000_000,
                    fs_type: "fuseblk".to_string(),
                    kind: Some("HDD".to_string()),
                },
                DiskSummary {
                    name: "nvme0n1p6".to_string(),
                    total_bytes: 800_581_903_974,
                    fs_type: "ext4".to_string(),
                    kind: Some("SSD".to_string()),
                },
            ],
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
            mount_point: "/".to_string(),
            fs_type: "ext4".to_string(),
            capacity: 800_581_903_974,
            available: 287_408_903_527,
            free: None,
            // SA4: deterministic inode table — exactly 20 % used.
            inodes: Some(crate::disk::InodeCounts {
                total: 52_428_800,
                free: 41_943_040,
            }),
        },
        crate::RawPartition {
            name: "/dev/sdb2".to_string(),
            mount_point: "/mnt/data".to_string(),
            fs_type: "fuseblk".to_string(),
            capacity: 2_000_000_000_000,
            available: 122_000_000_000,
            free: None,
            // SA4: deterministic inode table — exactly 75 % used.
            inodes: Some(crate::disk::InodeCounts {
                total: 131_072,
                free: 32_768,
            }),
        },
        crate::RawPartition {
            name: "/dev/sr0".to_string(),
            // Unmounted optical drive — no mount point to report.
            mount_point: String::new(),
            fs_type: String::new(),
            capacity: 0,
            available: 0,
            free: None,
            inodes: None,
        },
    ])
}

#[cfg(test)]
mod tests;
