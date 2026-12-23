//! CG2: unprivileged amdgpu sysfs GPU source (Linux) — pure `std::fs`,
//! zero shell, zero new crates. The parent `mod amd_sysfs` declaration is
//! the only `target_os = "linux"` gate (CG2), so the fs/path imports need
//! no inner cfg — same pattern as `sysinfo_provider`'s hwmon module.
//!
//! The boot probe picks the first `card<N>` (lowest number) whose
//! `device/` directory yields a well-formed snapshot, then re-reads the
//! same files on every sample. The three mandatory core files:
//!
//! - `gpu_busy_percent` — core utilization, a 0–100 integer (amdgpu's
//!   firmware-sampled busy share, ~1 s granularity).
//! - `mem_info_vram_used` / `mem_info_vram_total` — VRAM bytes.
//!
//! The nvidia DRM device on the same host never matches: it exposes no
//! `gpu_busy_percent` (the amdgpu signature).
//!
//! GS1 (strip v1 telemetry rail): four OPTIONAL sensor readings enrich
//! every sample — each degrades to `None` independently (a card missing a
//! sensor still samples; the core three files above stay mandatory):
//!
//! - [`read_temperature_c`] — the first hwmon `temp1_input` (milli-°C,
//!   amdgpu's edge temperature).
//! - [`read_power_watts`] — the first hwmon `power1_average` (hwmon ABI:
//!   microwatts), converted to watts.
//! - [`read_core_clock_mhz`] — amdgpu's DPM state table `pp_dpm_sclk`,
//!   whose `*`-marked line carries the active core clock.
//! - [`read_fan_percent`] — the first hwmon `pwm1` fan duty (0–255),
//!   converted to a percentage (0 = zero-RPM stop).

use std::fs;
use std::path::{Path, PathBuf};

use super::GpuSnapshot;

pub(crate) struct AmdSysfsGpu {
    /// Resolved amdgpu card `device/` directory (e.g.
    /// `/sys/class/drm/card1/device`), picked once at probe.
    device_dir: PathBuf,
}

impl AmdSysfsGpu {
    /// Boot probe: `None` unless some amdgpu card answers with all three
    /// sysfs files. A card that samples now samples later; a vanished card
    /// (module unload / hotplug) degrades [`sample`](Self::sample) to
    /// `None`, never stale data.
    pub(crate) fn probe() -> Option<Self> {
        Self::probe_from(Path::new("/sys/class/drm"))
    }

    /// Probe against an arbitrary DRM root (fixture-testable seam); the
    /// production entry point above passes the real sysfs path.
    fn probe_from(root: &Path) -> Option<Self> {
        for device_dir in amd_card_dirs(root) {
            if read_snapshot(&device_dir).is_some() {
                return Some(Self { device_dir });
            }
        }
        None
    }

    /// Latest sample from the probed card; `None` on any missing or
    /// unparsable file — the caller renders its no-data state instead.
    pub(crate) fn sample(&self) -> Option<GpuSnapshot> {
        read_snapshot(&self.device_dir)
    }
}

/// amdgpu card `device/` directories under a DRM root, lowest card number
/// first. An entry qualifies when its name is `card<N>` (digits only —
/// connector symlinks like `card1-DP-1` and render nodes are skipped) and
/// its `device/` exposes `gpu_busy_percent`, the amdgpu signature the
/// nvidia DRM device never has. `readdir` order is arbitrary, so the
/// numeric sort keeps multi-card hosts deterministic (`card2` beats
/// `card10`, which lexicon order would invert).
fn amd_card_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut cards: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let idx = card_index(&name)?;
            let device = entry.path().join("device");
            device
                .join("gpu_busy_percent")
                .is_file()
                .then_some((idx, device))
        })
        .collect();
    cards.sort_by_key(|(idx, _)| *idx);
    cards.into_iter().map(|(_, device)| device).collect()
}

/// `card<N>` entry name → card number; connector, render-node and other
/// DRM entries yield `None`.
fn card_index(name: &str) -> Option<u32> {
    name.strip_prefix("card")?.parse().ok()
}

