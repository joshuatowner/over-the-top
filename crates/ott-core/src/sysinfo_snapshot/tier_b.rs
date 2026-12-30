//! SI1: zero-shell Tier B collectors for [`SystemInfoSnapshot`] — the
//! content-spec §3.1/§3.4 identity rows (DESKTOP, BOOT MODE, BOARD, BIOS,
//! GPU DRIVER, LOCAL IP) sourced from pure `std::env`, sysfs, procfs and a
//! no-packet UDP route lookup: no subprocess, no root, no new crates.
//!
//! Every source degrades to `None` (the ledger's "Unavailable" placeholder)
//! when unreadable — EACCES on root-only DMI files, containers without
//! sysfs, headless/SSH sessions, offline hosts.
//!
//! `display_res` deliberately has **no** collector here: per content-spec
//! §3.4 it is the UI layer's egui viewport read, and ott-core is UI-free —
//! the provider leaves the field `None` and the shell fills it at paint
//! time. Privacy rule: the BOARD/BIOS collectors never touch DMI
//! serial/UUID files.

use std::env;
use std::fs;
use std::net::{IpAddr, UdpSocket};
use std::path::Path;

/// DESKTOP row: `$XDG_CURRENT_DESKTOP` (fallback `$DESKTOP_SESSION`) joined
/// with `$XDG_SESSION_TYPE` (fallback ladder: `$WAYLAND_DISPLAY` →
/// `WAYLAND`, else `$DISPLAY` → `X11`); headless/SSH/console degrade the
/// whole row to `None`.
pub(super) fn desktop_session() -> Option<String> {
    let de = env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .or_else(|| env::var("DESKTOP_SESSION").ok());
    desktop_session_from(de.as_deref(), session_type().as_deref())
}

/// `$XDG_SESSION_TYPE` first; the `$WAYLAND_DISPLAY`/`$DISPLAY` fallbacks
/// second. Values stay raw (lowercase as exported) — [`desktop_session_from`]
/// normalizes the display casing.
fn session_type() -> Option<String> {
    if let Ok(t) = env::var("XDG_SESSION_TYPE") {
        if !t.trim().is_empty() {
            return Some(t);
        }
    }
    if env::var("WAYLAND_DISPLAY").is_ok() {
        return Some("wayland".to_string());
    }
    if env::var("DISPLAY").is_ok() {
        return Some("x11".to_string());
    }
    None
}

/// Pure resolver for [`desktop_session`] (unit-testable without touching
/// the process env): DE name + session type → `DE · TYPE`, `None` when
/// either side is missing or blank.
fn desktop_session_from(de: Option<&str>, session_type: Option<&str>) -> Option<String> {
    let de = de.map(str::trim).filter(|s| !s.is_empty())?;
    let session_type = session_type.map(str::trim).filter(|s| !s.is_empty())?;
    Some(format!("{de} · {}", session_type.to_uppercase()))
}

/// BOOT MODE row: `/sys/firmware/efi` present → `UEFI`; sysfs mounted
/// without it → `LEGACY`; no sysfs at all (container/chroot) → `None`.
pub(super) fn boot_mode() -> Option<String> {
    boot_mode_from(
        Path::new("/sys/firmware/efi").exists(),
        Path::new("/sys/firmware").exists(),
    )
    .map(str::to_string)
}

/// Pure resolver for [`boot_mode`]: the sysfs-presence argument is what
/// separates a real `LEGACY` boot from a container without sysfs.
fn boot_mode_from(efi: bool, sysfs: bool) -> Option<&'static str> {
    if efi {
        Some("UEFI")
    } else if sysfs {
        Some("LEGACY")
    } else {
        None
    }
}

/// BOARD row: DMI board vendor + model (`board_vendor` + `board_name`,
/// world-readable 0444 on major distros); `None` when either file is
/// missing or root-only (EACCES). Never reads serial/UUID (privacy).
pub(super) fn board_vendor_model() -> Option<String> {
    board_vendor_model_from(
        read_trimmed("/sys/class/dmi/id/board_vendor").as_deref(),
        read_trimmed("/sys/class/dmi/id/board_name").as_deref(),
    )
}

/// Pure resolver for [`board_vendor_model`]: both DMI parts are required —
/// a vendor without a model (or vice versa) degrades the whole row.
fn board_vendor_model_from(vendor: Option<&str>, name: Option<&str>) -> Option<String> {
    let vendor = vendor.map(str::trim).filter(|s| !s.is_empty())?;
    let name = name.map(str::trim).filter(|s| !s.is_empty())?;
    Some(format!("{vendor} {name}"))
}

