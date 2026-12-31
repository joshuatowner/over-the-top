//! F6b: the expansion collectors for [`SystemInfoSnapshot`] — the
//! high-signal rows the v0.13.9 SysInfo polish adds (SYSTEM MODEL, CACHE,
//! TIMEZONE, SHELL, TERMINAL, plus the LIVE network trio's pure
//! resolvers), per `refactor/loops/v0139_fixes/SYSINFO_EXPANSION.md`.
//!
//! Same discipline as [`tier_b`]: zero shell, zero subprocess, zero root,
//! zero new crates — direct procfs/sysfs/registry/`sysctl`/env reads and
//! already-linked seams only; every value degrades to `None` (the row is
//! **omitted**, never a dead `Unavailable` placeholder), never fabricated.
//!
//! Each collector is a **pure resolver** over injected raw values
//! (fixture-tested on every OS in [`super::expand_tests`]) + a thin
//! target-gated reader. The BATTERY row reuses
//! [`crate::battery::SystemBatteryProvider`] and the VRAM TOTAL row the
//! provider's one-shot [`crate::gpu::GpuSource`] sample — both wired in
//! [`super`], not here.

// Off-Linux the pure cache aggregation has no production caller (the
// fixture tests are its only consumer) — the scoped allow keeps
// `clippy -D warnings` green without gating the helpers out of
// cross-platform test runs (the `battery/win32.rs` pattern).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::HashSet;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use sysinfo::Networks;

// F6b: the Windows registry reads live in the cfg-gated sibling module
// (raw advapi32 FFI — expand.rs stays cross-platform).
#[cfg(target_os = "windows")]
use super::winreg::reg_string;

/// F6b §4.1: SYSTEM MODEL — DMI `sys_vendor` + `product_name` joined
/// (Linux/Windows, the BOARD vendor+model grammar) or the `hw.model`
/// identifier (macOS — the honest floor; a marketing-name lookup table
/// would be fabrication). Privacy: never reads DMI serial/UUID files.
pub(super) fn system_model() -> Option<String> {
    #[cfg(target_os = "macos")]
    return join_parts(sysctl_string("hw.model").as_deref(), None);
    #[cfg(target_os = "windows")]
    {
        let vendor = reg_string(BIOS_KEY, "SystemManufacturer");
        let product = reg_string(BIOS_KEY, "SystemProductName");
        join_parts(vendor.as_deref(), product.as_deref())
    }
    #[cfg(target_os = "linux")]
    {
        let vendor = read_trimmed("/sys/class/dmi/id/sys_vendor");
        let product = read_trimmed("/sys/class/dmi/id/product_name");
        join_parts(vendor.as_deref(), product.as_deref())
    }
}

/// Pure resolver for [`system_model`]: the vendor+product pair joined
/// with a single space (blank-drop, single-part passthrough — a vendor
/// without a product still renders); both missing/blank → `None`.
pub(super) fn join_parts(vendor: Option<&str>, product: Option<&str>) -> Option<String> {
    let vendor = trim_part(vendor);
    let product = trim_part(product);
    match (vendor, product) {
        (Some(vendor), Some(product)) => Some(format!("{vendor} {product}")),
        (Some(vendor), None) => Some(vendor.to_string()),
        (None, Some(product)) => Some(product.to_string()),
        (None, None) => None,
    }
}

/// Trim + blank-drop one DMI/registry part.
fn trim_part(part: Option<&str>) -> Option<&str> {
    part.map(str::trim).filter(|s| !s.is_empty())
}