/// Read one card's live VRAM + utilization snapshot, enriched with the
/// four optional GS1 strip-v1 sensors. All three core sysfs files must
/// parse (`gpu_busy_percent` a 0–100 integer; the `mem_info_*` pair
/// bytes); any failure → `None` (never stale, never fabricated). Each
/// optional sensor degrades to `None` on its own (missing hwmon chip or
/// DPM table) without sinking the sample.
fn read_snapshot(device_dir: &Path) -> Option<GpuSnapshot> {
    let busy = read_sysfs_u64(&device_dir.join("gpu_busy_percent"))?;
    let used = read_sysfs_u64(&device_dir.join("mem_info_vram_used"))?;
    let total = read_sysfs_u64(&device_dir.join("mem_info_vram_total"))?;
    Some(GpuSnapshot {
        vram_used_bytes: used,
        vram_total_bytes: total,
        gpu_usage: busy as f32,
        temperature_c: read_temperature_c(device_dir),
        power_watts: read_power_watts(device_dir),
        core_clock_mhz: read_core_clock_mhz(device_dir),
        fan_percent: read_fan_percent(device_dir),
    })
}

/// Read one unsigned sysfs integer file; missing or unparsable → `None`.
fn read_sysfs_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The card's hwmon chip directories (`device/hwmon/hwmon*`), sorted by
/// name so multi-chip reads stay deterministic. Symlink targets are
/// followed (`is_dir`); an unreadable `hwmon/` yields no chips.
fn hwmon_dirs(device_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(device_dir.join("hwmon")) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// First parseable `file` across the card's hwmon chips (sorted), mapped
/// through `convert`; `None` when no chip exposes the sensor.
fn first_hwmon<T>(device_dir: &Path, file: &str, convert: fn(u64) -> Option<T>) -> Option<T> {
    hwmon_dirs(device_dir)
        .iter()
        .find_map(|dir| read_sysfs_u64(&dir.join(file)).and_then(convert))
}

/// GS1 TEMP cell: the first hwmon `temp1_input` (milli-°C — amdgpu's edge
/// temperature), in degrees Celsius.
fn read_temperature_c(device_dir: &Path) -> Option<f32> {
    first_hwmon(device_dir, "temp1_input", |milli| {
        Some(milli as f32 / 1000.0)
    })
}

/// GS1 PWR cell: the first hwmon `power1_average` (hwmon ABI:
/// microwatts), in watts.
fn read_power_watts(device_dir: &Path) -> Option<f32> {
    first_hwmon(device_dir, "power1_average", |microwatts| {
        Some(microwatts as f32 / 1_000_000.0)
    })
}

/// GS1 CLK cell: amdgpu's DPM state table `pp_dpm_sclk` — the `*`-marked
/// line carries the active core clock in MHz (`* 2: 2300Mhz`).
fn read_core_clock_mhz(device_dir: &Path) -> Option<u32> {
    let table = fs::read_to_string(device_dir.join("pp_dpm_sclk")).ok()?;
    parse_active_sclk(&table)
}

/// GS1 FAN cell: the first hwmon `pwm1` fan duty (0–255 knob), as a
/// percentage; 0 = zero-RPM stop.
fn read_fan_percent(device_dir: &Path) -> Option<u8> {
    first_hwmon(device_dir, "pwm1", |duty| {
        // A duty above the 0–255 hwmon contract is malformed → `None`
        // (never fabricated); 255 maps to exactly 100%.
        let duty = u8::try_from(duty).ok()?;
        Some((duty as u32 * 100 / 255) as u8)
    })
}

/// Parse the active (`*`-marked) line of a `pp_dpm_sclk` state table:
/// `* 2: 2300Mhz` → `2300`. Unmarked or malformed lines never match.
fn parse_active_sclk(table: &str) -> Option<u32> {
    table.lines().find_map(|line| {
        let spec = line.strip_prefix('*')?.trim_start();
        let mhz = spec.split(':').nth(1)?.trim_start();
        let digits: String = mhz.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three amdgpu files every sampled card must expose (CG2 fixtures).
    const AMDCARD_FILES: &[(&str, &str)] = &[
        ("gpu_busy_percent", "42\n"),
        ("mem_info_vram_used", "1024\n"),
        ("mem_info_vram_total", "8192\n"),
    ];

    /// Unique temp DRM root per fixture test (parallel-safe: pid + counter).
    struct FixtureRoot(PathBuf);

    impl FixtureRoot {
        fn new(tag: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let mut path = std::env::temp_dir();
            path.push(format!(
                "ott_gpu_fixture_{}_{}_{})",
                tag,
                std::process::id(),
                COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create fixture root");
            Self(path)
        }

        /// Create one `card<N>` entry with a `device/` directory holding
        /// `files` (file name → contents); returns the `device/` path.
        fn card(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
            let device = self.0.join(name).join("device");
            fs::create_dir_all(&device).expect("create card device dir");
            for (file, content) in files {
                fs::write(device.join(file), content).expect("write sysfs file");
            }
            device
        }
    }

    impl Drop for FixtureRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// CG2 card selection: connector-style names, cards without the
    /// amdgpu signature (the nvidia DRM device on a dual-GPU host) and
    /// cards that cannot sample are all skipped, and a multi-card host
    /// resolves the lowest card *number* (`card2` over `card10` — lexicon
    /// order would invert). The winner samples end-to-end.
    #[test]
    fn amd_probe_skips_foreign_cards_and_sorts_numerically() {
        let root = FixtureRoot::new("select");
        root.card("card0", &[]); // empty device dir → no amdgpu signature
        root.card("card4", &[("mem_info_vram_used", "1\n")]); // nvidia-style
        root.card("card1-DP-1", AMDCARD_FILES); // connector-style name
        root.card("card3", &[("gpu_busy_percent", "7\n")]); // cannot sample
        root.card("card10", AMDCARD_FILES);
        let winner = root.card("card2", AMDCARD_FILES);

        let gpu = AmdSysfsGpu::probe_from(&root.0).expect("amdgpu card answers");
        assert_eq!(gpu.device_dir, winner);
        let snapshot = gpu.sample().expect("winner samples cleanly");
        assert_eq!(snapshot.gpu_usage, 42.0);
        assert_eq!(snapshot.vram_used_bytes, 1024);
        assert_eq!(snapshot.vram_total_bytes, 8192);
    }

    /// CG2 sample reads: every one of the three files must parse; a
    /// missing or unparsable file degrades to `None` (never stale, never
    /// fabricated). An unreadable root (no sysfs at all) is also `None`.
    #[test]
    fn amd_snapshot_requires_all_three_files() {
        let root = FixtureRoot::new("sample");
        let partial = root.card(
            "card1",
            &[("gpu_busy_percent", "42\n"), ("mem_info_vram_used", "1\n")],
        );
        assert!(read_snapshot(&partial).is_none(), "missing VRAM total");
        let junk = root.card(
            "card2",
            &[
                ("gpu_busy_percent", "abc\n"),
                ("mem_info_vram_used", "1\n"),
                ("mem_info_vram_total", "8\n"),
            ],
        );
        assert!(read_snapshot(&junk).is_none(), "unparsable busy percent");
        assert!(
            read_snapshot(Path::new("/nonexistent/drm/card1/device")).is_none(),
            "unreadable root"
        );
    }

    /// GS1: the four strip-v1 sensors populate from a well-equipped card
    /// (hwmon temp/power/fan + the DPM sclk table — values mirror the
    /// strip_a/v1 reference scenario) and every optional reading degrades
    /// to `None` independently when its file is missing. A malformed fan
    /// duty above the 0–255 hwmon contract also degrades to `None`.
    #[test]
    fn amd_optional_sensors_populate_and_degrade() {
        let root = FixtureRoot::new("sensors");
        let device = root.card(
            "card1",
            &[
                ("gpu_busy_percent", "42\n"),
                ("mem_info_vram_used", "1024\n"),
                ("mem_info_vram_total", "8192\n"),
                ("pp_dpm_sclk", " 0: 300Mhz\n* 2: 1665Mhz\n 3: 2400Mhz\n"),
            ],
        );
        // hwmon sensors live under the card's `hwmon/hwmon0/` chips.
        let hwmon = device.join("hwmon").join("hwmon0");
        fs::create_dir_all(&hwmon).expect("create hwmon dir");
        fs::write(hwmon.join("temp1_input"), "91000\n").expect("write temp");
        fs::write(hwmon.join("power1_average"), "244000000\n").expect("write power");
        fs::write(hwmon.join("pwm1"), "199\n").expect("write pwm");

        let gpu = AmdSysfsGpu::probe_from(&root.0).expect("card answers");
        let snapshot = gpu.sample().expect("card samples cleanly");
        assert_eq!(snapshot.gpu_usage, 42.0);
        assert!((snapshot.temperature_c.expect("temp1_input") - 91.0).abs() < 1e-3);
        assert!((snapshot.power_watts.expect("power1_average") - 244.0).abs() < 1e-3);
        assert_eq!(snapshot.core_clock_mhz, Some(1665));
        assert_eq!(snapshot.fan_percent, Some(78)); // 199/255 ≈ 78%

        // A bare card (core files only) samples with every sensor None.
        let bare = FixtureRoot::new("bare");
        bare.card("card1", AMDCARD_FILES);
        let snapshot = AmdSysfsGpu::probe_from(&bare.0)
            .expect("bare card answers")
            .sample()
            .expect("bare card samples cleanly");
        assert_eq!(snapshot.gpu_usage, 42.0);
        assert_eq!(snapshot.temperature_c, None);
        assert_eq!(snapshot.power_watts, None);
        assert_eq!(snapshot.core_clock_mhz, None);
        assert_eq!(snapshot.fan_percent, None);

        // A malformed duty above the hwmon 0–255 contract degrades the
        // fan cell to `None` (never fabricated).
        let odd = FixtureRoot::new("odd");
        let odd_device = odd.card("card1", AMDCARD_FILES);
        let odd_hwmon = odd_device.join("hwmon").join("hwmon0");
        fs::create_dir_all(&odd_hwmon).expect("create hwmon dir");
        fs::write(odd_hwmon.join("pwm1"), "300\n").expect("write pwm");
        let snapshot = AmdSysfsGpu {
            device_dir: odd_device,
        }
        .sample()
        .expect("card samples cleanly");
        assert_eq!(snapshot.fan_percent, None);
    }

    /// GS1: the `pp_dpm_sclk` active-line parse — the `*`-marked line
    /// wins; an absent or malformed marker degrades to `None`.
    #[test]
    fn parse_active_sclk_picks_the_marked_line() {
        assert_eq!(parse_active_sclk("* 2: 2300Mhz\n 3: 2400Mhz\n"), Some(2300));
        assert_eq!(parse_active_sclk(" 0: 300Mhz\n* 1: 1665Mhz\n"), Some(1665));
        assert_eq!(parse_active_sclk(""), None);
        assert_eq!(parse_active_sclk(" 0: 300Mhz\n"), None, "no active line");
        assert_eq!(parse_active_sclk("* junk\n"), None, "malformed line");
    }

    /// CG2 Linux smoke: the amdgpu probe never panics; when a card answers,
    /// its sample is well-formed. Host-dependent — AMD-less hosts exercise
    /// the graceful `None` path.
    #[test]
    fn amd_probe_and_sample_smoke() {
        if let Some(gpu) = AmdSysfsGpu::probe() {
            let snapshot = gpu.sample().expect("present card samples cleanly");
            assert!(snapshot.vram_total_bytes > 0);
            assert!(snapshot.vram_used_bytes <= snapshot.vram_total_bytes);
            assert!((0.0..=100.0).contains(&snapshot.gpu_usage));
        }
    }
}
