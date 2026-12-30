//! M5/DF7 contract tests: the macOS static-clock CPU-speed detector
//! ([`super::macos::is_static_clock`]) + its degrade pair
//! ([`super::macos::static_max_degrade`]) — the pure rules pinned on every
//! OS (the `disk/macos_tests.rs` pattern). The live degrade only runs
//! inside `sample_speed` under `#[cfg(target_os = "macos")]`: a frozen
//! static reading keeps the honest rated max (`max = Some(scalar)`) while
//! the avg degrades to `None` (the widget's unknown-frequency state — no
//! fake live arc, never the `avg == max` 100% peg) instead of discarding
//! both halves like M5 did.

use super::macos::{is_static_clock, static_max_degrade};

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

/// DF7: the frozen scalar IS the rated max — Apple Silicon's 3200 MHz
/// `voltage-states5-sram` P-core max (and Intel's constant 2600 MHz TSC
/// base) degrade to `(None, Some(ghz))`: the avg stays `None` (no fake
/// live arc), the scalar rides on as the honest rated max in GHz — the
/// same value the SysInfo static snapshot reports.
#[test]
fn frozen_scalar_rides_on_as_the_rated_max() {
    assert_eq!(
        static_max_degrade(&[3200; 10]),
        Some((None, Some(3.2))),
        "Apple Silicon rated max preserved in GHz"
    );
    assert_eq!(
        static_max_degrade(&[2600; 8]),
        Some((None, Some(2.6))),
        "Intel TSC base preserved"
    );
    assert_eq!(
        static_max_degrade(&[3200]),
        Some((None, Some(3.2))),
        "a single frozen scalar is still the rated max"
    );
}

/// Zero readings are "unreadable core", never the clock: skipped when
/// picking the scalar, so a mixed reading still preserves the max; an
/// all-zero (or empty) reading is not static — the caller's normal path
/// already degrades that pair to `(None, None)`.
#[test]
fn zero_readings_never_become_the_rated_max() {
    assert_eq!(
        static_max_degrade(&[0, 3200, 0]),
        Some((None, Some(3.2))),
        "zeros skipped, scalar preserved"
    );
    assert_eq!(static_max_degrade(&[0, 0, 0]), None);
    assert_eq!(static_max_degrade(&[]), None);
}

/// A live (differing) reading passes through untouched — the degrade is
/// the static signal's alone (structurally impossible via sysinfo's
/// Apple path today; the helper self-corrects with future sysinfo).
#[test]
fn live_readings_pass_through_untouched() {
    assert_eq!(static_max_degrade(&[2400, 3200]), None);
    assert_eq!(static_max_degrade(&[3200, 2400, 3200]), None);
    assert_eq!(static_max_degrade(&[2400, 2400, 2401]), None);
}

/// The degrade is value-agnostic like the detector: a unit-variant
/// scalar (4 400 000 "MHz") rides on as-is, never second-guessed.
#[test]
fn degrade_is_value_agnostic() {
    assert_eq!(
        static_max_degrade(&[4_400_000; 4]),
        Some((None, Some(4400.0)))
    );
    assert_eq!(static_max_degrade(&[1]), Some((None, Some(0.001))));
}
