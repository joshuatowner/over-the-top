//! S2: one-shot [`SystemInfoSnapshot`] — static system identity for the
//! System Info detail view.
//!
//! Zero UI deps and zero shell-spawning: every value comes from the
//! `sysinfo` crate's static APIs (which on Linux read `/etc/os-release`,
//! `uname`, `/proc/cpuinfo`, `/proc/uptime` and sysfs directly), the SI1
//! Tier B env/sysfs/procfs collectors in [`tier_b`], the F6b expansion
//! collectors in [`expand`], or the provider's already-initialized
//! `System`/`Disks` handles. Static fields are collected once per
//! [`SysinfoProvider`] and cached; the LIVE set — uptime, local IP, the
//! battery and the network trio (F6b §6) — is re-read on every
//! [`SysinfoProvider::system_info`] call.

use sysinfo::{DiskKind, Disks, System};

use crate::battery::{BatteryProvider, BatterySnapshot};
use crate::gpu::GpuSource;
use crate::sysinfo_provider::{logical_core_count, read_rated_max_freq_khz, SysinfoProvider};

// SI1: the zero-shell Tier B collectors (DESKTOP / BOOT MODE / BOARD / BIOS /
// GPU DRIVER / LOCAL IP) live in the focused sibling module.
mod tier_b;
// F6b: the ten expansion collectors (SYSTEM MODEL / CACHE / TIMEZONE / SHELL /
// TERMINAL / the LIVE network trio's pure resolvers) — same zero-shell,
// None-degrading discipline as `tier_b`.
mod expand;
// F6b: the Windows-only registry reader behind SYSTEM MODEL / TIMEZONE
// (raw advapi32 FFI — the `battery/win32.rs` pattern, zero new crates).
#[cfg(target_os = "windows")]
mod winreg;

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
    /// F6b — TIMEZONE row: the system zone (Debian `/etc/timezone` or the
    /// `/etc/localtime` `zoneinfo/` suffix; Windows `TimeZoneKeyName`),
    /// `$TZ` as the honest last rung; `None` when no source answers.
    pub timezone: Option<String>,
    /// F6b — SHELL row: the `$SHELL` basename on Unix, `%COMSPEC%` with
    /// the `.exe` extension stripped on Windows; `None` outside terminals.
    pub shell: Option<String>,
    /// F6b — TERMINAL row: the env ladder (`$TERM_PROGRAM` known map +
    /// pass-through, `$WT_SESSION`, `$TERMINAL_EMULATOR`, `$KITTY_WINDOW_ID`,
    /// `$ALACRITTY_*`); `None` outside terminals (desktop launch).
    pub terminal: Option<String>,
    /// SI1 Tier B — BOOT MODE row: `UEFI`/`LEGACY` from the
    /// `/sys/firmware/efi` sysfs probe; `None` without sysfs (container).
    pub boot_mode: Option<String>,
    /// SI1 Tier B — BOARD row: DMI board vendor + model (never serial/UUID);
    /// `None` when the DMI files are unreadable (root-only EACCES).
    pub board_vendor_model: Option<String>,
    /// SI1 Tier B — BIOS row: DMI BIOS version + ISO date
    /// (`N3A06APS · 2024-03-12`); `None` when unreadable.
    pub bios_version: Option<String>,
    /// F6b — SYSTEM MODEL row: DMI `sys_vendor` + `product_name` joined
    /// (Linux/Windows) or the `hw.model` identifier (macOS — the honest
    /// floor, never a marketing-name table); `None` when unreadable.
    pub system_model: Option<String>,
    /// CPU marketing name (the `/proc/cpuinfo` model name).
    pub cpu_brand: Option<String>,
    /// CPU architecture (e.g. `x86_64`).
    pub cpu_arch: Option<String>,
    /// Physical core count.
    pub physical_cores: Option<usize>,
    /// Logical core count.
    pub logical_cores: Option<usize>,
    /// F6b — CACHE row (L2 half): total shared L2 cache in bytes, summed
    /// across every unique sharing group of the Linux cache sysfs walk
    /// (big.LITTLE-honest); `None` without cache sysfs (VMs/containers) or
    /// on platforms the v1 collector does not cover (macOS/Windows).
    pub cpu_cache_l2_bytes: Option<u64>,
    /// F6b — CACHE row (L3 half): total shared L3 cache in bytes, same
    /// aggregation; `None` when the sysfs walk finds no L3.
    pub cpu_cache_l3_bytes: Option<u64>,
    /// Rated maximum CPU frequency in GHz (sysfs cpufreq, falling back to
    /// the current max frequency — same order as [`SysinfoProvider::sample`]).
    pub max_freq_ghz: Option<f32>,
    /// Total physical RAM in bytes.
    pub total_ram_bytes: u64,
    /// Total swap in bytes.
    pub total_swap_bytes: u64,
    /// F6b — BATTERY row: the platform battery snapshot
    /// ([`crate::battery::SystemBatteryProvider`]: sysfs /
    /// `GetSystemPowerStatus` / `IOPowerSources`), re-read per
    /// [`SysinfoProvider::system_info`] call (SoC drifts while the surface
    /// is open); hard `None` on desktops/VMs without an internal supply —
    /// the row omits itself (the E06 §4 auto-hide grammar).
    pub battery: Option<BatterySnapshot>,
    /// GPU marketing name (NVML GPU 0); `None` without an NVIDIA GPU or
    /// without the `nvml` feature.
    pub gpu_model: Option<String>,
    /// SI1 Tier B — GPU DRIVER row: sysfs driver name (`amdgpu`) or
    /// `NVIDIA <version>` from `/proc/driver/nvidia/version`; `None` when
    /// no DRM card0 driver link exists.
    pub gpu_driver: Option<String>,
    /// F6b — VRAM TOTAL row: one-shot `GpuSource::sample()` total
    /// framebuffer bytes (NVML `memory_info().total` / amdgpu
    /// `mem_info_vram_total`), filtered `> 0`; `None` without a GPU source.
    pub gpu_vram_total_bytes: Option<u64>,
    /// SI1 Tier B — DISPLAY row: `W × H` of the active viewport. Per the
    /// content spec this is a UI-layer read (egui viewport) and ott-core is
    /// UI-free, so the provider leaves it `None` and the shell fills it
    /// from the viewport at paint time.
    pub display_res: Option<String>,
    /// SI1 Tier B — LOCAL IP row: the no-packet UDP route lookup's
    /// `local_addr()` (first non-loopback match); re-read per
    /// [`SysinfoProvider::system_info`] call, honest on VPN toggle.
    pub local_ip: Option<String>,
    /// F6b — INTERFACE row: the egress interface name sysinfo reports
    /// (`enp6s0` / `Ethernet` / `Wi-Fi`) — default-route resolution over
    /// the provider's refreshed `Networks` handle, re-read per call (VPN
    /// toggle / dock changes move the egress interface).
    pub primary_interface: Option<String>,
    /// F6b — GATEWAY row: the IPv4 default-route gateway
    /// (`192.168.1.1`), Linux `/proc/net/route` + macOS `NET_RT_DUMP`;
    /// Windows deferred (v1 `None` → row omitted). Re-read per call.
    pub default_gateway: Option<String>,
    /// F6b — MAC row: the resolved primary interface's hardware address
    /// (lowercase colon hex); `None` for virtual interfaces without one
    /// (all-zero → unspecified). Local-only render, never transmitted.
    pub mac_address: Option<String>,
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
            timezone: None,
            shell: None,
            terminal: None,
            boot_mode: None,
            board_vendor_model: None,
            bios_version: None,
            system_model: None,
            cpu_brand: None,
            cpu_arch: None,
            physical_cores: None,
            logical_cores: None,
            cpu_cache_l2_bytes: None,
            cpu_cache_l3_bytes: None,
            max_freq_ghz: None,
            total_ram_bytes: 0,
            total_swap_bytes: 0,
            battery: None,
            gpu_model: None,
            gpu_driver: None,
            gpu_vram_total_bytes: None,
            display_res: None,
            local_ip: None,
            primary_interface: None,
            default_gateway: None,
            mac_address: None,
            disks: Vec::new(),
        }
    }
}

