//! DD3: unprivileged NVMe composite temperature from hwmon sysfs
//! (E10 §3.1(c)).
//!
//! The kernel `nvme` hwmon driver (`drivers/nvme/host/hwmon.c`) exposes
//! `/sys/class/nvme/nvme<N>/hwmon…/temp1_input` — integer millidegrees
//! C, **world-readable**: the kernel fetches the SMART log internally,
//! so no CAP is needed (unlike any SMART table path). Host-verified
//! layout (kernel 7.3, Arch): the hwmon device directory sits
//! **directly** under the controller (`nvme0/hwmon0/`); the classic
//! `<ctrl>/hwmon/hwmon<N>/` nesting is supported too. Both are confirmed
//! by the hwmon `name` attribute (`nvme`) before `temp1_input` is
//! trusted (E10 §3.1(c): "map hwmon→controller by reading `name`").
//!
//! Pure `std::fs` text reads — zero shell, zero new crates; the scan is
//! platform-agnostic std code (fixture-testable anywhere), only the
//! provider's real-path entry uses `/sys/class/nvme`.

use std::fs;
use std::path::{Path, PathBuf};

/// Stateless NVMe hwmon temperature reader (unit struct, DD1/DD2 style).
#[derive(Debug, Clone, Copy, Default)]
pub struct NvmeHwmonTemp;

impl NvmeHwmonTemp {
    /// Composite temperature in whole °C for one NVMe namespace
    /// (`nvme0n1`; partitions like `nvme0n1p1` resolve to their
    /// controller's composite). `None` for non-NVMe names, missing
    /// controllers / hwmon dirs / attributes and unparsable values —
    /// per-field degrade, never a panic (E10 §5 rule 1).
    pub fn temp_c(&self, namespace: &str) -> Option<u16> {
        temp_c_under(Path::new("/sys/class/nvme"), namespace)
    }
}

/// Pure resolution (fixture-testable): namespace → controller → hwmon
/// device → `temp1_input`. Deterministic: hwmon candidates are scanned
/// in sorted order and the first device claiming `name == nvme` with a
/// readable temperature wins.
pub(super) fn temp_c_under(root: &Path, namespace: &str) -> Option<u16> {
    let controller = controller_of(namespace)?;
    for hwmon_dir in hwmon_candidates(&root.join(controller)) {
        if read_attr(&hwmon_dir, "name").as_deref() != Some("nvme") {
            continue;
        }
        if let Some(temp_c) = read_temp_c(&hwmon_dir) {
            return Some(temp_c);
        }
    }
    None
}

/// `nvme<N>n<M>[p<K>]` → `nvme<N>` (the controller directory name).
///
/// Rejects controller-only names (`nvme0`), generic NVMe (`ng0n1`),
/// malformed namespace tails (`nvme0n`, `nvme0nc0w1`) and every other
/// device family (`sd*`, `vd*`, `mmcblk*`, `loop*`, …) → `None`.
fn controller_of(namespace: &str) -> Option<&str> {
    let rest = namespace.strip_prefix("nvme")?;
    let ctrl_len = leading_digits(rest);
    if ctrl_len == 0 {
        return None;
    }
    let after_ctrl = &rest[ctrl_len..];
    let ns_part = after_ctrl.strip_prefix('n')?;
    let ns_len = leading_digits(ns_part);
    if ns_len == 0 {
        return None;
    }
    // Optional `p<K>` partition suffix must be well-formed; the
    // controller is the `nvme<N>` prefix ("nvme" is 4 ASCII bytes).
    let tail = &ns_part[ns_len..];
    if let Some(part) = tail.strip_prefix('p') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    } else if !tail.is_empty() {
        return None;
    }
    Some(&namespace[..4 + ctrl_len])
}

/// hwmon device directories under a controller in deterministic order:
/// the classic `<ctrl>/hwmon/hwmon<N>/` nesting first, then the direct
/// `<ctrl>/hwmon<N>/` layout (host kernel 7.3). Symlinks are followed
/// (`is_dir` does), matching sysfs semantics.
fn hwmon_candidates(ctrl_dir: &Path) -> Vec<PathBuf> {
    let mut candidates = collect_hwmon_devices(&ctrl_dir.join("hwmon"));
    candidates.extend(collect_hwmon_devices(ctrl_dir));
    candidates.sort();
    candidates
}

/// Entries of `dir` named `hwmon<N>` (the sensor-device naming in both
/// layouts; the classic `hwmon/` container never matches — its suffix is
/// empty). Unreadable directory → empty.
fn collect_hwmon_devices(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            is_hwmon_device(&name) && path.is_dir()
        })
        .collect()
}

/// `hwmon<N>` — the `hwmon` prefix followed by ≥1 ASCII digit.
/// `pub(super)`: the live-host smoke test shares the naming predicate.
pub(super) fn is_hwmon_device(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("hwmon") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

/// Trimmed sysfs text attribute; missing/empty → `None`.
fn read_attr(dir: &Path, file: &str) -> Option<String> {
    let value = fs::read_to_string(dir.join(file)).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

/// `temp1_input`: integer millidegrees C → whole °C (truncated — the
/// hwmon ABI is integer millidegrees only). Non-numeric, negative and
/// >`u16::MAX` values degrade to `None` (E10 §5 rule 1).
fn read_temp_c(hwmon_dir: &Path) -> Option<u16> {
    let millis: i64 = read_attr(hwmon_dir, "temp1_input")?.parse().ok()?;
    u16::try_from(millis / 1000).ok()
}

/// Count of leading ASCII digit bytes.
fn leading_digits(s: &str) -> usize {
    s.bytes().take_while(|b| b.is_ascii_digit()).count()
}
