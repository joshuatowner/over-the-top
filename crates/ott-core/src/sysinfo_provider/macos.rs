//! M5: the macOS static-clock CPU-speed degrade — the honest-degradation
//! rule for `SysinfoProvider::sample_speed` on Apple/Intel macOS.
//!
//! Root cause (pinned against the sysinfo 0.40.5 crate source,
//! `src/unix/apple/cpu.rs` + `src/unix/apple/macos/cpu.rs`, re-verified
//! 2026-12-30): macOS exposes **no unprivileged live CPU clock** —
//!
//! * `CpusWrapper::refresh` reads the frequency exactly once (at
//!   `init_cpus`) and the `got_cpu_frequency` latch then makes
//!   `refresh_cpu_frequency()` a no-op forever; the ONE scalar it reads
//!   is assigned to every core (`CpuInner::new(..., frequency, ...)`).
//! * `get_cpu_frequency` tries `sysctlbyname("hw.cpufrequency")` first —
//!   a constant TSC-based value on Intel, and an OID that **does not
//!   exist** on Apple Silicon (sysinfo issue #872 "hw.cpufrequency does
//!   not exist on Apple Silicon"; google/benchmark #1310 "No such file
//!   or directory"; Apple dev forums thread 671792). On M-series it
//!   falls back to the IORegistry `AppleARMIODevice` → `pmgr` →
//!   `voltage-states5-sram` rated-max read (psutil PR #2222 / macmon —
//!   the same source fastfetch documents), which is the **static rated
//!   P-core max MHz**, never a live clock (live frequency needs
//!   `sudo powermetrics`).
//!
//! Result: every core reports the same frozen scalar on every tick, so
//! `sample_speed` computed `avg == max` (`read_rated_max_freq_khz` is
//! Linux-only → `None` on macOS → the max falls back to the current max,
//! the same scalar) → `speed_fraction == 1.0` → the speed arc pegged at
//! 100% forever behind a frozen `"{x} GHz / {x} GHz"` label.
//!
//! The degrade below is pure (no FFI, no platform gates inside), so
//! Linux tests pin the rule; `sample_speed` calls it under
//! `#[cfg(target_os = "macos")]` only (the `disk/macos.rs` pattern): a
//! reading whose positive values are ALL identical is the frozen scalar
//! → DF7 keeps the honest half and degrades the fake half: `avg` stays
//! `None` (no live clock was ever read — the speed arc must never fake a
//! live fraction, let alone the `avg == max` 100% peg M5 first hid),
//! while the scalar itself rides on as `max_freq_ghz`, the rated-max
//! clock the host really exposes (the same value the SysInfo static
//! snapshot reports; the widget shows it as a bare `"{max} GHz"` run).
//! Differing readings pass through as live — structurally impossible via
//! sysinfo's Apple path, so the detector self-corrects if a future
//! sysinfo ever ships real per-core clocks. Never fabricates: the avg
//! degrades to the existing unknown state rather than claiming a live
//! speed that was never read.

// Off-macOS the pure detector has no production caller (the fixture
// tests are its only consumer) — the scoped allow keeps `clippy -D
// warnings` green without gating the helper out of cross-platform test
// runs (the `disk/macos.rs` pattern).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

/// M5: `true` when a per-core MHz reading is a **frozen static clock**
/// rather than a live dynamic frequency: at least one positive reading
/// AND every positive reading identical (the one scalar sysinfo's Apple
/// path assigns to every core — see the module doc).
///
/// Zero readings are "unreadable core", never a clock signal: they are
/// skipped, so a mixed reading still decides on its positive values. An
/// empty or all-zero reading is `false` — the caller's normal path
/// already degrades that pair to `(None, None)` (nothing to claim).
/// Value-agnostic: whatever static scalar sysinfo froze (rated max, TSC,
/// or a unit variant), the identical-reading signal is the static one.
pub(super) fn is_static_clock(freq_mhz: &[u64]) -> bool {
    let mut first: Option<u64> = None;
    for &mhz in freq_mhz {
        if mhz == 0 {
            continue;
        }
        if first.is_some_and(|prev| prev != mhz) {
            return false;
        }
        first = Some(mhz);
    }
    first.is_some()
}

/// M5/DF7: the static-clock degrade pair for `sample_speed` —
/// `Some((None, Some(rated_max_ghz)))` when the reading is a frozen
/// static clock (the detector's all-identical signal): the avg degrades
/// to `None` (no live clock was ever read, so the speed arc must never
/// fake a live fraction), while the frozen scalar rides on as the
/// honest rated max — the same value the SysInfo static snapshot
/// reports, MHz → GHz through the normal path's own conversion.
///
/// `None` when the reading is not static — it passes through as live
/// (structurally impossible via sysinfo's Apple path today, so the
/// detector self-corrects if a future sysinfo ships real per-core
/// clocks) — or carries no positive value at all (the caller's normal
/// path already degrades that pair to `(None, None)`; the helper must
/// not swallow the distinction). `is_static_clock` guarantees at least
/// one positive reading, so the rated max is always `Some` here.
pub(super) fn static_max_degrade(freq_mhz: &[u64]) -> Option<(Option<f32>, Option<f32>)> {
    if !is_static_clock(freq_mhz) {
        return None;
    }
    let rated_max_ghz = freq_mhz
        .iter()
        .copied()
        .filter(|&mhz| mhz > 0)
        .max()
        .map(|mhz| (mhz as f64 / 1000.0) as f32);
    Some((None, rated_max_ghz))
}