impl SysinfoProvider {
    /// S2: one-shot system identity snapshot for the System Info detail
    /// view.
    ///
    /// Static fields (OS, kernel, hostname, SI1 Tier B identity, F6b
    /// system identity, CPU identity + cache totals, RAM/swap totals, GPU
    /// model/driver/VRAM, disk inventory) are collected once on the first
    /// call and cached on the provider; the LIVE set —
    /// [`SystemInfoSnapshot::uptime_secs`], [`SystemInfoSnapshot::local_ip`],
    /// [`SystemInfoSnapshot::battery`] and the network trio
    /// (`primary_interface` / `default_gateway` / `mac_address`) — is
    /// re-read fresh on every call. Never panics: every unreadable source
    /// degrades to `None`/`0`.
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
        // F6b §6: the LIVE set — the battery + the network trio ride the
        // same per-call re-read (SoC drifts; VPN/dock toggles move the
        // egress interface while the surface is open). Desktops without an
        // internal supply degrade the battery to a hard `None` (row omit).
        snapshot.battery = crate::battery::SystemBatteryProvider.sample_battery();
        if let Ok(networks) = self.networks.as_mut() {
            networks.refresh(true);
            snapshot.default_gateway = crate::network::default_route_gateway();
            if let Some(iface) = expand::primary_interface(networks) {
                snapshot.mac_address = expand::mac_for_interface(networks, &iface);
                snapshot.primary_interface = Some(iface);
            }
        }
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
        // F6b: the L2/L3 cache totals (one sysfs walk) and the one-shot
        // GPU VRAM total ride the statics cache — both are machine
        // identity, never per-frame reads.
        let (cache_l2, cache_l3) = expand::cpu_cache_totals();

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
            // F6b statics: system identity (zone / shell / terminal) and
            // the SYSTEM MODEL pair — pure env/sysfs/registry reads.
            timezone: expand::timezone(),
            shell: expand::shell(),
            terminal: expand::terminal(),
            boot_mode: tier_b::boot_mode(),
            board_vendor_model: tier_b::board_vendor_model(),
            bios_version: tier_b::bios_version(),
            system_model: expand::system_model(),
            cpu_brand,
            cpu_arch: nonempty(Some(System::cpu_arch())),
            physical_cores: System::physical_core_count().ok().filter(|&n| n > 0),
            logical_cores: logical_cores
                .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get())),
            cpu_cache_l2_bytes: cache_l2,
            cpu_cache_l3_bytes: cache_l3,
            max_freq_ghz: rated_max_freq_ghz(current_max_mhz),
            total_ram_bytes: total_ram,
            total_swap_bytes: total_swap,
            battery: None, // LIVE — re-read per system_info() call
            gpu_model: self.gpu.as_ref().and_then(GpuSource::model),
            gpu_driver: tier_b::gpu_driver(),
            // F6b: one-shot `sample()` total (the NVML probe already runs
            // at construction; the statics cache makes it once-per-lifetime).
            gpu_vram_total_bytes: self
                .gpu
                .as_mut()
                .and_then(GpuSource::sample)
                .map(|sample| sample.vram_total_bytes)
                .filter(|&bytes| bytes > 0),
            // DISPLAY is the UI layer's viewport read (ott-core is UI-free);
            // LOCAL IP + the F6b LIVE set are re-read per call — all stay
            // None in the cache.
            display_res: None,
            local_ip: None,
            primary_interface: None,
            default_gateway: None,
            mac_address: None,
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
mod expand_tests;
#[cfg(test)]
mod tests;