/// macOS `sysctl` string read (`hw.model` and friends): two-pass
/// (size, then fill) through `libc::sysctlbyname`; the kernel's trailing
/// NUL is stripped and a non-UTF8/blank result degrades to `None`.
#[cfg(target_os = "macos")]
fn sysctl_string(name: &str) -> Option<String> {
    let c_name = std::ffi::CString::new(name).ok()?;
    let mut len: libc::size_t = 0;
    let rc = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let rc = unsafe {
        libc::sysctlbyname(
            c_name.as_ptr(),
            buf.as_mut_ptr() as *mut libc::c_void,
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return None;
    }
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

/// `HKLM\HARDWARE\DESCRIPTION\System\BIOS` — the user-readable machine
/// identity pair (`SystemManufacturer` / `SystemProductName`).
#[cfg(target_os = "windows")]
const BIOS_KEY: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";

// ---------------------------------------------------------------------------
// F6b §4.2: CACHE (L2/L3) — the Linux cache-sysfs walk + the pure group
// aggregation. macOS (`hw.l*cachesize` semantics can't be pinned honestly
// without hardware verification — spec §4.2) and Windows
// (`GetLogicalProcessorInformationEx` raw-FFI) are documented v1
// deferrals: hard `(None, None)` → the row omits itself.
// ---------------------------------------------------------------------------

/// One cache instance as the sysfs `index*` directories report it
/// (`size` in the sysfs ABI's KiB).
pub(super) struct CacheEntry {
    pub(super) level: u32,
    pub(super) cache_type: char,
    pub(super) size_kib: u64,
    pub(super) shared_cpu_list: String,
}

/// F6b §4.2 public entry: `(L2, L3)` total bytes — the Linux walk on
/// Linux, hard `(None, None)` elsewhere (the deferrals above).
pub(super) fn cpu_cache_totals() -> (Option<u64>, Option<u64>) {
    #[cfg(target_os = "linux")]
    {
        aggregate_cache_totals(&read_cache_entries())
    }
    #[cfg(not(target_os = "linux"))]
    {
        (None, None)
    }
}

/// Pure aggregation over the walk's entries: unique
/// `(level, type, shared_cpu_list)` sharing groups summed per level. The
/// dedupe is what keeps honest totals — the kernel enumerates every
/// shared cache under each sharing CPU, so a 4-core cluster L2 appears
/// under four `cpu*/cache/index*` paths but counts once. Levels outside
/// 2/3 are ignored; a zero/absent total degrades to `None` (row omit,
/// never a fabricated zero). Heterogeneous (big.LITTLE) machines sum
/// honestly across their groups.
pub(super) fn aggregate_cache_totals(entries: &[CacheEntry]) -> (Option<u64>, Option<u64>) {
    let mut seen: HashSet<(u32, char, &str)> = HashSet::new();
    let mut l2 = 0u64;
    let mut l3 = 0u64;
    for entry in entries {
        if !matches!(entry.level, 2 | 3) {
            continue;
        }
        let key = (
            entry.level,
            entry.cache_type,
            entry.shared_cpu_list.as_str(),
        );
        if !seen.insert(key) {
            continue;
        }
        let bytes = entry.size_kib.saturating_mul(1024);
        if entry.level == 2 {
            l2 = l2.saturating_add(bytes);
        } else {
            l3 = l3.saturating_add(bytes);
        }
    }
    (positive(l2), positive(l3))
}

/// `Some(bytes)` for a positive total, `None` for zero (row omit).
fn positive(bytes: u64) -> Option<u64> {
    (bytes > 0).then_some(bytes)
}

/// The walk: every `/sys/devices/system/cpu/cpu*/cache/index*`
/// directory's `level`/`type`/`size`/`shared_cpu_list`. Directories that
/// are not CPU cache dirs (the `cpufreq`/`system` siblings) or malformed
/// entries degrade to skipped rows; no cache sysfs at all (VMs,
/// containers) yields an empty list → `(None, None)`.
#[cfg(target_os = "linux")]
fn read_cache_entries() -> Vec<CacheEntry> {
    let mut entries = Vec::new();
    let Ok(cpu_root) = fs::read_dir("/sys/devices/system/cpu") else {
        return entries;
    };
    for cpu in cpu_root.flatten() {
        let Ok(index_root) = fs::read_dir(cpu.path().join("cache")) else {
            continue;
        };
        for index in index_root.flatten() {
            if let Some(entry) = read_cache_entry(&index.path()) {
                entries.push(entry);
            }
        }
    }
    entries
}

/// One `index*` directory → [`CacheEntry`]; any missing/unparseable
/// field (`level` u32, `type` first char, `size` u64 KiB,
/// `shared_cpu_list` string) drops the whole entry (never half-read).
#[cfg(target_os = "linux")]
fn read_cache_entry(dir: &Path) -> Option<CacheEntry> {
    let level = read_trimmed(dir.join("level"))?.parse().ok()?;
    let cache_type = read_trimmed(dir.join("type"))?.chars().next()?;
    let size_kib = read_trimmed(dir.join("size"))?.parse().ok()?;
    let shared_cpu_list = read_trimmed(dir.join("shared_cpu_list"))?;
    Some(CacheEntry {
        level,
        cache_type,
        size_kib,
        shared_cpu_list,
    })
}

// ---------------------------------------------------------------------------
// F6b §4.4–§4.6: TIMEZONE / SHELL / TERMINAL — env + file/registry reads.
// ---------------------------------------------------------------------------

/// F6b §4.4: TIMEZONE — the system zone first (Debian-family
/// `/etc/timezone`, the `/etc/localtime` `zoneinfo/` suffix, or the
/// Windows `TimeZoneKeyName`), `$TZ` as the honest last rung (a set `$TZ`
/// overrides the system zone for the process — last, not first); `None`
/// when no source answers (a hard-linked `/etc/localtime` copy without a
/// `zoneinfo/` path degrades rather than parsing the tzfile — an
/// offset-from-file would be DST-ambiguous fabrication).
pub(super) fn timezone() -> Option<String> {
    system_timezone().or_else(|| {
        env::var("TZ")
            .ok()
            .as_deref()
            .map(str::trim)
            .filter(|tz| !tz.is_empty())
            .map(str::to_string)
    })
}

/// The system zone per OS: the Windows registry key, else the
/// Debian-family file, else the `localtime` symlink.
fn system_timezone() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        reg_string(TZ_KEY, "TimeZoneKeyName")
    }
    #[cfg(not(target_os = "windows"))]
    {
        read_trimmed("/etc/timezone").or_else(localtime_zone)
    }
}

