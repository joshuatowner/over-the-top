//! SA4/P2 line-budget split: the memory detail fill (formerly inline in
//! `mod.rs`). Linux derives `active` as `MemTotal - MemAvailable` (the
//! `free -h` / `btop` used reading — P2) and sums `Buffers + Cached +
//! SReclaimable` for buff/cache from `/proc/meminfo` — direct file I/O,
//! no shell commands. Off Linux (M1) `active` mirrors sysinfo's `used`
//! reading instead of staying a permanent `0` (the macOS/Windows
//! "0 / 36 GB" bug).

use crate::telemetry::MemorySnapshot;

/// Fill `active` and `buffcache` on Linux. P2: `active` = `MemTotal -
/// MemAvailable` — the used reading of `free -h` / `btop` / `htop` (the
/// old `Active(anon) + Active(file)` sum ignored `Inactive(anon)`
/// resident memory and under-reported by ~2.5x); `buffcache` =
/// `Buffers + Cached + SReclaimable`, the `free` buff/cache column.
/// `active` rides the sysinfo-derived fields (no file dependency); the
/// file read only feeds `buffcache`.
#[cfg(target_os = "linux")]
pub(super) fn fill_meminfo_detail(mem: &mut MemorySnapshot) {
    mem.active = active_from_available(mem.total, mem.available, mem.used);
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return;
    };
    mem.buffcache = buffcache_from_meminfo(&text);
}

/// P2: the pure Linux `active` mapping — `MemTotal - MemAvailable`, the
/// used reading of `free -h` / `btop` / `htop`. Falls back to sysinfo's
/// `used` when `available` reports nothing (a zeroed snapshot stays 0 —
/// never a fabricated reading). Cross-platform under `cfg(test)` so the
/// mapping is unit-tested on every host (loop rule 2).
#[cfg(any(test, target_os = "linux"))]
fn active_from_available(total: u64, available: u64, used: u64) -> u64 {
    if total > 0 && available > 0 {
        total.saturating_sub(available)
    } else {
        used
    }
}

/// P2: the pure `/proc/meminfo` buff/cache parse — `Buffers + Cached +
/// SReclaimable` summed and converted KiB → bytes (the `free` / `btop`
/// buff/cache column). Junk lines, missing keys and unparseable values
/// contribute nothing. Cross-platform under `cfg(test)`.
#[cfg(any(test, target_os = "linux"))]
fn buffcache_from_meminfo(text: &str) -> u64 {
    let mut kib = 0u64;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        if !matches!(key.trim(), "Buffers" | "Cached" | "SReclaimable") {
            continue;
        }
        kib += rest
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
    }
    kib * 1024
}

/// M1: the pure `active` mapping for platforms without `/proc/meminfo`
/// (macOS/Windows): `active` mirrors the OS-reported `used` RAM (Activity
/// Monitor / Task Manager semantics); only when `used` reports 0 despite
/// real total RAM does it fall back to `total - available`.
/// `saturating_sub` keeps the fallback from underflowing on a lying
/// `available`. Cross-platform under `cfg(test)` (so the mapping is
/// unit-tested on every host — loop rule 2) and in production only where
/// it is called (off Linux; dead code on the Linux lib build).
#[cfg(any(test, not(target_os = "linux")))]
pub(super) fn active_from_used(total: u64, used: u64, available: u64) -> u64 {
    if used > 0 {
        used
    } else if total > 0 {
        total.saturating_sub(available)
    } else {
        0
    }
}

