//! S2/F6b tests for [`SystemInfoSnapshot`]: the mock identity contract, the
//! trait-default degrade, the real-host smoke grammar (every F6b field
//! `None`-or-populated, never blank) and the statics-cache pin.

use super::*;
use crate::battery::MockBatteryProvider;
use crate::mock_provider::MockTelemetryProvider;
use crate::telemetry::SystemSnapshot;
use crate::TelemetryProvider;

/// S2: the mock identity is byte-stable across providers/constructors
/// (fixed constants, no frame state) and internally consistent with the
/// rest of the mock machine (8 logical cores, 3.6 GHz rated, 16 GiB RAM,
/// 4 GiB swap, the same two-disk inventory as `mock_disk_partitions`).
#[test]
fn mock_system_info_is_deterministic() {
    let a = MockTelemetryProvider::new();
    let b = MockTelemetryProvider::preseeded();
    assert_eq!(a.system_info(), b.system_info());

    let snap = a.system_info();
    assert_eq!(snap.os_name.as_deref(), Some("Ott Linux"));
    assert_eq!(snap.logical_cores, Some(8)); // MOCK_CORES
    assert_eq!(snap.physical_cores, Some(4)); // MOCK_PHYSICAL_CORES
    assert_eq!(snap.max_freq_ghz, Some(3.6)); // MOCK_MAX_FREQ_GHZ
    assert_eq!(snap.total_ram_bytes, 16 * 1024 * 1024 * 1024); // MOCK_TOTAL_BYTES
    assert_eq!(snap.total_swap_bytes, 4 * 1024 * 1024 * 1024); // MOCK_SWAP_TOTAL_BYTES
    assert_eq!(snap.disks.len(), 2);
    for d in &snap.disks {
        assert!(!d.name.is_empty() && !d.fs_type.is_empty());
        assert!(d.total_bytes > 0);
        assert!(d.kind.is_some());
    }
}

/// SI1: the mock's Tier B identity rows carry the exact content-spec §7
/// contract values (the Alt 3 reference panel rows).
#[test]
fn mock_system_info_tier_b_rows() {
    let snap = MockTelemetryProvider::new().system_info();
    assert_eq!(snap.desktop_session.as_deref(), Some("GNOME · WAYLAND"));
    assert_eq!(snap.boot_mode.as_deref(), Some("UEFI"));
    assert_eq!(
        snap.board_vendor_model.as_deref(),
        Some("ASUS PRIME X670E-P WIFI")
    );
    assert_eq!(snap.bios_version.as_deref(), Some("N3A06APS · 2024-03-12"));
    assert_eq!(snap.gpu_driver.as_deref(), Some("NVIDIA 550.54"));
    assert_eq!(snap.display_res.as_deref(), Some("2560 × 1440"));
    assert_eq!(snap.local_ip.as_deref(), Some("192.168.1.42"));
    // M6/DF11: the mock carries the user-name rung of the Fastfetch
    // pair — the badge renders `ott@ott-demo` from it + the hostname.
    assert_eq!(snap.username.as_deref(), Some("ott"));
}

/// F6b §8.2: the mock's expansion rows carry the deterministic contract
/// values (4/8-core mock machine, 8 GiB mock VRAM, the `ott@ott-demo`
/// naming pattern); the desktop-launch defaults keep `terminal` omitted
/// and the battery row absent (the §5 omission grammar pinned in the
/// snapshot art).
#[test]
fn mock_system_info_expansion_rows() {
    let snap = MockTelemetryProvider::new().system_info();
    assert_eq!(snap.system_model.as_deref(), Some("OTT Mock Workstation"));
    assert_eq!(snap.cpu_cache_l2_bytes, Some(4 * 1024 * 1024));
    assert_eq!(snap.cpu_cache_l3_bytes, Some(32 * 1024 * 1024));
    assert_eq!(snap.gpu_vram_total_bytes, Some(8 * 1024 * 1024 * 1024));
    assert!(snap.battery.is_none(), "desktop mock stays battery-free");
    assert_eq!(snap.timezone.as_deref(), Some("UTC"));
    assert_eq!(snap.shell.as_deref(), Some("zsh"));
    assert!(snap.terminal.is_none(), "desktop launch omits TERMINAL");
    assert_eq!(snap.primary_interface.as_deref(), Some("enp6s0"));
    assert_eq!(snap.default_gateway.as_deref(), Some("192.168.1.1"));
    assert_eq!(snap.mac_address.as_deref(), Some("02:ab:cd:ef:01:42"));
}

/// F6b §8.2: the `with_battery` seam samples the mock provider into the
/// snapshot's BATTERY row (deterministic E06 §6 state, frame-neutral).
#[test]
fn mock_system_info_battery_seam() {
    let provider = MockTelemetryProvider::new().with_battery(MockBatteryProvider::charging());
    let battery = provider
        .system_info()
        .battery
        .expect("with_battery seam samples a summary");
    assert_eq!(battery.soc_pct, 78);
    assert_eq!(battery.power_w, Some(34.0));
    // The default constructor keeps the desktop auto-hide `None`.
    assert!(MockTelemetryProvider::new().system_info().battery.is_none());
}