/// `HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation` — the
/// Windows zone key name (verbatim pass-through: Windows zone names are
/// not IANA, and a mapping table would be fabrication).
#[cfg(target_os = "windows")]
const TZ_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation";

/// The `/etc/localtime` symlink target → the zone suffix (Linux + macOS;
/// both `zoneinfo/` roots — `/usr/share/zoneinfo` and macOS's
/// `/var/db/timezone/zoneinfo` — resolve through the same resolver).
#[cfg(not(target_os = "windows"))]
fn localtime_zone() -> Option<String> {
    let target = fs::read_link("/etc/localtime").ok()?;
    zone_from_localtime_target(&target.to_string_lossy())
}

/// Pure resolver for [`timezone`]: the path suffix after the last
/// `zoneinfo/` component (`/usr/share/zoneinfo/Europe/Berlin` →
/// `Europe/Berlin`); a target without a `zoneinfo/` component (the
/// hard-linked-copy case) degrades to `None`.
pub(super) fn zone_from_localtime_target(target: &str) -> Option<String> {
    let (_, zone) = target.rsplit_once("zoneinfo/")?;
    trim_part(Some(zone)).map(str::to_string)
}

/// F6b §4.5: SHELL — `$SHELL` → basename on Unix, `%COMSPEC%` → basename
/// with the `.exe` extension stripped on Windows (the default console
/// host, always present; PowerShell-default detection has no reliable
/// unprivileged source — rejected, documented). Unset → `None` (row
/// omitted); a `getpwuid` fallback is deferred (the env rung is the
/// zero-FFI floor).
pub(super) fn shell() -> Option<String> {
    #[cfg(target_os = "windows")]
    let raw = env::var("COMSPEC").ok();
    #[cfg(not(target_os = "windows"))]
    let raw = env::var("SHELL").ok();
    shell_name(raw.as_deref(), cfg!(target_os = "windows"))
}

/// Pure resolver for [`shell`]: the basename of the raw path (Windows
/// splits on both separators); on Windows the `.exe` extension is
/// stripped case-insensitively (`cmd.exe` → `cmd`). Blank → `None`.
pub(super) fn shell_name(raw: Option<&str>, windows: bool) -> Option<String> {
    let raw = trim_part(raw)?;
    // Windows splits on both separators; a closure pattern keeps the
    // separator set dynamic without an array-size mismatch.
    let base = raw
        .rsplit(|c| c == '/' || (windows && c == '\\'))
        .next()
        .unwrap_or(raw);
    let base = if windows {
        strip_exe_extension(base)
    } else {
        base
    };
    trim_part(Some(base)).map(str::to_string)
}

/// Case-insensitive `.exe` suffix strip (the pure half of [`shell_name`]).
pub(super) fn strip_exe_extension(base: &str) -> &str {
    if base.len() >= 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        &base[..base.len() - 4]
    } else {
        base
    }
}

// ---------------------------------------------------------------------------
// F6b §4.6: TERMINAL — the env ladder (presence/values only, first hit
// wins). `$TERM` alone is rejected as a source (tmux/screen mux it into
// noise); all rungs absent → `None` → the row omits itself (a
// desktop-launched HUD honestly shows no terminal row).
// ---------------------------------------------------------------------------

/// The six env rungs of the terminal ladder — a struct because six
/// positional args would blow the workspace's `too_many_arguments`
/// budget (threshold 5).
pub(super) struct TerminalEnv {
    pub term_program: Option<String>,
    pub wt_session: Option<String>,
    pub terminal_emulator: Option<String>,
    pub kitty_window_id: Option<String>,
    pub alacritty_window_id: Option<String>,
    pub alacritty_log: Option<String>,
}

