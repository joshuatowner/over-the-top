//! DD3 fixture-tree tests for the NVMe hwmon temperature reader:
//! hand-authored `/sys/class/nvme` trees mirroring both the host-
//! verified kernel 7.3 direct layout (`nvme0/hwmon0/`) and the classic
//! nesting (`nvme1/hwmon/hwmon0/`), plus name/rejection/garbage
//! coverage and a guarded live-host smoke. Every test builds a unique
//! temp root; the root is removed on drop.

use std::fs;
use std::path::PathBuf;
// `Path` is used only by the Linux-gated smoke + its helpers (PK4).
#[cfg(target_os = "linux")]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::hwmon::{is_hwmon_device, temp_c_under};
// Live-host smoke import — the real-`/sys` smoke is Linux-only (PK4).
#[cfg(target_os = "linux")]
use super::NvmeHwmonTemp;

/// Unique temp fixture root per test (parallel-safe: pid + counter);
/// `root` stands in for `/sys/class/nvme`.
struct FixtureRoot {
    base: PathBuf,
    root: PathBuf,
}

impl FixtureRoot {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut base = std::env::temp_dir();
        base.push(format!(
            "ott_disksmart_fixture_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let root = base.join("nvme");
        fs::create_dir_all(&root).expect("create nvme class root");
        Self { base, root }
    }

    /// Write `<root>/<rel>` (nested paths on demand); omitted files are
    /// simply not written (defensive-read coverage).
    fn file(&self, rel: &str, content: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create attribute parent");
        }
        fs::write(&path, content).expect("write sysfs attribute");
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Host-verified kernel 7.3 direct layout: `nvme0/hwmon0/` with
/// `name=nvme` + `temp1_input` in millidegrees (the host reads 49850).
/// Whole-namespace and partition names both resolve to the controller
/// composite; whole degrees truncate.
#[test]
fn direct_layout_returns_composite_temp() {
    let fx = FixtureRoot::new("direct");
    fx.file("nvme0/hwmon0/name", "nvme\n");
    fx.file("nvme0/hwmon0/temp1_input", "49850\n");
    assert_eq!(temp_c_under(&fx.root, "nvme0n1"), Some(49));
    assert_eq!(temp_c_under(&fx.root, "nvme0n1p2"), Some(49));
}

/// Classic nesting: `<ctrl>/hwmon/hwmon<N>/`. The `hwmon/` container
/// itself never matches the `hwmon<N>` device test.
#[test]
fn classic_nested_hwmon_layout_also_resolves() {
    let fx = FixtureRoot::new("classic");
    fx.file("nvme1/hwmon/hwmon0/name", "nvme\n");
    fx.file("nvme1/hwmon/hwmon0/temp1_input", "38000\n");
    assert_eq!(temp_c_under(&fx.root, "nvme1n1"), Some(38));
}

/// Only hwmon devices claiming `name == nvme` count: a `coretemp`
/// neighbour is skipped even with a readable `temp1_input`, and a
/// mixed controller resolves through the nvme device.
#[test]
fn only_nvme_named_hwmon_devices_count() {
    let fx = FixtureRoot::new("mixed");
    fx.file("nvme0/hwmon0/name", "coretemp\n");
    fx.file("nvme0/hwmon0/temp1_input", "55000\n");
    assert_eq!(temp_c_under(&fx.root, "nvme0n1"), None);
    fx.file("nvme0/hwmon1/name", "nvme\n");
    fx.file("nvme0/hwmon1/temp1_input", "41000\n");
    assert_eq!(temp_c_under(&fx.root, "nvme0n1"), Some(41));
}

/// Deterministic order: with two nvme hwmon devices the first sorted
/// candidate with a readable temperature wins.
#[test]
fn deterministic_first_nvme_hwmon_wins() {
    let fx = FixtureRoot::new("deterministic");
    fx.file("nvme0/hwmon1/name", "nvme\n");
    fx.file("nvme0/hwmon1/temp1_input", "50000\n");
    fx.file("nvme0/hwmon0/name", "nvme\n");
    fx.file("nvme0/hwmon0/temp1_input", "40000\n");
    assert_eq!(temp_c_under(&fx.root, "nvme0n1"), Some(40));
}

/// Non-NVMe families, controller-only names, generic NVMe (`ng0n1`)
/// and malformed namespace tails are rejected; a missing controller
/// and an empty root degrade to `None`, never a panic.
#[test]
fn non_nvme_and_malformed_names_rejected() {
    let fx = FixtureRoot::new("reject");
    fx.file("nvme0/hwmon0/name", "nvme\n");
    fx.file("nvme0/hwmon0/temp1_input", "49850\n");
    for name in [
        "sda",
        "vda",
        "mmcblk0",
        "loop0",
        "",
        "nvme0",
        "ng0n1",
        "nvmeXn1",
        "nvme0n",
        "nvme0n1x",
        "nvme0n1p",
        "nvme0n1pQ",
        "nvme0c0w1",
        "nvme0nn1",
    ] {
        assert_eq!(temp_c_under(&fx.root, name), None, "must reject {name:?}");
    }
    assert_eq!(
        temp_c_under(&fx.root, "nvme9n1"),
        None,
        "missing controller"
    );
    let empty = FixtureRoot::new("empty");
    assert_eq!(temp_c_under(&empty.root, "nvme0n1"), None);
}

/// Garbage/edge `temp1_input` degrades per-field (E10 §5 rule 1):
/// non-numeric, empty, missing, negative and >u16 values → `None`;
/// `0` is a legitimate reading; surrounding whitespace trims.
#[test]
fn garbage_and_edge_temp_inputs_degrade() {
    let fx = FixtureRoot::new("garbage");
    fx.file("nvme0/hwmon0/name", "nvme\n");
    for (content, expected) in [
        ("abc\n", None),
        ("", None),
        ("-273500\n", None),
        ("99999999999999\n", None),
        ("0\n", Some(0)),
        ("  49850 \n", Some(49)),
    ] {
        fx.file("nvme0/hwmon0/temp1_input", content);
        assert_eq!(
            temp_c_under(&fx.root, "nvme0n1"),
            expected,
            "temp1_input {content:?}"
        );
    }
    // Missing temp1_input entirely (name-only hwmon dir).
    fs::remove_file(fx.root.join("nvme0/hwmon0/temp1_input")).unwrap();
    assert_eq!(temp_c_under(&fx.root, "nvme0n1"), None);
}

/// The hwmon device-name test: `hwmon<N>` with ≥1 digit; the classic
/// `hwmon/` container (empty suffix) and junk never match.
#[test]
fn hwmon_device_name_test() {
    assert!(is_hwmon_device("hwmon0"));
    assert!(is_hwmon_device("hwmon12"));
    assert!(!is_hwmon_device("hwmon"));
    assert!(!is_hwmon_device("hwmonx"));
    assert!(!is_hwmon_device("device"));
    assert!(!is_hwmon_device(""));
}

/// DD3 smoke on real hosts: the first NVMe controller exposing a
/// well-formed namespace **and** an nvme hwmon device yields the
/// composite temperature through the real `/sys/class/nvme` path
/// (skipped where the class dir is not mounted — containers/chroots).
#[cfg(target_os = "linux")]
#[test]
fn nvme_hwmon_smoke_on_real_hosts() {
    let root = Path::new("/sys/class/nvme");
    if !root.exists() {
        return;
    }
    let Ok(controllers) = fs::read_dir(root) else {
        return;
    };
    for entry in controllers.flatten() {
        let ctrl = entry.path();
        let namespace = format!("{}n1", entry.file_name().to_string_lossy());
        if !ctrl.join(&namespace).exists() || !exposes_nvme_hwmon(&ctrl) {
            continue;
        }
        // The hwmon ABI is world-readable: the composite must come back.
        assert!(
            NvmeHwmonTemp.temp_c(&namespace).is_some(),
            "{namespace}: hwmon composite temp must be readable"
        );
        return;
    }
}

/// Whether the controller directory exposes an hwmon device claiming
/// `name == nvme` (both layouts) — the name predicate is shared with
/// the reader, the scan itself is independent. Live-host-smoke-only
/// helper (Linux-gated with its caller — PK4).
#[cfg(target_os = "linux")]
fn exposes_nvme_hwmon(ctrl: &Path) -> bool {
    let Ok(entries) = fs::read_dir(ctrl) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "hwmon" {
            // Classic nesting: check the `hwmon<N>` children.
            return fs::read_dir(&path)
                .map(|children| {
                    children.flatten().any(|child| {
                        let child_name = child.file_name().to_string_lossy().into_owned();
                        is_hwmon_device(&child_name) && child_claims_nvme(&child.path())
                    })
                })
                .unwrap_or(false);
        }
        is_hwmon_device(&name) && child_claims_nvme(&path)
    })
}

/// hwmon `name` attribute == `nvme` (live-host-smoke-only helper,
/// Linux-gated with its caller — PK4).
#[cfg(target_os = "linux")]
fn child_claims_nvme(dir: &Path) -> bool {
    fs::read_to_string(dir.join("name"))
        .map(|value| value.trim() == "nvme")
        .unwrap_or(false)
}
