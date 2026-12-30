//! S2: one-shot [`SystemInfoSnapshot`] — static system identity for the
//! System Info detail view.
//!
//! Zero UI deps and zero shell-spawning: every value comes from the
//! `sysinfo` crate's static APIs (which on Linux read `/etc/os-release`,
//! `uname`, `/proc/cpuinfo`, `/proc/uptime` and sysfs directly), the SI1
//! Tier B env/sysfs/procfs collectors in [`tier_b`], or the provider's
//! already-initialized `System`/`Disks` handles. Static fields are
//! collected once per [`SysinfoProvider`] and cached; only the uptime and
//! the local IP are re-read on every [`SysinfoProvider::system_info`] call.

use sysinfo::{DiskKind, Disks, System};

use crate::gpu::GpuSource;
use crate::sysinfo_provider::{logical_core_count, read_rated_max_freq_khz, SysinfoProvider};

// SI1: the zero-shell Tier B collectors (DESKTOP / BOOT MODE / BOARD / BIOS /
// GPU DRIVER / LOCAL IP) live in the focused sibling module.
mod tier_b;

/// One disk entry of a [`SystemInfoSnapshot`] inventory.
#[derive(Debug, Clone, PartialEq)]
pub struct DiskSummary {
    /// Device name with the `/dev/` prefix stripped (same convention as
    /// [`crate::PartitionInfo::label`]).
    pub name: String,
    /// Total capacity in bytes.
    pub total_bytes: u64,
    /// Filesystem type (e.g. `ext4`, `fuseblk`); empty when unknown.
    pub fs_type: String,
    /// `HDD` / `SSD` when sysinfo can classify the device, `None` otherwise.
    pub kind: Option<String>,
}

/// One-shot system identity snapshot (S2) for the System Info detail view.
///
/// Every field degrades gracefully: `Option`s fall back to `None` and totals
/// to `0` when a source is unreadable, so the UI can render its
/// "Unavailable" fallbacks without ever seeing a panic or a stale value.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemInfoSnapshot {
    /// OS name (e.g. `Ubuntu`, from `/etc/os-release`).
    pub os_name: Option<String>,
    /// OS version string.
    pub os_version: Option<String>,
    /// Kernel release (`uname`).
    pub kernel_version: Option<String>,
    /// Hostname.
    pub hostname: Option<String>,
    /// Logged-in user name (the `$USER` → `$LOGNAME` → `$USERNAME` ladder,
    /// collected by the SI1 Tier B env collectors); `None` when no variable
    /// carries a name — the honest degrade, never fabricated. Pairs with
    /// [`Self::hostname`] into the SysInfo hero badge's Fastfetch-style
    /// `USER@HOST` identity line.
    pub username: Option<String>,
    /// Uptime in seconds — re-read on every
    /// [`SysinfoProvider::system_info`] call (with [`Self::local_ip`]).
    pub uptime_secs: Option<u64>,
    /// SI1 Tier B — DESKTOP row: `DE · SESSION-TYPE` from
    /// `$XDG_CURRENT_DESKTOP`/`$DESKTOP_SESSION` + `$XDG_SESSION_TYPE`
    /// (Wayland/X11 fallbacks); `None` headless/SSH/console.
    pub desktop_session: Option<String>,
    /// SI1 Tier B — BOOT MODE row: `UEFI`/`LEGACY` from the
    /// `/sys/firmware/efi` sysfs probe; `None` without sysfs (container).
    pub boot_mode: Option<String>,
    /// SI1 Tier B — BOARD row: DMI board vendor + model (never serial/UUID);
    /// `None` when the DMI files are unreadable (root-only EACCES).
    pub board_vendor_model: Option<String>,
    /// SI1 Tier B — BIOS row: DMI BIOS version + ISO date
    /// (`N3A06APS · 2024-03-12`); `None` when unreadable.
    pub bios_version: Option<String>,
    /// CPU marketing name (the `/proc/cpuinfo` model name).
    pub cpu_brand: Option<String>,
    /// CPU architecture (e.g. `x86_64`).
    pub cpu_arch: Option<String>,
    /// Physical core count.
    pub physical_cores: Option<usize>,
    /// Logical core count.
    pub logical_cores: Option<usize>,
    /// Rated maximum CPU frequency in GHz (sysfs cpufreq, falling back to
    /// the current max frequency — same order as [`SysinfoProvider::sample`]).
    pub max_freq_ghz: Option<f32>,
    /// Total physical RAM in bytes.
    pub total_ram_bytes: u64,
    /// Total swap in bytes.
    pub total_swap_bytes: u64,
    /// GPU marketing name (NVML GPU 0); `None` without an NVIDIA GPU or
    /// without the `nvml` feature.
    pub gpu_model: Option<String>,
    /// SI1 Tier B — GPU DRIVER row: sysfs driver name (`amdgpu`) or
    /// `NVIDIA <version>` from `/proc/driver/nvidia/version`; `None` when
    /// no DRM card0 driver link exists.
    pub gpu_driver: Option<String>,
    /// SI1 Tier B — DISPLAY row: `W × H` of the active viewport. Per the
    /// content spec this is a UI-layer read (egui viewport) and ott-core is
    /// UI-free, so the provider leaves it `None` and the shell fills it
    /// from the viewport at paint time.
    pub display_res: Option<String>,
    /// SI1 Tier B — LOCAL IP row: the no-packet UDP route lookup's
    /// `local_addr()` (first non-loopback match); re-read per
    /// [`SysinfoProvider::system_info`] call, honest on VPN toggle.
    pub local_ip: Option<String>,
    /// Mounted-disk inventory, v1 `fsType || usage` filter applied (bare
    /// zero-usage devices without a filesystem are dropped).
    pub disks: Vec<DiskSummary>,
}

