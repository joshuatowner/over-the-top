//! M5 contract tests: the macOS static-clock CPU-speed detector
//! ([`super::macos::is_static_clock`]) — the pure rule pinned on every OS (the
//! `disk/macos_tests.rs` pattern). The live degrade only runs inside
//! `sample_speed` under `#[cfg(target_os = "macos")]`: a frozen static
//! reading degrades the `(avg, max)` pair to `(None, None)` (the widget's
//! existing unknown-frequency state) instead of pegging the speed arc.

use super::macos::is_static_clock;

/// Apple Silicon: sysinfo's IORegistry `pmgr`/`voltage-states5-sram`
/// fallback freezes the static rated P-core max (e.g. 3200 MHz on an M1
/// Pro) into every core — the all-identical reading is the static signal.
#[test]
fn frozen_rated_max_across_cores_is_static() {
    assert!(is_static_clock(&[3200; 10]));
}

/// Intel Mac: `hw.cpufrequency` returns a constant TSC-based value for
/// every core (the real core clock varies with turbo/thermal; the TSC
/// does not) — also a static reading, so the degrade covers it too.
#[test]
fn constant_tsc_frequency_is_static() {
    assert!(is_static_clock(&[2600; 8]));
}

/// A single-core macOS VM: one frozen scalar is trivially "all
/// identical" — still static (there is no per-core dynamic clock to read
/// through sysinfo's Apple path).
#[test]
fn single_frozen_scalar_is_static() {
    assert!(is_static_clock(&[3200]));
}

/// Differing readings are a live dynamic clock: pass through, never
/// degrade (structurally impossible via sysinfo's Apple path today, but
/// the detector stays honest if a future sysinfo ships real per-core
/// frequencies).
#[test]
fn differing_core_frequencies_pass_through_as_live() {
    assert!(!is_static_clock(&[2400, 3200]));
    assert!(!is_static_clock(&[3200, 2400, 3200]));
    assert!(!is_static_clock(&[2400, 2400, 2401]));
}

/// Zero readings are "unreadable core", never a clock signal: skipped,
/// so a mixed reading still decides on its positive values.
#[test]
fn zero_readings_are_skipped() {
    assert!(is_static_clock(&[0, 3200, 0, 3200]));
    assert!(!is_static_clock(&[0, 2400, 0, 3200]));
    assert!(is_static_clock(&[0, 0, 2600, 0]));
}

/// An empty or all-zero reading is NOT a static clock — the caller's
/// normal path already degrades that pair to `(None, None)` (nothing to
/// claim either way; the helper must not swallow the distinction).
#[test]
fn empty_or_all_zero_reading_is_not_static() {
    assert!(!is_static_clock(&[]));
    assert!(!is_static_clock(&[0, 0, 0]));
}

/// The detector is value-agnostic: whatever static scalar sysinfo froze
/// (rated max, TSC, or a unit variant — its brand check even misses
/// `M4`), the identical-reading signal is the static one.
#[test]
fn detection_is_value_agnostic() {
    assert!(is_static_clock(&[4_400_000; 4])); // unit-variant variant
    assert!(is_static_clock(&[1])); // implausible 1 MHz — still static
}
