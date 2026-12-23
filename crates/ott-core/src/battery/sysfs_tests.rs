//! BA1 fixture-tree tests: real `std::fs` reads against hand-authored
//! `/sys/class/power_supply` trees (E06 §1 Option B field set). Every
//! test builds a unique temp root, writes plain-text sysfs files and
//! runs the real [`scan`] path end-to-end; the root is removed on drop.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::sysfs::scan;
use super::BatteryState;

/// Unique temp fixture root per test (parallel-safe: pid + counter).
struct FixtureRoot(PathBuf);

impl FixtureRoot {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut path = std::env::temp_dir();
        path.push(format!(
            "ott_battery_fixture_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create fixture root");
        Self(path)
    }

    /// Write one supply directory: `files` maps sysfs file name → contents;
    /// omitted keys are simply not created (defensive-read coverage).
    fn supply(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = self.0.join(name);
        fs::create_dir_all(&dir).expect("create supply dir");
        for (file, content) in files {
            fs::write(dir.join(file), content).expect("write sysfs file");
        }
        dir
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Desktop auto-hide (E06 §4): a root with only adapter/UPS/peripheral
/// supplies — `Mains`, `USB` power-delivery and `Wireless` pads, plus a
/// UPS mislabeled `type: Battery` — yields a hard `None`. Bluetooth
/// peripheral cells never reach `power_supply` at all (HID channel), so
/// there is nothing to filter for them.
#[test]
fn desktop_root_yields_hard_none() {
    let root = FixtureRoot::new("desktop");
    root.supply("AC", &[("type", "Mains\n"), ("online", "1\n")]);
    root.supply("ACAD", &[("type", "Mains\n")]);
    root.supply("USB_TYPE_C", &[("type", "USB\n")]);
    root.supply("Wireless", &[("type", "Wireless\n")]);
    // Second filter layer: adapter-ish names are dropped even when a
    // driver mislabels the supply type.
    root.supply(
        "UPS0",
        &[("type", "Battery\n"), ("status", "Discharging\n")],
    );
    assert!(scan(&root.0).is_none());
    // Unreadable root (no sysfs at all — container/chroot) also degrades
    // to `None`, never a panic.
    assert!(scan(Path::new("/nonexistent/power_supply")).is_none());
}

/// Single energy-family pack: the full r2 discharging header reads
/// exactly (46 %, −14.2 W, 3h 05m, 94 % health, 212 cycles).
#[test]
fn fixture_energy_family_pack() {
    let root = FixtureRoot::new("energy");
    root.supply(
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("status", "Discharging\n"),
            ("energy_now", "23000000\n"),
            ("energy_full", "50000000\n"),
            ("energy_full_design", "53000000\n"),
            ("power_now", "-14200000\n"),
            ("time_to_empty_now", "11100\n"),
            ("cycle_count", "212\n"),
        ],
    );
    let snap = scan(&root.0).expect("battery pack");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.power_w, Some(-14.2));
    assert_eq!(snap.state, BatteryState::Discharging);
    assert_eq!(snap.time_to_empty_s, Some(11_100));
    assert_eq!(snap.health_pct, Some(94));
    assert_eq!(snap.cycle_count, Some(212));
}

/// Charge-family fallback + `capacity` must not override a derived pair;
/// I×V power fallback normalizes the driver's sign convention to the r2
/// convention (negative while discharging).
#[test]
fn fixture_charge_family_and_iv_power() {
    let root = FixtureRoot::new("charge");
    root.supply(
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("status", "Discharging\n"),
            ("charge_now", "2300000\n"),
            ("charge_full", "5000000\n"),
            ("capacity", "99\n"), // stale driver attr — ignored vs derived 46 %
            ("current_now", "1000000\n"),
            ("voltage_now", "14200000\n"),
        ],
    );
    let snap = scan(&root.0).expect("battery pack");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.power_w, Some(-14.2)); // |1 A × 14.2 V|, sign from status
}

/// Multi-battery slices aggregate (Σnow/Σfull = 40 %) with the charging
/// state winning priority and the max positive `time_to_full_now`.
#[test]
fn fixture_multi_pack_slices() {
    let root = FixtureRoot::new("slices");
    root.supply(
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("status", "Charging\n"),
            ("energy_now", "30000000\n"),
            ("energy_full", "60000000\n"),
            ("time_to_full_now", "6120\n"),
        ],
    );
    root.supply(
        "BAT1",
        &[
            ("type", "Battery\n"),
            ("status", "Discharging\n"),
            ("energy_now", "10000000\n"),
            ("energy_full", "40000000\n"),
        ],
    );
    let snap = scan(&root.0).expect("battery packs");
    assert_eq!(snap.soc_pct, 40);
    assert_eq!(snap.state, BatteryState::Charging);
    assert_eq!(snap.time_to_full_s, Some(6_120));
    assert_eq!(snap.power_w, None); // no magnitude source at Charging
}

/// Missing `type` file falls back to the `BAT*`/`CMB*` name prefix; a
/// `CMB` converter battery counts, adapter names still do not.
#[test]
fn fixture_type_missing_name_fallback() {
    let root = FixtureRoot::new("fallback");
    root.supply(
        "CMB0", // no type file — battery name prefix keeps it
        &[
            ("status", "Discharging\n"),
            ("charge_now", "1200\n"),
            ("charge_full", "5000\n"),
        ],
    );
    root.supply("ACX", &[("status", "Discharging\n")]); // no type, adapter name
    let snap = scan(&root.0).expect("CMB pack kept");
    assert_eq!(snap.soc_pct, 24); // 1200/5000
}

/// Garbage/edge sysfs contents degrade gracefully: an unparsable
/// `energy_now` kills the derived pair (→ `capacity` mean fallback), a
/// negative `cycle_count`/`time_to_*` reads as absent, and a pack with
/// neither pair nor capacity hides the whole snapshot.
#[test]
fn fixture_garbage_degrades_gracefully() {
    let root = FixtureRoot::new("garbage");
    root.supply(
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("status", "Discharging\n"),
            ("energy_now", "not-a-number\n"),
            ("energy_full", "50000000\n"),
            ("capacity", "61\n"),
            ("cycle_count", "-1\n"),      // driver error sentinel → absent
            ("time_to_empty_now", "0\n"), // 0 = unknown → gated out
        ],
    );
    let snap = scan(&root.0).expect("capacity fallback");
    assert_eq!(snap.soc_pct, 61);
    assert_eq!(snap.cycle_count, None);
    assert_eq!(snap.time_to_empty_s, None);

    // No pair, no capacity → unreadable battery hides entirely.
    let root2 = FixtureRoot::new("garbage2");
    root2.supply(
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("status", "Discharging\n"),
            ("energy_now", "-1\n"),
        ],
    );
    assert!(scan(&root2.0).is_none());
}
