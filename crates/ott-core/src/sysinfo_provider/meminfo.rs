//! SA4 line-budget split: the memory detail fill (formerly inline in
//! `mod.rs`). On Linux it parses `Active(anon)` + `Active(file)` for
//! active and `Buffers` + `Cached` for buff/cache from `/proc/meminfo` —
//! direct file I/O, no shell commands. Off Linux (M1) `active` mirrors
//! sysinfo's `used` reading instead of staying a permanent `0` (the
//! macOS/Windows "0 / 36 GB" bug).

use crate::telemetry::MemorySnapshot;

/// Fill `active` and `buffcache` from `/proc/meminfo` on Linux.
#[cfg(target_os = "linux")]
pub(super) fn fill_meminfo_detail(mem: &mut MemorySnapshot) {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return;
    };

    for line in text.lines() {
        if let Some((key, rest)) = line.split_once(':') {
            let key = key.trim();
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            match key {
                "Active(anon)" | "Active(file)" => mem.active += kb * 1024,
                "Buffers" | "Cached" => mem.buffcache += kb * 1024,
                _ => {}
            }
        }
    }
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