/// BIOS row: DMI `bios_version` + `bios_date` (`YYYYMMDD` → ISO
/// `YYYY-MM-DD`); same permission caveat as BOARD. The version is the
/// required part — the date rides along (ISO-formatted) when readable.
pub(super) fn bios_version() -> Option<String> {
    bios_version_from(
        read_trimmed("/sys/class/dmi/id/bios_version").as_deref(),
        read_trimmed("/sys/class/dmi/id/bios_date").as_deref(),
    )
}

/// Pure resolver for [`bios_version`].
fn bios_version_from(version: Option<&str>, date: Option<&str>) -> Option<String> {
    let version = version.map(str::trim).filter(|s| !s.is_empty())?;
    match date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(date) => Some(format!("{version} · {}", format_dmi_date(date))),
        None => Some(version.to_string()),
    }
}

/// DMI dates arrive as `YYYYMMDD`; reformat to ISO `YYYY-MM-DD`. Any other
/// shape passes through unchanged (defensive — firmware layouts vary).
fn format_dmi_date(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if bytes.len() == 8 && bytes.iter().all(u8::is_ascii_digit) {
        format!("{}-{}-{}", &raw[0..4], &raw[4..6], &raw[6..8])
    } else {
        raw.to_string()
    }
}

/// GPU DRIVER row: the sysfs driver name behind `/sys/class/drm/card0`
/// (readlink → basename, e.g. `amdgpu`); NVIDIA gains the loaded-module
/// version from `/proc/driver/nvidia/version` (`NVIDIA 550.54`). Name-only
/// is the content spec's acceptable floor — no NVML extension needed.
pub(super) fn gpu_driver() -> Option<String> {
    let driver = fs::read_link("/sys/class/drm/card0/device/driver")
        .ok()
        .and_then(|link| link.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())?;
    let nvidia_version = fs::read_to_string("/proc/driver/nvidia/version").ok();
    gpu_driver_from(&driver, nvidia_version.as_deref())
}

/// Pure resolver for [`gpu_driver`]: the nvidia driver pairs with the
/// `/proc/driver/nvidia/version` module version when readable, every other
/// driver stays name-only (`amdgpu`, `i915`, …).
fn gpu_driver_from(driver: &str, nvidia_version_file: Option<&str>) -> Option<String> {
    if driver != "nvidia" {
        return Some(driver.to_string());
    }
    match nvidia_module_version(nvidia_version_file) {
        Some(version) => Some(format!("NVIDIA {version}")),
        None => Some("NVIDIA".to_string()),
    }
}

/// The loaded-module version from `/proc/driver/nvidia/version`'s first
/// line (`NVRM version: … Kernel Module  550.54  …`); `None` when the file
/// is unreadable or carries no digit-led token after `Module`.
fn nvidia_module_version(file: Option<&str>) -> Option<String> {
    let line = file?.lines().next()?;
    let mut tokens = line.split_whitespace();
    while let Some(token) = tokens.next() {
        if token == "Module" {
            let version = tokens.next()?;
            return version
                .starts_with(|c: char| c.is_ascii_digit())
                .then(|| version.to_string());
        }
    }
    None
}

/// USER name rung: `$USER` → `$LOGNAME` → `$USERNAME` (first non-blank
/// wins); `None` when no variable carries a name (containers, bare daemons)
/// — the honest `None` the SysInfo hero badge degrades its Fastfetch-style
/// `USER@HOST` line from. Pure `std::env`, zero new crates (the same Tier B
/// contract as DESKTOP); the display layer uppercases the raw value.
pub(super) fn username() -> Option<String> {
    username_from(
        env::var("USER").ok().as_deref(),
        env::var("LOGNAME").ok().as_deref(),
        env::var("USERNAME").ok().as_deref(),
    )
}

/// Pure resolver for [`username`]: the first non-blank of the three ladder
/// values wins; all missing/blank degrades to `None` (never fabricated).
fn username_from(
    user: Option<&str>,
    logname: Option<&str>,
    username: Option<&str>,
) -> Option<String> {
    [user, logname, username]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_string)
}

/// LOCAL IP row: the std UDP connect trick — bind an ephemeral socket,
/// `connect` to a public anycast address and read `local_addr()`. A UDP
/// `connect` sends **no packets** (it is a pure routing-table lookup), so
/// this stays zero-shell and zero-traffic, and re-read per
/// [`system_info`](super::SysinfoProvider::system_info) call keeps it
/// honest on VPN toggle. Multi-homed hosts get the kernel's first match;
/// offline hosts degrade to `None`.
pub(super) fn local_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Connecting picks the egress route without emitting a single packet;
    // `local_addr()` then reports the interface the kernel would use.
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() => Some(ip.to_string()),
        IpAddr::V6(ip) if !ip.is_loopback() => Some(ip.to_string()),
        _ => None,
    }
}

