//! F6b §8.2: the deterministic mock [`SystemInfoSnapshot`] literal — the
//! sibling split that keeps [`super`] inside the 500-line budget. Static:
//! reading never advances any frame counter, and every value is fixed per
//! constructor (byte-stable across `new()`/`preseeded()`).

use super::MockTelemetryProvider;
use crate::battery::BatteryProvider;
use crate::sysinfo_snapshot::{DiskSummary, SystemInfoSnapshot};

/// F6b §8.2: the mock cache-hierarchy totals — the CACHE row's contract
/// values (4 MiB L2, 32 MiB L3 on the `ott-demo` machine).
const MOCK_CACHE_L2_BYTES: u64 = 4 * super::MIB;
const MOCK_CACHE_L3_BYTES: u64 = 32 * super::MIB;

impl MockTelemetryProvider {
    /// S2: deterministic, realistic one-shot system identity snapshot for
    /// tests and `--demo`. Static — reading it does not advance frames —
    /// and mirrors the fake machine implied by the other mock constants:
    /// an 8-core `OTT Mock Processor` at the rated 3.6 GHz, 16 GiB RAM +
    /// 4 GiB swap, an 8 GiB mock GPU, and the same two-disk inventory as
    /// [`mock_disk_partitions`](super::mock_disk_partitions). SI1 adds
    /// the content-spec §7 Tier B identity rows (DESKTOP/BOOT/BOARD/BIOS/
    /// GPU DRIVER/DISPLAY/LOCAL IP) matching the Alt 3 reference panel;
    /// M6 adds the `ott` user name the hero badge pairs into its
    /// Fastfetch-style `ott@ott-demo` banner; F6b §8.2 adds the ten
    /// expansion rows (SYSTEM MODEL / CACHE / TIMEZONE / SHELL /
    /// TERMINAL / BATTERY / VRAM TOTAL / INTERFACE / GATEWAY / MAC) at
    /// their deterministic contract values — `terminal` and the battery
    /// stay omitted on the desktop-launch default (the §5 omission
    /// grammar pinned in the snapshot art).
    pub fn system_info(&self) -> SystemInfoSnapshot {
        SystemInfoSnapshot {
            os_name: Some("Ott Linux".to_string()),
            os_version: Some("rolling (mock)".to_string()),
            kernel_version: Some("6.9.0-ott-mock".to_string()),
            hostname: Some("ott-demo".to_string()),
            username: Some("ott".to_string()),
            uptime_secs: Some(super::MOCK_UPTIME_SECS),
            desktop_session: Some("GNOME · WAYLAND".to_string()),
            timezone: Some("UTC".to_string()),
            shell: Some("zsh".to_string()),
            terminal: None,
            boot_mode: Some("UEFI".to_string()),
            board_vendor_model: Some("ASUS PRIME X670E-P WIFI".to_string()),
            bios_version: Some("N3A06APS · 2024-03-12".to_string()),
            system_model: Some("OTT Mock Workstation".to_string()),
            cpu_brand: Some("OTT Mock Processor @ 3.60GHz".to_string()),
            cpu_arch: Some("x86_64".to_string()),
            physical_cores: Some(super::MOCK_PHYSICAL_CORES),
            logical_cores: Some(super::MOCK_CORES),
            cpu_cache_l2_bytes: Some(MOCK_CACHE_L2_BYTES),
            cpu_cache_l3_bytes: Some(MOCK_CACHE_L3_BYTES),
            max_freq_ghz: Some(super::MOCK_MAX_FREQ_GHZ),
            total_ram_bytes: super::MOCK_TOTAL_BYTES,
            total_swap_bytes: super::MOCK_SWAP_TOTAL_BYTES,
            // F6b §8.2: the `with_battery` seam samples into the BATTERY
            // row (deterministic E06 §6 state); the desktop default keeps
            // the E06 §4 auto-hide `None`.
            battery: self
                .battery
                .clone()
                .and_then(|mut battery| battery.sample_battery()),
            gpu_model: Some("OTT Mock GPU 8G".to_string()),
            gpu_driver: Some("NVIDIA 550.54".to_string()),
            gpu_vram_total_bytes: Some(super::MOCK_VRAM_TOTAL_BYTES),
            display_res: Some("2560 × 1440".to_string()),
            local_ip: Some("192.168.1.42".to_string()),
            primary_interface: Some("enp6s0".to_string()),
            default_gateway: Some("192.168.1.1".to_string()),
            mac_address: Some("02:ab:cd:ef:01:42".to_string()),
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
}