impl SystemInfoSnapshot {
    /// An all-unavailable snapshot: the [`crate::TelemetryProvider::system_info`]
    /// default, and the shape every unreadable field degrades to.
    pub fn unavailable() -> Self {
        Self {
            os_name: None,
            os_version: None,
            kernel_version: None,
            hostname: None,
            username: None,
            uptime_secs: None,
            desktop_session: None,
            boot_mode: None,
            board_vendor_model: None,
            bios_version: None,
            cpu_brand: None,
            cpu_arch: None,
            physical_cores: None,
            logical_cores: None,
            max_freq_ghz: None,
            total_ram_bytes: 0,
            total_swap_bytes: 0,
            gpu_model: None,
            gpu_driver: None,
            display_res: None,
            local_ip: None,
            disks: Vec::new(),
        }
    }
}

impl SysinfoProvider {
    /// S2: one-shot system identity snapshot for the System Info detail
    /// view.
    ///
    /// Static fields (OS, kernel, hostname, SI1 Tier B identity, CPU
    /// identity, RAM/swap totals, GPU model/driver, disk inventory) are
    /// collected once on the first call and cached on the provider; only
    /// [`SystemInfoSnapshot::uptime_secs`] and
    /// [`SystemInfoSnapshot::local_ip`] are re-read fresh on every call.
    /// Never panics: every unreadable source degrades to `None`/`0`.
    pub fn system_info(&mut self) -> SystemInfoSnapshot {
        if self.sysinfo_statics.is_none() {
            self.sysinfo_statics = Some(self.collect_statics());
        }
        let mut snapshot = self
            .sysinfo_statics
            .clone()
            .unwrap_or_else(SystemInfoSnapshot::unavailable);
        // Uptime + local IP are the non-cached fields: re-read them per call
        // (the UDP route lookup sends no packets — cheap and honest on VPN
        // toggle, content-spec §6).
        snapshot.uptime_secs = System::uptime().ok();
        snapshot.local_ip = tier_b::local_ip();
        snapshot
    }

    /// Collect the cached static portion of
    /// [`system_info`](Self::system_info) (uptime stays `None`).
    fn collect_statics(&mut self) -> SystemInfoSnapshot {
        // CPU identity, logical cores and RAM/swap totals ride the
        // provider's already-initialized System; a failed sysinfo init
        // degrades them to None/0 instead of failing the whole snapshot.
        let system = self.system.as_ref().ok();
        let (cpu_brand, logical_cores, current_max_mhz, total_ram, total_swap) = match system {
            Some(system) => {
                let brand = system
                    .cpus()
                    .first()
                    .map(|c| c.brand().trim().to_string())
                    .filter(|b| !b.is_empty());
                let max_mhz = system
                    .cpus()
                    .iter()
                    .map(|c| c.frequency())
                    .filter(|&f| f > 0)
                    .max();
                (
                    brand,
                    Some(logical_core_count(system)),
                    max_mhz,
                    system.total_memory(),
                    system.total_swap(),
                )
            }
            None => (None, None, None, 0, 0),
        };

        SystemInfoSnapshot {
            os_name: nonempty(System::name().ok()),
            os_version: nonempty(System::os_version().ok()),
            kernel_version: nonempty(System::kernel_version().ok()),
            hostname: nonempty(System::host_name().ok()),
            // SI1 Tier B: the env-ladder user name (the hero badge's
            // Fastfetch-style `USER@HOST` pair); static like the rest.
            username: tier_b::username(),
            uptime_secs: None, // re-read fresh on every system_info() call
            // SI1 Tier B statics (content-spec §6): env/sysfs/DMI identity,
            // collected once with the rest of the statics.
            desktop_session: tier_b::desktop_session(),
            boot_mode: tier_b::boot_mode(),
            board_vendor_model: tier_b::board_vendor_model(),
            bios_version: tier_b::bios_version(),
            cpu_brand,
            cpu_arch: nonempty(Some(System::cpu_arch())),
            physical_cores: System::physical_core_count().ok().filter(|&n| n > 0),
            logical_cores: logical_cores
                .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get())),
            max_freq_ghz: rated_max_freq_ghz(current_max_mhz),
            total_ram_bytes: total_ram,
            total_swap_bytes: total_swap,
            gpu_model: self.gpu.as_ref().and_then(GpuSource::model),
            gpu_driver: tier_b::gpu_driver(),
            // DISPLAY is the UI layer's viewport read (ott-core is UI-free);
            // LOCAL IP is re-read per call — both stay None in the cache.
            display_res: None,
            local_ip: None,
            disks: collect_disk_summaries(&mut self.disks),
        }
    }
}