/// Non-Linux platforms (macOS/Windows): no `/proc/meminfo` — M1 fix: `active`
/// mirrors sysinfo's `used` reading via [`active_from_used`] (fallback
/// `total - available` when `used` reports 0 despite real RAM), so the memory
/// widget renders real used/active RAM instead of a permanent `0 / total`.
/// `buffcache` stays 0 (the documented degradation: no unified buffer/cache
/// counter on these platforms — the honest `—`).
#[cfg(not(target_os = "linux"))]
pub(super) fn fill_meminfo_detail(mem: &mut MemorySnapshot) {
    mem.active = active_from_used(mem.total, mem.used, mem.available);
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    /// The normal macOS/Windows path: a real `used` reading mirrors straight
    /// into `active` (never the old permanent `0`).
    #[test]
    fn used_memory_mirrors_into_active() {
        assert_eq!(active_from_used(36 * GIB, 12 * GIB, 24 * GIB), 12 * GIB);
    }

    /// The sysinfo-lag path: `used == 0` with real total RAM falls back to
    /// `total - available`.
    #[test]
    fn zero_used_falls_back_to_total_minus_available() {
        assert_eq!(active_from_used(16 * GIB, 0, 5 * GIB), 11 * GIB);
    }

    /// The zeroed-snapshot path: no RAM reported at all stays 0 — never a
    /// fabricated reading.
    #[test]
    fn no_ram_reported_stays_zero() {
        assert_eq!(active_from_used(0, 0, 0), 0);
    }

    /// A lying `available` above `total` saturates to 0 — never underflows.
    #[test]
    fn available_above_total_saturates() {
        assert_eq!(active_from_used(8 * GIB, 0, 16 * GIB), 0);
    }

    /// `available == 0` with `used == 0` reports the full total (the honest
    /// `total - 0`), never 0.
    #[test]
    fn zero_available_reports_full_total() {
        assert_eq!(active_from_used(8 * GIB, 0, 0), 8 * GIB);
    }

    /// P2: the normal Linux path — `active` = `MemTotal - MemAvailable`
    /// (the `free -h` / `btop` used reading), regardless of `used`.
    #[test]
    fn linux_active_is_total_minus_available() {
        assert_eq!(
            active_from_available(64 * GIB, 20 * GIB, 44 * GIB),
            44 * GIB
        );
        assert_eq!(
            active_from_available(64 * GIB, 20 * GIB, 0),
            44 * GIB,
            "the mapping must not depend on `used`"
        );
    }

    /// P2: the degenerate path — `available` reports nothing: fall back
    /// to sysinfo's `used` reading.
    #[test]
    fn linux_zero_available_falls_back_to_used() {
        assert_eq!(active_from_available(16 * GIB, 0, 5 * GIB), 5 * GIB);
    }

    /// P2: the zeroed-snapshot path — no RAM reported at all stays 0.
    #[test]
    fn linux_no_ram_reported_stays_zero() {
        assert_eq!(active_from_available(0, 0, 0), 0);
    }

    /// P2: a lying `available` at or above `total` saturates to 0 — never
    /// underflows, never fabricates.
    #[test]
    fn linux_available_at_or_above_total_saturates() {
        assert_eq!(active_from_available(8 * GIB, 8 * GIB, 5 * GIB), 0);
        assert_eq!(active_from_available(8 * GIB, 16 * GIB, 5 * GIB), 0);
    }

    /// P2: the buff/cache parse sums `Buffers + Cached + SReclaimable`
    /// (KiB → bytes) — the `free` / `btop` column.
    #[test]
    fn buffcache_sums_buffers_cached_and_sreclaimable() {
        let text = "MemTotal:       65824080 kB\n\
                    Buffers:         12345 kB\n\
                    Cached:          80000 kB\n\
                    SReclaimable:     4321 kB\n\
                    SwapTotal:            0 kB\n";
        assert_eq!(buffcache_from_meminfo(text), (12345 + 80000 + 4321) * 1024);
    }

    /// P2: junk lines, missing keys and unparseable values never panic
    /// and contribute nothing.
    #[test]
    fn buffcache_parse_tolerates_junk() {
        assert_eq!(buffcache_from_meminfo(""), 0);
        assert_eq!(buffcache_from_meminfo("Cached: junk kB\n"), 0);
        assert_eq!(buffcache_from_meminfo("Active(anon): 999 kB\n"), 0);
    }

    /// P2: the Linux fill wires the mapping — `active` lands as
    /// `total - available` (the deliberately wrong `used` is ignored)
    /// and the real `/proc/meminfo` feeds a positive buff/cache.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_fill_wires_active_and_buffcache() {
        let mut mem = MemorySnapshot {
            total: 64 * GIB,
            used: 99 * GIB,
            available: 20 * GIB,
            active: 0,
            buffcache: 0,
            swap_total: 0,
            swap_used: 0,
        };
        fill_meminfo_detail(&mut mem);
        assert_eq!(mem.active, 44 * GIB, "active = total - available");
        assert!(mem.buffcache > 0, "the host meminfo must feed buff/cache");
    }

    /// The non-Linux fill wires the mapping into the snapshot (compiled +
    /// run on macOS/Windows; the mapping itself is pinned above on every
    /// host).
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn fill_meminfo_detail_sets_active_off_linux() {
        let mut mem = MemorySnapshot {
            total: 36 * GIB,
            used: 12 * GIB,
            available: 24 * GIB,
            active: 0,
            buffcache: 0,
            swap_total: 0,
            swap_used: 0,
        };
        fill_meminfo_detail(&mut mem);
        assert_eq!(mem.active, 12 * GIB);
        assert_eq!(mem.buffcache, 0, "buffcache stays 0 (honest degrade)");
    }
}