/// Read a sysfs/procfs file trimmed; `None` when missing, unreadable
/// (EACCES on root-only DMI files) or empty.
fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_session_joins_de_and_type() {
        assert_eq!(
            desktop_session_from(Some("GNOME"), Some("wayland")).as_deref(),
            Some("GNOME · WAYLAND")
        );
        assert_eq!(
            desktop_session_from(Some("KDE"), Some("x11")).as_deref(),
            Some("KDE · X11")
        );
    }

    #[test]
    fn desktop_session_degrades_when_either_side_is_missing() {
        assert_eq!(desktop_session_from(None, Some("wayland")), None);
        assert_eq!(desktop_session_from(Some("GNOME"), None), None);
        assert_eq!(desktop_session_from(Some("  "), Some("wayland")), None);
        assert_eq!(desktop_session_from(Some("GNOME"), Some("")), None);
    }

    #[test]
    fn boot_mode_ladder() {
        assert_eq!(boot_mode_from(true, true), Some("UEFI"));
        assert_eq!(boot_mode_from(false, true), Some("LEGACY"));
        // Container/chroot without sysfs: never a dead LEGACY row.
        assert_eq!(boot_mode_from(false, false), None);
    }

    #[test]
    fn board_requires_both_dmi_parts() {
        assert_eq!(
            board_vendor_model_from(Some("ASUS"), Some("PRIME X670E-P WIFI")).as_deref(),
            Some("ASUS PRIME X670E-P WIFI")
        );
        assert_eq!(board_vendor_model_from(Some("ASUS"), None), None);
        assert_eq!(board_vendor_model_from(None, Some("PRIME")), None);
        assert_eq!(board_vendor_model_from(Some(" "), Some("PRIME")), None);
    }

    #[test]
    fn bios_requires_version_and_reformats_date() {
        assert_eq!(
            bios_version_from(Some("N3A06APS"), Some("20240312")).as_deref(),
            Some("N3A06APS · 2024-03-12")
        );
        assert_eq!(
            bios_version_from(Some("N3A06APS"), None).as_deref(),
            Some("N3A06APS")
        );
        assert_eq!(bios_version_from(None, Some("20240312")), None);
        // Non-YYYYMMDD shapes pass through untouched.
        assert_eq!(
            bios_version_from(Some("V1"), Some("03/12/2024")).as_deref(),
            Some("V1 · 03/12/2024")
        );
    }

    #[test]
    fn format_dmi_date_passes_through_odd_shapes() {
        assert_eq!(format_dmi_date("20240312"), "2024-03-12");
        assert_eq!(format_dmi_date("2403"), "2403");
        assert_eq!(format_dmi_date("2024-03-12"), "2024-03-12");
    }

    #[test]
    fn gpu_driver_name_only_except_nvidia_version_bonus() {
        assert_eq!(gpu_driver_from("amdgpu", None).as_deref(), Some("amdgpu"));
        assert_eq!(gpu_driver_from("i915", None).as_deref(), Some("i915"));
        assert_eq!(
            gpu_driver_from(
                "nvidia",
                Some("NVRM version: NVIDIA UNIX x86_64 Kernel Module  550.54  Tue Oct  3 18:52:48 UTC 2023")
            )
            .as_deref(),
            Some("NVIDIA 550.54")
        );
        // Unreadable/garbage version file: name-only floor, never dead.
        assert_eq!(gpu_driver_from("nvidia", None).as_deref(), Some("NVIDIA"));
        assert_eq!(
            gpu_driver_from("nvidia", Some("garbage")).as_deref(),
            Some("NVIDIA")
        );
    }

    /// M6: the user-name ladder takes the first non-blank rung — `$USER`
    /// first, `$LOGNAME` then `$USERNAME` as fallbacks; blank/whitespace
    /// rungs are skipped, and an all-missing/all-blank ladder degrades to
    /// the honest `None` (the badge then shows the hostname alone).
    #[test]
    fn username_takes_the_first_non_blank_of_the_ladder() {
        assert_eq!(
            username_from(Some("joshua"), Some("jsmith"), None).as_deref(),
            Some("joshua")
        );
        assert_eq!(
            username_from(None, Some("jsmith"), None).as_deref(),
            Some("jsmith")
        );
        assert_eq!(
            username_from(None, None, Some("JSW7")).as_deref(),
            Some("JSW7")
        );
        // Blank/whitespace rungs are skipped, not taken.
        assert_eq!(
            username_from(Some("  "), Some("joshua"), None).as_deref(),
            Some("joshua")
        );
        assert_eq!(
            username_from(Some(""), None, Some("joshua")).as_deref(),
            Some("joshua")
        );
        // All missing/blank: the honest None (never a fabricated name).
        assert_eq!(username_from(None, None, None), None);
        assert_eq!(username_from(Some(" "), Some(""), None), None);
    }

    #[test]
    fn local_ip_is_none_or_a_parseable_address() {
        if let Some(ip) = local_ip() {
            assert!(ip.parse::<IpAddr>().is_ok(), "malformed local_ip {ip}");
        }
    }
}