/// F6b §4.6 public entry: the ladder over the live process env.
pub(super) fn terminal() -> Option<String> {
    let rung = |name: &str| env::var(name).ok().filter(|v| !v.trim().is_empty());
    terminal_from(&TerminalEnv {
        term_program: rung("TERM_PROGRAM"),
        wt_session: rung("WT_SESSION"),
        terminal_emulator: rung("TERMINAL_EMULATOR"),
        kitty_window_id: rung("KITTY_WINDOW_ID"),
        alacritty_window_id: rung("ALACRITTY_WINDOW_ID"),
        alacritty_log: rung("ALACRITTY_LOG"),
    })
}

/// Known `$TERM_PROGRAM` values → display names; any other non-blank
/// value passes through verbatim (it is what the environment reports —
/// honest, not guessed).
const TERM_PROGRAM_NAMES: [(&str, &str); 7] = [
    ("Apple_Terminal", "Terminal"),
    ("iTerm.app", "iTerm2"),
    ("vscode", "VS Code"),
    ("WezTerm", "WezTerm"),
    ("WarpTerminal", "Warp"),
    ("Hyper", "Hyper"),
    ("ghostty", "Ghostty"),
];

/// Pure resolver for [`terminal`]: the §4.6 ladder in order —
/// `$TERM_PROGRAM` (known map, else verbatim) outranks `$WT_SESSION`
/// (`Windows Terminal`), which outranks `$TERMINAL_EMULATOR` ==
/// `JetBrains-JediTerm` (`JetBrains`), which outranks `$KITTY_WINDOW_ID`
/// (`kitty`), which outranks `$ALACRITTY_*` (`Alacritty`); all
/// absent/blank → `None`.
pub(super) fn terminal_from(env_vars: &TerminalEnv) -> Option<String> {
    if let Some(program) = trim_part(env_vars.term_program.as_deref()) {
        return Some(
            TERM_PROGRAM_NAMES
                .iter()
                .find(|(key, _)| *key == program)
                .map_or(program, |(_, name)| *name)
                .to_string(),
        );
    }
    if env_vars
        .wt_session
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return Some("Windows Terminal".to_string());
    }
    if env_vars.terminal_emulator.as_deref() == Some("JetBrains-JediTerm") {
        return Some("JetBrains".to_string());
    }
    if env_vars
        .kitty_window_id
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return Some("kitty".to_string());
    }
    let alacritty = env_vars
        .alacritty_window_id
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
        || env_vars
            .alacritty_log
            .as_deref()
            .is_some_and(|v| !v.trim().is_empty());
    alacritty.then(|| "Alacritty".to_string())
}

// ---------------------------------------------------------------------------
// F6b §4.8/§4.10: the LIVE network trio's pure resolvers (the provider
// wires them per `system_info()` call — the interface name via the
// existing default-route resolution, the MAC from the resolved
// interface's sysinfo `NetworkData`).
// ---------------------------------------------------------------------------

/// F6b §4.8: INTERFACE — the egress interface name over the provider's
/// refreshed `Networks` handle (the same default-route resolution the
/// throughput sampler rides: Linux `/proc/net/route`, macOS `NET_RT_DUMP`,
/// fallback first non-loopback/non-virtual name-sorted).
pub(super) fn primary_interface(networks: &Networks) -> Option<String> {
    crate::network::resolve_default_interface(networks)
}

/// F6b §4.10: MAC — the resolved interface's hardware address as
/// lowercase colon hex; the all-zero (unspecified) virtual-interface
/// case degrades to `None` (row omitted). Privacy: the user's own egress
/// interface, rendered locally only, never transmitted or logged.
pub(super) fn mac_for_interface(networks: &Networks, interface: &str) -> Option<String> {
    let data = networks.get(OsStr::new(interface))?;
    format_mac(data.mac_address().0)
}

/// Pure resolver for [`mac_for_interface`]: six bytes → lowercase colon
/// hex (`02:ab:cd:ef:01:42`); the all-zero MAC is unspecified (tunnels,
/// virtual interfaces) → `None`.
pub(super) fn format_mac(bytes: [u8; 6]) -> Option<String> {
    if bytes == [0; 6] {
        return None;
    }
    let octets: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Some(octets.join(":"))
}

/// Read a sysfs/procfs file trimmed; `None` when missing, unreadable
/// (EACCES on root-only files) or blank (the `tier_b` pattern).
fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}