/// S2: `system_info` is static — reading it must not advance the mock
/// frame counter (the history ring keeps its own cadence).
#[test]
fn mock_system_info_does_not_advance_frames() {
    let m = MockTelemetryProvider::new();
    assert_eq!(m.frame(), 0);
    let _ = m.system_info();
    assert_eq!(m.frame(), 0);
}

/// S2: the trait default keeps providers without system identity clean —
/// an all-unavailable snapshot, never a panic.
#[test]
fn trait_default_system_info_is_unavailable() {
    struct NoIdentity;
    impl crate::TelemetryProvider for NoIdentity {
        fn sample(&mut self) -> SystemSnapshot {
            SystemSnapshot::zeroed()
        }
    }
    let mut provider = NoIdentity;
    let snap = provider.system_info();
    assert_eq!(snap, SystemInfoSnapshot::unavailable());
    assert!(snap.os_name.is_none() && snap.disks.is_empty());
    assert_eq!(snap.total_ram_bytes, 0);
}

/// S2 real smoke: non-empty OS/CPU/RAM identity on this host without
/// panicking; statics are collected lazily and cached on the provider.
#[test]
fn sysinfo_provider_system_info_smoke() {
    let mut provider = SysinfoProvider::new();
    assert!(
        provider.sysinfo_statics.is_none(),
        "statics are lazy until the first call"
    );
    let snap = provider.system_info();
    assert!(
        provider.sysinfo_statics.is_some(),
        "statics are cached after the first call"
    );

    assert!(snap.os_name.is_some_and(|s| !s.is_empty()), "OS name");
    assert!(snap.kernel_version.is_some(), "kernel version");
    assert!(snap.hostname.is_some(), "hostname");
    assert!(snap.cpu_arch.is_some_and(|s| !s.is_empty()), "CPU arch");
    assert!(snap.logical_cores.is_some_and(|n| n >= 1), "logical cores");
    assert!(snap.total_ram_bytes > 0, "total RAM");
    assert!(snap.uptime_secs.is_some(), "uptime");
}

/// SI1 Tier B + F6b: every string collector degrades gracefully on this
/// host — each field is `None` or a non-empty string, never blank, and the
/// UI-layer DISPLAY row stays `None` from the core.
#[test]
fn sysinfo_provider_tier_b_fields_never_blank() {
    let mut provider = SysinfoProvider::new();
    let snap = provider.system_info();
    for field in [
        snap.desktop_session.as_ref(),
        snap.timezone.as_ref(),
        snap.shell.as_ref(),
        snap.terminal.as_ref(),
        snap.boot_mode.as_ref(),
        snap.board_vendor_model.as_ref(),
        snap.bios_version.as_ref(),
        snap.system_model.as_ref(),
        snap.gpu_driver.as_ref(),
        snap.local_ip.as_ref(),
        snap.primary_interface.as_ref(),
        snap.default_gateway.as_ref(),
        snap.mac_address.as_ref(),
        snap.username.as_ref(),
    ] {
        assert!(
            field.is_none_or(|s| !s.is_empty()),
            "Tier B/F6b field rendered blank"
        );
    }
    assert!(snap.display_res.is_none(), "DISPLAY is a UI-layer read");
}

/// F6b: the numeric degrade grammar — cache/VRAM totals are `None` or
/// positive (never a fabricated zero), and the battery row is `None`
/// (desktop/VM) or a sane 0–100 % SoC.
#[test]
fn sysinfo_provider_numeric_degrade_grammar() {
    let mut provider = SysinfoProvider::new();
    let snap = provider.system_info();
    for bytes in [
        snap.cpu_cache_l2_bytes,
        snap.cpu_cache_l3_bytes,
        snap.gpu_vram_total_bytes,
    ] {
        assert!(
            bytes.is_none_or(|b| b > 0),
            "cache/VRAM total rendered zero"
        );
    }
    if let Some(battery) = &snap.battery {
        assert!(battery.soc_pct <= 100, "battery SoC out of range");
    }
}

/// S2: statics are cached — the second call reuses them and only
/// re-reads the LIVE set (uptime, local IP, battery, the network trio),
/// so every other field stays identical.
#[test]
fn sysinfo_system_info_caches_statics() {
    let mut provider = SysinfoProvider::new();
    let first = provider.system_info();
    let mut second = provider.system_info();
    // The LIVE fields are the only ones allowed to differ (re-read per
    // call, the uptime/local_ip precedent extended by F6b §6).
    second.uptime_secs = first.uptime_secs;
    second.local_ip = first.local_ip.clone();
    second.battery = first.battery.clone();
    second.primary_interface = first.primary_interface.clone();
    second.default_gateway = first.default_gateway.clone();
    second.mac_address = first.mac_address.clone();
    assert_eq!(first, second, "cached statics must be identical");
}