/// Keep `Some(non-empty string)`, else `None` (graceful "Unavailable" fallback).
fn nonempty(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

/// Rated max frequency in GHz: sysfs `cpuinfo_max_freq` first (the v1
/// speed-arc denominator), falling back to the current max — the same
/// resolution order as [`SysinfoProvider::sample`].
fn rated_max_freq_ghz(current_max_mhz: Option<u64>) -> Option<f32> {
    read_rated_max_freq_khz()
        .map(|khz| (khz as f64 / 1_000_000.0) as f32)
        .or_else(|| current_max_mhz.map(|mhz| (mhz as f64 / 1000.0) as f32))
}

/// S2 disk inventory: refresh the provider's disk list and map every mounted
/// device to a [`DiskSummary`], applying the same v1 `fsType || usage`
/// filter as [`crate::build_partitions`] (drops bare optical drives and
/// other zero-usage devices without a filesystem).
fn collect_disk_summaries(disks: &mut Result<Disks, sysinfo::Error>) -> Vec<DiskSummary> {
    let Some(disks) = disks.as_mut().ok() else {
        return Vec::new();
    };
    disks.refresh(true);
    disks
        .iter()
        .filter(|d| !d.file_system().is_empty() || d.total_space() > 0)
        .map(|d| DiskSummary {
            name: d.name().to_string_lossy().into_owned(),
            total_bytes: d.total_space(),
            fs_type: d.file_system().to_string_lossy().into_owned(),
            kind: disk_kind_label(d.kind()),
        })
        .collect()
}

/// Map sysinfo's [`DiskKind`] to a display label; unknown types stay `None`.
fn disk_kind_label(kind: DiskKind) -> Option<String> {
    match kind {
        DiskKind::HDD => Some("HDD".to_string()),
        DiskKind::SSD => Some("SSD".to_string()),
        DiskKind::Unknown(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        // M6: the mock carries the user-name rung of the Fastfetch pair —
        // the badge renders `OTT@OTT-DEMO` from it + the mock hostname.
        assert_eq!(snap.username.as_deref(), Some("ott"));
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

        // SI1 Tier B: every collector degrades gracefully on this host —
        // each field is `None` or a non-empty string, never blank, and the
        // UI-layer DISPLAY row stays `None` from the core.
        for field in [
            snap.desktop_session.as_ref(),
            snap.boot_mode.as_ref(),
            snap.board_vendor_model.as_ref(),
            snap.bios_version.as_ref(),
            snap.gpu_driver.as_ref(),
            snap.local_ip.as_ref(),
            snap.username.as_ref(),
        ] {
            assert!(
                field.is_none_or(|s| !s.is_empty()),
                "Tier B field rendered blank"
            );
        }
        assert!(snap.display_res.is_none(), "DISPLAY is a UI-layer read");
    }

    /// S2: statics are cached — the second call reuses them and only
    /// re-reads the uptime + local IP (SI1), so every other field stays
    /// identical.
    #[test]
    fn sysinfo_system_info_caches_statics() {
        let mut provider = SysinfoProvider::new();
        let first = provider.system_info();
        let mut second = provider.system_info();
        second.uptime_secs = first.uptime_secs; // the two fields allowed to differ
        second.local_ip = first.local_ip.clone(); // (re-read per call, like uptime)
        assert_eq!(first, second, "cached statics must be identical");
    }
}
